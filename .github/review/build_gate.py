"""Check GitHub's trusted review run before building a pull request."""
import argparse
import json
import os
import subprocess
import time
from pathlib import Path

WORKFLOW = "opencode-review.yml"
RUN_PREFIX = "Highstate review v1 |"
PROOF_STEPS = {"Both independent review passes passed", "Verified pure Rune import"}
REFRESH_ACTIONS = {"opened", "reopened", "synchronize", "ready_for_review", "edited"}
LIFECYCLE_QUERY = """
query($owner: String!, $repo: String!, $number: Int!) {
  repository(owner: $owner, name: $repo) {
    pullRequest(number: $number) {
      timelineItems(last: 1, itemTypes: [BASE_REF_CHANGED_EVENT, CLOSED_EVENT,
          CONVERT_TO_DRAFT_EVENT, HEAD_REF_FORCE_PUSHED_EVENT, READY_FOR_REVIEW_EVENT,
          REOPENED_EVENT]) {
        nodes {
          __typename
          ... on BaseRefChangedEvent { createdAt }
          ... on ClosedEvent { createdAt }
          ... on ConvertToDraftEvent { createdAt }
          ... on HeadRefForcePushedEvent { createdAt }
          ... on ReadyForReviewEvent { createdAt }
          ... on ReopenedEvent { createdAt }
        }
      }
    }
  }
}
"""


class Blocked(Exception):
    """The current event cannot authorize any builds."""


class ApiUnavailable(Exception):
    """Retry a limited number of GitHub API errors, never treating one as success."""


def api(*args):
    try:
        return json.loads(subprocess.check_output(["gh", "api", *args], timeout=10))
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        raise ApiUnavailable(str(error)) from error


class Gate:
    def __init__(self, repository, event):
        self.repo = repository
        self.pr = event["pull_request"]
        self.number = int(self.pr["number"])
        self.action = event["action"]
        self.epoch = self.pr["updated_at"]
        previous_base = event.get("changes", {}).get("base", {}).get("ref", {}).get("from") or "-"
        if self.action not in REFRESH_ACTIONS or (self.action == "edited" and previous_base == "-"):
            raise Blocked("This event does not request a fresh review.")
        if not self.eligible(self.pr):
            raise Blocked("The event did not target an eligible pull request.")
        self.prefix = f"{RUN_PREFIX} {self.number} | "
        self.title = self.prefix + " | ".join((self.pr["head"]["sha"], self.pr["base"]["sha"],
                                                self.action, self.epoch, previous_base))

    def eligible(self, pr):
        return (pr["state"] == "open" and pr["draft"] is False and pr["base"]["ref"] == "main"
                and (pr["head"]["repo"] or {}).get("full_name") == self.repo
                and pr["base"]["repo"]["full_name"] == self.repo)

    def require_current(self):
        owner, repo = self.repo.split("/")
        data = api("graphql", "-f", f"query={LIFECYCLE_QUERY}", "-f", f"owner={owner}",
                   "-f", f"repo={repo}", "-F", f"number={self.number}")
        timeline = data["data"]["repository"]["pullRequest"]["timelineItems"]["nodes"]
        lifecycle_types = {"edited": "BaseRefChangedEvent", "ready_for_review": "ReadyForReviewEvent",
                           "reopened": "ReopenedEvent", "synchronize": "HeadRefForcePushedEvent"}
        for item in timeline:
            when = item["createdAt"]
            if when > self.epoch or (when == self.epoch and item["__typename"] != lifecycle_types.get(self.action)):
                raise Blocked("A newer pull request lifecycle event superseded this build.")

        live = api(f"repos/{self.repo}/pulls/{self.number}")
        if not self.eligible(live) or any(live["head"][key] != self.pr["head"][key] for key in ("sha", "ref")):
            raise Blocked("The pull request is ineligible or its head was superseded.")
        if live["base"]["sha"] != self.pr["base"]["sha"]:
            raise Blocked("The base SHA changed since this event. Request a fresh review and build.")

    def latest_review(self):
        pages = api(f"repos/{self.repo}/actions/workflows/{WORKFLOW}/runs", "--method", "GET",
                    "--paginate", "--slurp", "-f", "event=pull_request_target",
                    "-f", f"branch={self.pr['head']['ref']}", "-f", f"created=>={self.epoch}",
                    "-f", "per_page=100")
        reviews = []
        for page in pages:
            # A filtered Actions search is capped at 1,000 runs. Do not select from a partial list.
            if page["total_count"] >= 1000:
                raise Blocked("Too many review runs to identify the latest one.")
            for run in page["workflow_runs"]:
                title = run["display_title"]
                if (run["event"] != "pull_request_target" or not title.startswith(self.prefix)
                        or run["path"].split("@", 1)[0] != f".github/workflows/{WORKFLOW}"):
                    continue
                _, _, action, _, previous_base = title.removeprefix(self.prefix).split(" | ")
                if action in REFRESH_ACTIONS and (action != "edited" or previous_base != "-"):
                    reviews.append(run)
        return max(reviews, key=lambda run: run["run_number"], default=None)

    def passed(self):
        run = self.latest_review()
        if run is None:
            return False
        if run["display_title"] != self.title or run["head_sha"] != self.pr["head"]["sha"]:
            raise Blocked("The latest trusted review run does not match this PR event and head SHA.")
        if run["status"] != "completed":
            return False
        if run["conclusion"] != "success":
            raise Blocked(f"Review {run['id']} attempt {run['run_attempt']} ended with {run['conclusion']}.")

        self.require_current()
        run_id = int(run["id"])
        attempt = int(run["run_attempt"])
        jobs = api(f"repos/{self.repo}/actions/runs/{run_id}/attempts/{attempt}/jobs")["jobs"]
        jobs = [job for job in jobs if job["name"] == "review"]
        if len(jobs) != 1:
            raise Blocked("The successful workflow has no unambiguous review job.")
        job = jobs[0]
        proofs = [step for step in (job.get("steps") or []) if step["name"] in PROOF_STEPS
                  and step["status"] == "completed" and step["conclusion"] == "success"]
        if (job["run_id"] != run_id or job["run_attempt"] != attempt or job["head_sha"] != run["head_sha"]
                or job["status"] != "completed" or job["conclusion"] != "success" or len(proofs) != 1):
            raise Blocked("The latest attempt has no explicit passing review verdict.")

        # A re-run can start between reading the run and its attempt's jobs.
        self.require_current()
        latest = self.latest_review()
        if latest is None or any(latest[key] != run[key] for key in ("id", "run_attempt", "status", "conclusion")):
            return False
        print(f"Review {run_id} attempt {attempt}, PR #{self.number}: {proofs[0]['name']}.")
        return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wait", action="store_true", help="Wait briefly for the paired review run to finish")
    args = parser.parse_args()
    if os.environ["GITHUB_EVENT_NAME"] != "pull_request":
        raise Blocked("This gate only runs in the read-only pull_request context.")
    gate = Gate(os.environ["GITHUB_REPOSITORY"], json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text()))
    deadline = time.monotonic() + 35 * 60
    errors = 0
    while time.monotonic() < deadline:
        try:
            if gate.passed():
                return
        except ApiUnavailable:
            errors += 1
            if errors == 3:
                raise
            delay = 5
        else:
            errors = 0
            if not args.wait:
                break
            delay = 30
        time.sleep(max(0, min(delay, deadline - time.monotonic())))
    raise Blocked("No current completed review. Retry after the trusted review succeeds.")


if __name__ == "__main__":
    try:
        main()
    except (Blocked, ApiUnavailable) as error:
        raise SystemExit(str(error)) from error
