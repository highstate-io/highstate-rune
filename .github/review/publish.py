"""Publish a trusted verdict only for the PR revision that was reviewed."""
import json
import os
import subprocess
import sys
from pathlib import Path

from build_gate import ApiUnavailable, Blocked, Gate, SHA, unique_merge_base
from rune_freshness import PIN

env = os.environ
marker = "<!-- highstate-opencode-review:v1 -->\n"
bot = "github-actions[bot]"
trusted_inputs = (
    "AGENTS.md", "ARCHITECTURE.md", ".opencode/agents/architecture-reviewer.md",
    ".github/workflows/opencode-review.yml", ".github/review/", PIN,
)


def gh(*args, payload=None):
    return json.loads(subprocess.check_output(
        ["gh", *args], input=None if payload is None else json.dumps(payload).encode(),
    ))


def changed(old, new, *paths):
    result = subprocess.run([
        "git", "-C", "base", "diff", "--quiet", "--no-ext-diff", "--no-textconv", old, new, "--", *paths,
    ])
    if result.returncode == 1:
        return True
    result.check_returncode()
    return False


def is_current(gate):
    current_base = gate.require_current_pr()["base"]["sha"]
    if not SHA.fullmatch(current_base):
        raise Blocked("Invalid base revision from GitHub.")
    if current_base != gate.base:
        merge_base = env["REVIEWED_MERGE_BASE"]
        if subprocess.run(["git", "-C", "base", "cat-file", "-e", f"{current_base}^{{commit}}"],
                          stderr=subprocess.DEVNULL).returncode:
            subprocess.run(["git", "-C", "base", "-c", "credential.helper=!gh auth git-credential",
                            "fetch", "--no-tags", "origin", current_base], check=True)
        current_merge_base = unique_merge_base(current_base, gate.head, cwd="base")
        if current_merge_base != merge_base and changed(merge_base, current_merge_base):
            print("The PR diff changed.")
            return False
        if changed(gate.base, current_base, *trusted_inputs):
            print("The trusted review inputs changed.")
            return False
        if changed(gate.base, gate.head, PIN):
            print("The Rune import must be reviewed against current main.")
            return False
    return True


def require_latest(gate):
    latest = gate.latest_review()
    if latest is None or (
        int(latest["id"]), int(latest["run_attempt"]), latest["display_title"], latest["head_sha"], latest["status"],
    ) != (
        int(env["GITHUB_RUN_ID"]), int(env["GITHUB_RUN_ATTEMPT"]), gate.title, gate.pr["head"]["sha"], "in_progress",
    ):
        raise Blocked("This is no longer the latest eligible review run and attempt for this pull request.")


def dismiss(reviews_api, review, reason):
    result = gh("api", "--method", "PUT", f"{reviews_api}/{int(review['id'])}/dismissals", "--input", "-",
                payload={"message": reason})
    if result["id"] != review["id"] or result["state"] != "DISMISSED":
        raise ValueError("GitHub did not confirm dismissal of the workflow's review")


def publish(gate):
    head = gate.head
    reviews_api = f"repos/{gate.repo}/pulls/{gate.number}/reviews"
    temp = Path(env["RUNNER_TEMP"])
    verdict = (temp / "verdict").read_text()
    event = {"PASS": "COMMENT", "REQUEST_CHANGES": "REQUEST_CHANGES"}[verdict]
    # GitHub disallows requesting changes on the reviewer's own PR.
    if gate.pr["user"]["login"] == bot:
        event = "COMMENT"
    active = None
    created_request = None

    def require_current():
        try:
            if is_current(gate):
                require_latest(gate)
                return
            if created_request is not None:
                gate.require_current_pr()
                require_latest(gate)
        except Blocked:
            if created_request is not None:
                # The lifecycle or Actions fence may fail before reporting a
                # live head. Only a confirmed change permits this compensation.
                live = gate.live_pr()
                live_head, live_base = live["head"]["sha"], live["base"]["ref"]
                if isinstance(live_base, str) and live_base and live_base != gate.pr["base"]["ref"]:
                    dismiss(reviews_api, created_request, "The PR target branch changed during publication.")
                elif isinstance(live_head, str) and SHA.fullmatch(live_head) and live_head != head:
                    dismiss(reviews_api, created_request, "The reviewed head changed during publication.")
            raise
        if created_request is not None:
            # Only roll back our own just-posted request, and only while this
            # attempt still owns publication. The later run owns its verdict.
            dismiss(reviews_api, created_request, "The reviewed revision was superseded during publication.")
        raise SystemExit("Review is stale. Request a fresh review.")

    require_current()
    pages = gh("api", "--paginate", "--slurp", f"{reviews_api}?per_page=100")
    if not isinstance(pages, list) or not pages or not all(isinstance(page, list) for page in pages):
        raise ValueError("Invalid review list from GitHub")
    owned = [review for page in pages for review in page
             if (review.get("user") or {}).get("login") == bot and (review.get("body") or "").startswith(marker)]
    event_state = {"COMMENT": "COMMENTED", "REQUEST_CHANGES": "CHANGES_REQUESTED"}

    body = marker
    if env.get("REVIEW_SHORTENED") == "true":
        url = env.get("REPORT_URL")
        if not url:
            raise Blocked("Cannot publish a shortened review without the uploaded report URL.")
        body += f"Shortened for GitHub. [Full findings and reports]({url}).\n\n"
    body += (temp / "comment.md").read_text()
    if len(body.encode()) > 65536:
        raise Blocked("Review with artifact link exceeds the GitHub comment budget.")
    active = next((review for review in reversed(owned) if review["commit_id"] == head
                   and review["state"] == event_state[event] and review["body"] == body), None)
    if active is None:
        require_current()
        active = gh("api", "--method", "POST", reviews_api, "--input", "-",
                    payload={"commit_id": head, "event": event, "body": body})
        if (type(active["id"]) is not int or active["id"] <= 0
                or active["commit_id"] != head or active["state"] != event_state[event]
                or active["user"]["login"] != bot
                or any(active["id"] == review["id"] for page in pages for review in page)):
            raise ValueError("GitHub did not confirm the workflow's commit-bound review")
        if event == "REQUEST_CHANGES":
            created_request = active

    # Do not let a previous run's request survive a verified replacement.
    # Only touch this workflow's marked requests, never another reviewer's.
    for review in owned:
        if review["state"] == "CHANGES_REQUESTED" and review["id"] != active["id"]:
            require_current()
            dismiss(reviews_api, review, "Superseded by this workflow's review of the current revision.")
    require_current()
    if verdict == "REQUEST_CHANGES":
        raise SystemExit("Changes required: resolve the blocking findings in the commit-bound review.")
    with open(env["GITHUB_OUTPUT"], "a") as output:
        print(f"verdict={verdict}", file=output)


if __name__ == "__main__":
    try:
        gate = Gate(env["GITHUB_REPOSITORY"], json.loads(Path(env["GITHUB_EVENT_PATH"]).read_text()))
        if sys.argv[1:] == ["--check-latest"]:
            require_latest(gate)
        else:
            publish(gate)
    except (ApiUnavailable, Blocked) as error:
        raise SystemExit(str(error)) from error
