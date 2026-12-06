"""Validate both model results and fit the review into GitHub's body limit."""
import json
import os
import subprocess
from pathlib import Path

temp = Path(os.environ["RUNNER_TEMP"])
context = Path("review/context")
revision = (context / "rune-revision").read_text().strip()
changed = set((context / "pr-paths").read_bytes().split(b"\0")) - {b""}
header = f"Review of `{os.environ['REVIEWED_HEAD']}` against `{os.environ['REVIEWED_BASE']}`\n\n"
findings = []
sections = {}
invalid = False


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"Duplicate JSON key: {key!r}")
        result[key] = value
    return result


def bounded_text(value, limit):
    return isinstance(value, str) and bool(value.strip()) and len(value.encode()) <= limit


def inline(text):
    return text.replace("`", "&#96;")


for title in ("Correctness", "Architecture"):
    try:
        source = temp / f"{title.lower()}.result.json"
        if source.stat().st_size > 256_000:
            raise ValueError("Oversized result")
        result = json.loads(source.read_text(), object_pairs_hook=unique_keys)
        if not isinstance(result, dict) or result.keys() != {"verdict", "violations", "report"}:
            raise ValueError("Expected verdict, violations and report")
        violations = result["violations"]
        if not isinstance(violations, list) or len(violations) > 10:
            raise ValueError("Expected at most 10 ownership violations")
        if result["verdict"] == "INCONCLUSIVE" and not violations:
            raise ValueError("Ownership review was inconclusive")
        if result["verdict"] != ("REQUEST_CHANGES" if violations else "PASS"):
            raise ValueError("Missing or inconsistent verdict")
        report = result["report"]
        if not bounded_text(report, 60_000):
            raise ValueError("Missing or oversized report")
        evidence = []
        for violation in violations:
            limits = {"path": 512, "location": 160, "upstream_path": 512,
                      "upstream_location": 160, "no_highstate_need": 500, "withdraw": 500}
            if not isinstance(violation, dict) or violation.keys() != limits.keys() or not all(
                bounded_text(violation[key], limit) and violation[key].isprintable()
                for key, limit in limits.items()
            ):
                raise ValueError("Missing or invalid ownership evidence")
            path = violation["path"]
            upstream_path = violation["upstream_path"]
            if os.fsencode(path) not in changed:
                raise ValueError(f"No scoped change at {path!r}")
            upstream_type = subprocess.run(
                ["git", "-C", "base", "cat-file", "-t", f"{revision}:{upstream_path}"],
                capture_output=True, check=True,
            ).stdout
            if upstream_type != b"blob\n":
                raise ValueError(f"No upstream blob at {upstream_path!r}")
            evidence.append(
                f"- {title}: `{inline(path)}` ({inline(violation['location'])}); "
                f"upstream `{revision}:{inline(upstream_path)}` ({inline(violation['upstream_location'])}).\n"
                f"  - No specific Highstate need: {violation['no_highstate_need']}\n"
                f"  - Withdraw: {violation['withdraw']}\n"
            )
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"Invalid {title.lower()} review result: {error}")
        invalid = True
        evidence = []
        report = "No valid result from this pass."
    findings.extend(evidence)
    sections[f"## {title}\n\n"] = report + "\n"
    (temp / f"{title.lower()}.md").write_text("".join(evidence) + "\n" + report + "\n")

if invalid and not findings:
    raise SystemExit("Ownership review did not produce two valid passes.")
if findings:
    header += "## Changes required: Rune ownership\n\n" + "".join(findings) + "\n"


def render():
    return header + "\n".join(label + report for label, report in sections.items())


# Count bytes conservatively so multibyte text fits regardless of how GitHub
# counts characters. If one section is short, leave its space to the other.
limit = 64000  # Leave room for the workflow review marker.
if len(render().encode()) > limit:
    run = f"{os.environ['GITHUB_SERVER_URL']}/{os.environ['GITHUB_REPOSITORY']}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    header += f"Shortened for GitHub. Both full reports: [full-pr-review artifact]({run}#artifacts).\n\n"
    remaining = limit - len(header.encode()) - sum(len(label.encode()) for label in sections) - 1
    marker = "\n…\n".encode()
    for count, label in enumerate(sorted(sections, key=lambda key: len(sections[key].encode()))):
        budget = remaining // (len(sections) - count)
        text = sections[label].encode()
        if len(text) > budget:
            sections[label] = text[:budget - len(marker)].decode("utf-8", errors="ignore") + marker.decode()
        remaining -= len(sections[label].encode())
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print("shortened=true", file=output)

(temp / "comment.md").write_text(render())
(temp / "verdict").write_text("REQUEST_CHANGES" if findings else "PASS")
