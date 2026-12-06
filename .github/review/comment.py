"""Fit both reports into a GitHub comment; preserve originals for the artifact."""
import os
from pathlib import Path

temp = Path(os.environ["RUNNER_TEMP"])
header = f"Review of `{os.environ['REVIEWED_HEAD']}` against `{os.environ['REVIEWED_BASE']}`\n\n"
sections = {}
for title in ("Correctness", "Architecture"):
    sections[f"## {title}\n\n"] = (temp / f"{title.lower()}.md").read_text()


def render():
    return header + "\n".join(label + report for label, report in sections.items())


# Count bytes conservatively so multibyte text fits regardless of how GitHub
# counts characters. If one section is short, leave its space to the other.
limit = 65536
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
