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
ownership_heading = "## Changes required: Rune ownership\n\n"
blocker_heading = "## Changes required: Highstate\n\n"
evidence = {ownership_heading: [], blocker_heading: []}
advisories = {}
invalid = False

ownership_limits = {"path": 512, "location": 160, "upstream_path": 512,
                    "upstream_location": 160, "no_highstate_need": 500, "withdraw": 500}
blocker_limits = {"path": 512, "location": 160, "scenario_or_rule": 500, "fix": 500}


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


def validate_findings(items, limits, kind):
    if not isinstance(items, list) or len(items) > 10:
        raise ValueError(f"Expected a list of at most 10 {kind} findings")
    for item in items:
        if not isinstance(item, dict) or item.keys() != limits.keys() or not all(
            bounded_text(item[key], limit) and item[key].isprintable()
            for key, limit in limits.items()
        ):
            raise ValueError(f"Missing or invalid {kind} evidence")
        path = item["path"]
        if os.fsencode(path) not in changed:
            raise ValueError(f"No scoped change at {path!r}")


def ownership_entry(title, violation):
    upstream_path = violation["upstream_path"]
    upstream_type = subprocess.run(
        ["git", "-C", "base", "cat-file", "-t", f"{revision}:{upstream_path}"],
        capture_output=True, check=True,
    ).stdout
    if upstream_type != b"blob\n":
        raise ValueError(f"No upstream blob at {upstream_path!r}")
    return (
        f"- {title}: `{inline(violation['path'])}` ({inline(violation['location'])}); "
        f"upstream `{revision}:{inline(upstream_path)}` ({inline(violation['upstream_location'])}).\n"
        f"  - No specific Highstate need: {violation['no_highstate_need']}\n"
        f"  - Withdraw: {violation['withdraw']}\n"
    )


def blocker_entry(title, blocker):
    return (
        f"- {title}: `{inline(blocker['path'])}` ({inline(blocker['location'])}).\n"
        f"  - Failure or rule: {blocker['scenario_or_rule']}\n"
        f"  - Fix: {blocker['fix']}\n"
    )


for title in ("Correctness", "Architecture"):
    try:
        source = temp / f"{title.lower()}.result.json"
        if source.stat().st_size > 512_000:
            raise ValueError("Oversized result")
        result = json.loads(source.read_text(), object_pairs_hook=unique_keys)
        if not isinstance(result, dict) or result.keys() != {"verdict", "violations", "blockers", "report"}:
            raise ValueError("Expected verdict, violations, blockers and report")
        violations = result["violations"]
        blockers = result["blockers"]
        validate_findings(violations, ownership_limits, "Rune ownership")
        validate_findings(blockers, blocker_limits, "Highstate blocker")
        if result["verdict"] == "INCONCLUSIVE" and not (violations or blockers):
            raise ValueError("Review was inconclusive")
        if result["verdict"] != ("REQUEST_CHANGES" if violations or blockers else "PASS"):
            raise ValueError("Missing or inconsistent verdict")
        report = result["report"]
        if not bounded_text(report, 60_000):
            raise ValueError("Missing or oversized report")
        entries = {
            ownership_heading: [ownership_entry(title, violation) for violation in violations],
            blocker_heading: [blocker_entry(title, blocker) for blocker in blockers],
        }
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"Invalid {title.lower()} review result: {error}")
        invalid = True
        entries = {}
        report = "No valid result from this pass."
    for label, items in entries.items():
        evidence[label].extend(items)
    advisories[f"## {title} advisory report\n\n"] = report + "\n"
    full_evidence = "\n".join(label + "".join(items) for label, items in entries.items() if items)
    (temp / f"{title.lower()}.md").write_text(full_evidence + "\n" + report + "\n")

has_findings = any(evidence.values())
if invalid and not has_findings:
    raise SystemExit("Review did not produce two valid passes.")
sections = {label: "".join(items) for label, items in evidence.items() if items}
sections.update(advisories)


def render():
    return header + "\n".join(label + report for label, report in sections.items())


# Bound the rendered body, including Markdown escaping and both evidence lists.
limit = 64000  # Leave room for the workflow review marker.
if len(render().encode()) > limit:
    run = f"{os.environ['GITHUB_SERVER_URL']}/{os.environ['GITHUB_REPOSITORY']}/actions/runs/{os.environ['GITHUB_RUN_ID']}"
    header += f"Shortened for GitHub. Full findings and reports: [full-pr-review artifact]({run}#artifacts).\n\n"
    remaining = limit - len(header.encode()) - sum(len(label.encode()) for label in sections) - (len(sections) - 1)
    marker = "\n…\n".encode()
    for count, label in enumerate(sorted(sections, key=lambda key: len(sections[key].encode()))):
        budget = remaining // (len(sections) - count)
        text = sections[label].encode()
        if len(text) > budget:
            available = budget - len(marker)
            if label in evidence:
                # Keep complete findings in the comment, including their requested fixes.
                kept = []
                for item in evidence[label]:
                    size = len(item.encode())
                    if size > available:
                        break
                    kept.append(item)
                    available -= size
                sections[label] = "".join(kept) + marker.decode()
            else:
                sections[label] = text[:available].decode("utf-8", errors="ignore") + marker.decode()
        remaining -= len(sections[label].encode())
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print("shortened=true", file=output)

body = render()
if len(body.encode()) > limit:
    raise ValueError("Rendered review exceeds the GitHub comment budget")
(temp / "comment.md").write_text(body)
(temp / "verdict").write_text("REQUEST_CHANGES" if has_findings else "PASS")
