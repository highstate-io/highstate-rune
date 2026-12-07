"""Validate every required review result and fit the findings into GitHub's body limit."""
import json
import os
import subprocess
from pathlib import Path

from rune_freshness import PIN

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


def validate_findings(items, limits, kind, paths):
    if not isinstance(items, list) or len(items) > 10:
        raise ValueError(f"Expected a list of at most 10 {kind} findings")
    for item in items:
        if not isinstance(item, dict) or item.keys() != limits.keys() or not all(
            bounded_text(item[key], limit) and item[key].isprintable()
            for key, limit in limits.items()
        ):
            raise ValueError(f"Missing or invalid {kind} evidence")
        path = item["path"]
        if os.fsencode(path) not in paths:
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


def compatibility_checks(result):
    rune_paths = set((context / "rune-paths").read_bytes().split(b"\0")) - {b""}
    checks = result["checks"]
    if not isinstance(checks, list) or len(checks) > 100 or (result["verdict"] == "PASS" and rune_paths and not checks):
        raise ValueError("Expected compatibility checks grounded in the upstream delta")
    previous = (context / "previous-rune-revision").read_text().strip()
    lines = [f"Rune `{previous}` → `{revision}`"]
    consumers = set()
    for check in checks:
        if not isinstance(check, dict) or check.keys() != {"rune_path", "highstate_path", "assessment"}:
            raise ValueError("Invalid compatibility check")
        rune, consumer, assessment = check["rune_path"], check["highstate_path"], check["assessment"]
        if not bounded_text(rune, 512) or not rune.isprintable() or os.fsencode(rune) not in rune_paths:
            raise ValueError("Compatibility check does not cite a changed Rune path")
        if not bounded_text(assessment, 1000) or not assessment.isprintable():
            raise ValueError("Compatibility check needs a concrete assessment")
        target = "no Highstate consumer"
        if consumer is not None:
            if not bounded_text(consumer, 512) or not consumer.isprintable():
                raise ValueError("Invalid Highstate consumer path")
            if not any(subprocess.run(["git", "-C", "base", "cat-file", "-t", f"{os.environ[ref]}:{consumer}"],
                                      capture_output=True).stdout == b"blob\n" for ref in ("REVIEWED_HEAD", "REVIEWED_BASE")):
                raise ValueError(f"No Highstate consumer at {consumer!r}")
            target = f"`{inline(consumer)}`"
            consumers.add(os.fsencode(consumer))
        lines.append(f"- `{inline(rune)}` → {target}: {assessment}")
    return "\n".join(lines), consumers


passes = (context / "review-passes").read_text().splitlines()
if passes not in (["correctness", "architecture"], ["compatibility"], ["correctness", "architecture", "compatibility"]):
    raise SystemExit("Unrecognized set of required review passes")
for name in passes:
    title = name.capitalize()
    try:
        source = temp / f"{title.lower()}.result.json"
        if source.stat().st_size > 512_000:
            raise ValueError("Oversized result")
        result = json.loads(source.read_text(), object_pairs_hook=unique_keys)
        keys = {"verdict", "violations", "blockers", "report"}
        blocker_paths = changed
        if name == "compatibility":
            keys.add("checks")
            blocker_paths = changed | set((context / "highstate-paths").read_bytes().split(b"\0")) | {os.fsencode(PIN)}
        if not isinstance(result, dict) or result.keys() != keys:
            raise ValueError("Unexpected review result fields")
        violations = result["violations"]
        blockers = result["blockers"]
        validate_findings(violations, ownership_limits, "Rune ownership", changed)
        if result["verdict"] == "INCONCLUSIVE" and not (violations or blockers):
            raise ValueError("Review was inconclusive")
        if result["verdict"] != ("REQUEST_CHANGES" if violations or blockers else "PASS"):
            raise ValueError("Missing or inconsistent verdict")
        report = result["report"]
        if not bounded_text(report, 60_000):
            raise ValueError("Missing or oversized report")
        if name == "compatibility":
            checks, consumers = compatibility_checks(result)
            report += "\n\n" + checks
            blocker_paths |= consumers
        validate_findings(blockers, blocker_limits, "Highstate blocker", blocker_paths)
        entries = {
            ownership_heading: [ownership_entry(title, violation) for violation in violations],
            blocker_heading: [blocker_entry(title, blocker) for blocker in blockers],
        }
    except (ValueError, RecursionError, OSError, subprocess.CalledProcessError) as error:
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
    raise SystemExit("Review did not produce every required verdict.")
sections = {label: "".join(items) for label, items in evidence.items() if items}
sections.update(advisories)


def render():
    return header + "\n".join(label + report for label, report in sections.items())


# Bound the rendered body, including Markdown escaping and both evidence lists.
limit = 64000  # Leave room for the workflow review marker.
if len(render().encode()) > limit:
    # Publication prepends the actual artifact URL returned by a successful upload.
    limit -= 1024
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
