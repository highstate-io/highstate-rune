"""Authorize official PR builds from a successful review defined on main."""
import argparse
import json
import os
import re
import subprocess
import tempfile
import time
from pathlib import Path

WORKFLOW = "opencode-review.yml"
BUILD_WORKFLOW = "highstate-rune-pr-build.yml"
GITHUB_API_TIMEOUT = 20
REVIEW_SETUP_TIMEOUT = 180
RUN_PREFIX = "Highstate review v1 |"
IMPORT_PROOF = "Rune import compatibility review passed"
PROOF_STEPS = {"Both independent review passes passed", IMPORT_PROOF}
FRESHNESS_STEP = "Check Rune freshness and determine review scope"
REVIEW_START_JOB = "Begin trusted PR review"
REFRESH_ACTIONS = {"opened", "reopened", "synchronize", "ready_for_review", "edited"}
REVIEW_ENVIRONMENT = "opencode-review"
TAG_PREFIX = "highstate-pr-ci-"
TAG = re.compile(rf"refs/tags/{TAG_PREFIX}(?P<pr>[1-9][0-9]*)-(?P<review>[1-9][0-9]*)-"
                 r"(?P<review_attempt>[1-9][0-9]*)-(?P<dispatch>[1-9][0-9]*)-"
                 r"(?P<dispatch_attempt>[1-9][0-9]*)-[0-9a-f]{32}")
SHA = re.compile(r"[0-9a-f]{40}")
TIMESTAMP = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")

COMMON_PATHS = ("apps/desktop/", "crates/", "features/", "plugins/", "vendor/", ".cargo/")
COMMON_FILES = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml"}
DESKTOP_PATHS = COMMON_PATHS + ("apps/desktop-thin/", "apps/desktop-library/", "apps/installer/",
                               "scripts/", ".github/release/")
DESKTOP_FILES = COMMON_FILES | {f".github/workflows/{BUILD_WORKFLOW}",
                                ".github/workflows/highstate-rune-linux-build.yml"}
WEB_PATHS = COMMON_PATHS + ("apps/web/",)
WEB_FILES = COMMON_FILES | {".github/workflows/highstate-rune-web.yml"}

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


class ApiNotFound(ApiUnavailable):
    """GitHub reported HTTP 404 for this specific resource."""


def gh(*args, payload=None, timeout=GITHUB_API_TIMEOUT):
    try:
        return subprocess.check_output(
            ["gh", "api", *args], input=None if payload is None else json.dumps(payload).encode(), timeout=timeout,
        )
    except subprocess.CalledProcessError as error:
        try:
            response = json.loads(error.output or b"null")
        except ValueError:
            response = None
        if isinstance(response, dict) and response.get("status") == "404":
            raise ApiNotFound(str(error)) from error
        raise ApiUnavailable(str(error)) from error
    except subprocess.TimeoutExpired as error:
        raise ApiUnavailable(str(error)) from error


def api(*args, timeout=GITHUB_API_TIMEOUT):
    return json.loads(gh(*args, timeout=timeout))


def unique_merge_base(base, head, *, cwd=None):
    result = subprocess.run(["git", "merge-base", "--all", base, head], cwd=cwd,
                            stdout=subprocess.PIPE, text=True)
    revision = result.stdout.strip()
    if result.returncode or not SHA.fullmatch(revision):
        raise Blocked("Cannot determine a unique PR merge base. "
                      "Rebase the PR onto current main, then rerun review.")
    return revision


def read_path_selection(paths):
    desktop = any(path.startswith(DESKTOP_PATHS) or path in DESKTOP_FILES for path in paths)
    web = any(path.startswith(WEB_PATHS) or path in WEB_FILES
              or (path.startswith("scripts/web") and "/" not in path.removeprefix("scripts/")) for path in paths)
    return desktop, web


def identified_run(repository, run):
    return (run["event"] == "pull_request_target" and run["path"].split("@", 1)[0] == f".github/workflows/{WORKFLOW}"
            and (run["repository"] or {}).get("full_name") == repository
            and (run["head_repository"] or {}).get("full_name") == repository)


class Gate:
    """The review event and ordering check also used by the review publisher."""

    def __init__(self, repository, event):
        self.repo = repository
        self.pr = event["pull_request"]
        self.number = int(self.pr["number"])
        self.head = self.pr["head"]["sha"]
        self.base = self.pr["base"]["sha"]
        self.action = event["action"]
        self.epoch = self.pr["updated_at"]
        previous_base = event.get("changes", {}).get("base", {}).get("ref", {}).get("from") or "-"
        if (self.number <= 0 or not SHA.fullmatch(self.head) or not SHA.fullmatch(self.base)
                or not TIMESTAMP.fullmatch(self.epoch) or self.action not in REFRESH_ACTIONS
                or (self.action == "edited" and previous_base == "-")):
            raise Blocked("Invalid review event or revision.")
        self.prefix = f"{RUN_PREFIX} {self.number} | "
        self.title = self.prefix + " | ".join((self.head, self.base, self.action, self.epoch, previous_base))

    def live_pr(self):
        return api(f"repos/{self.repo}/pulls/{self.number}")

    def require_current_pr(self, *, startup_run=None):
        owner, repo = self.repo.split("/")
        data = api("graphql", "-f", f"query={LIFECYCLE_QUERY}", "-f", f"owner={owner}",
                   "-f", f"repo={repo}", "-F", f"number={self.number}")
        timeline = data["data"]["repository"]["pullRequest"]["timelineItems"]["nodes"]
        lifecycle_types = {"edited": "BaseRefChangedEvent", "ready_for_review": "ReadyForReviewEvent",
                           "reopened": "ReopenedEvent", "synchronize": "HeadRefForcePushedEvent"}
        if any(item["createdAt"] > self.epoch for item in timeline):
            raise Blocked("A newer pull request lifecycle event superseded this attempt.")

        live = self.live_pr()
        if (live["state"] != "open" or live["draft"] is not False or live["base"]["ref"] != "main"
                or (live["head"]["repo"] or {}).get("full_name") != self.repo
                or live["base"]["repo"]["full_name"] != self.repo or live["head"]["sha"] != self.head
                or live["head"]["ref"] != self.pr["head"]["ref"]):
            raise Blocked("The pull request is ineligible or its head was superseded.")
        for item in timeline:
            kind = item["__typename"]
            if item["createdAt"] == self.epoch and kind != lifecycle_types.get(self.action):
                self.require_lifecycle_tie(kind, live, startup_run=startup_run)
        return live

    def require_lifecycle_tie(self, kind, live, *, startup_run=None):
        # A normal push can share a second with a visible lifecycle event but
        # have no timeline entry. Resolve that tie against the live revision
        # and the run order, never against the event type alone.
        if kind in {"ClosedEvent", "ConvertToDraftEvent"}:
            raise Blocked("The live pull request does not resolve the lifecycle timestamp tie.")
        reviews = self.eligible_review_runs()
        # Startup polls for a running row separately. Account for the exact
        # by-ID run when ranking a lagging list, but only use listed reopen evidence.
        candidates = reviews
        if self.matches_review(startup_run) and not any(self.matches_review(run) for run in reviews):
            candidates = [*reviews, startup_run]
        latest = self.select_latest_review(candidates, live=live)
        if not self.matches_review(latest):
            raise Blocked("The latest eligible review does not resolve the lifecycle timestamp tie.")
        if kind == "ReopenedEvent" and not any(
            self.review_event(run)[2:4] == ("reopened", self.epoch)
            and (run["head_sha"] != live["head"]["sha"] or run["run_number"] < latest["run_number"])
            for run in reviews
        ):
            # Closing and reopening can leave the revision unchanged. An
            # earlier run can still look latest until the reopen run appears.
            raise Blocked("The same-second reopen must have an eligible review before it can be superseded.")

    def matches_review(self, run):
        return run is not None and run["display_title"] == self.title and run["head_sha"] == self.head

    def review_event(self, run):
        fields = run["display_title"].removeprefix(self.prefix).split(" | ")
        if len(fields) != 5 or not TIMESTAMP.fullmatch(fields[3]):
            raise Blocked("An eligible review run has an invalid PR event timestamp.")
        return tuple(fields)

    def review_order(self, run):
        _, _, _, epoch, _ = self.review_event(run)
        # An attempt only breaks a tie between rows for the same workflow run.
        return epoch, run["run_number"], run["run_attempt"]

    def eligible_review_runs(self):
        # Run creation is a lower bound for discovery, not event ordering:
        # GitHub can create a run for an older event after a newer one's run.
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
                if not identified_run(self.repo, run) or not title.startswith(self.prefix):
                    continue
                _, _, action, epoch, previous_base = self.review_event(run)
                if epoch >= self.epoch and action in REFRESH_ACTIONS and (action != "edited" or previous_base != "-"):
                    reviews.append(run)
        return reviews

    def select_latest_review(self, reviews, *, live=None):
        options = [(self.review_event(run), run) for run in reviews]
        if not options:
            return None
        newest_epoch = max(event[3] for event, _ in options)
        tied = [(event, run) for event, run in options if event[3] == newest_epoch]
        if len({event[:2] for event, _ in tied}) == 1:
            return max((run for _, run in tied), key=self.review_order)
        live = self.live_pr() if live is None else live
        head, base = live["head"]["sha"], live["base"]["sha"]
        if not all(isinstance(sha, str) and SHA.fullmatch(sha) for sha in (head, base)):
            raise Blocked("GitHub did not report a valid live revision for the review timestamp tie.")

        def revision_order(candidate):
            event, run = candidate
            # Prefer the live head even if main advanced after both reviews.
            # The publisher checks the resulting scope; builds need the exact base.
            return event[0] == run["head_sha"] == head, event[1] == base, *self.review_order(run)

        return max(tied, key=revision_order)[1]

    def latest_review(self, *, live=None):
        return self.select_latest_review(self.eligible_review_runs(), live=live)

class BuildGate(Gate):
    def __init__(self, repository, run_id, attempt, *, historical=False):
        resource = f"repos/{repository}/actions/runs/{run_id}"
        run = api(f"{resource}/attempts/{attempt}" if historical else resource)
        if not identified_run(repository, run) or run["run_attempt"] != attempt:
            raise Blocked("This event is not the latest attempt of the trusted review workflow.")
        title = run["display_title"]
        if not title.startswith(RUN_PREFIX + " "):
            raise Blocked("The review did not identify its pull request revision.")
        number, head, base, action, epoch, previous_base = title.removeprefix(RUN_PREFIX + " ").split(" | ")
        super().__init__(repository, {
            "action": action, "changes": {"base": {"ref": {"from": previous_base}}},
            "pull_request": {"number": number, "updated_at": epoch, "head": {"sha": head, "ref": run["head_branch"]},
                             "base": {"sha": base}},
        })
        if self.title != title or run["head_sha"] != self.head:
            raise Blocked("The review run does not match its event or candidate revision.")
        self.check_suite_id = run["check_suite_id"]
        self.run_number = run["run_number"]
        self.run = run
        self.run_id = run_id
        self.attempt = attempt

    def require_exact_base(self):
        live = self.require_current_pr()
        if live["base"]["sha"] != self.base:
            raise Blocked("The base SHA changed since this event. Request a fresh review and build.")
        return live

    def matches_review(self, run):
        return super().matches_review(run) and run["id"] == self.run_id and run["run_attempt"] == self.attempt

    def require_latest(self, *, live=None):
        latest = self.latest_review(live=live)
        if not self.matches_review(latest):
            raise Blocked("This review run or attempt was superseded.")
        return latest

    def require_latest_success(self, *, live=None):
        latest = self.require_latest(live=live)
        if latest["status"] != "completed" or latest["conclusion"] != "success":
            raise Blocked(f"Review {self.run_id} attempt {self.attempt} has not successfully completed.")

    def require_success(self):
        self.require_latest_success()
        self.require_exact_base()
        verdict = self.require_review_proof()
        live = self.require_exact_base()
        self.require_latest_success()
        print(f"Review {self.run_id} attempt {self.attempt}, PR #{self.number}: {verdict}.")
        return live

    def require_review_proof(self):
        if self.run["status"] != "completed" or self.run["conclusion"] != "success":
            raise Blocked("The review attempt did not complete successfully.")
        jobs = api(f"repos/{self.repo}/actions/runs/{self.run_id}/attempts/{self.attempt}/jobs")["jobs"]
        proofs = [(job, step) for job in jobs for step in (job.get("steps") or [])
                  if step["name"] in PROOF_STEPS and step["status"] == "completed" and step["conclusion"] == "success"]
        if len(proofs) != 1:
            raise Blocked("The latest attempt has no unambiguous passing review verdict.")
        job, step = proofs[0]
        if (job["run_id"] != self.run_id or job["run_attempt"] != self.attempt or job["head_sha"] != self.head
                or job["status"] != "completed" or job["conclusion"] != "success"):
            raise Blocked("The latest attempt has no successful review verdict job.")
        successful = {step["name"] for step in (job.get("steps") or [])
                      if step["status"] == "completed" and step["conclusion"] == "success"}
        if FRESHNESS_STEP not in successful:
            raise Blocked("The review did not use the Rune freshness check. Request a fresh review.")
        self.require_main_deployment(job)
        return step["name"]

    def started_in_review_environment(self):
        # A failed or cancelled review needs no verdict. It must still be a
        # check run that actually started in the main-only environment.
        resource = f"repos/{self.repo}/actions/runs/{self.run_id}/attempts/{self.attempt}/jobs"
        deadline = time.monotonic() + REVIEW_SETUP_TIMEOUT
        while (remaining := deadline - time.monotonic()) > 0:
            jobs = api(resource, timeout=min(GITHUB_API_TIMEOUT, remaining))["jobs"]
            waiting_for_setup = False
            for job in jobs:
                if (job["name"] != REVIEW_START_JOB or job["run_id"] != self.run_id
                        or job["run_attempt"] != self.attempt or job["head_sha"] != self.head
                        or job["status"] != "completed" or job["conclusion"] not in {"success", "failure", "cancelled", "timed_out"}):
                    continue
                setup = next((step for step in job.get("steps") or [] if step["name"] == "Set up job"), None)
                if setup is None or setup["status"] != "completed":
                    waiting_for_setup = True
                elif setup["conclusion"] == "success":
                    self.require_main_deployment(job)
                    return True
            if not waiting_for_setup:
                return False
            # GitHub can report the job complete before publishing its steps.
            time.sleep(max(0, min(5, deadline - time.monotonic())))
        return False

    def require_main_deployment(self, job):
        # GitHub attaches a deployment to the actual job check run when it runs
        # in an environment. A PR can imitate a run name or step, but cannot
        # attach a deployment to a check via the public Checks API or run
        # a job in this environment from a ref its branch policy prohibits.
        job_id = int(job["id"])
        check = api(f"repos/{self.repo}/check-runs/{job_id}")
        deployment = check.get("deployment") or {}
        if (check["id"] != job_id or check["check_suite"]["id"] != self.check_suite_id
                or check["app"]["slug"] != "github-actions" or check["head_sha"] != self.head
                or check["status"] != "completed" or check["conclusion"] != job["conclusion"]
                or not isinstance(deployment.get("id"), int) or deployment["id"] <= 0
                or deployment.get("original_environment") != REVIEW_ENVIRONMENT
                or deployment.get("environment") != REVIEW_ENVIRONMENT):
            raise Blocked("The review check has no GitHub deployment in the protected review environment.")
        root = f"repos/{self.repo}/environments/{REVIEW_ENVIRONMENT}"
        # GitHub documents Actions: read for these two GET endpoints,
        # including the deployment branch policies.
        environment = api(root)
        policies = api(f"{root}/deployment-branch-policies")
        branch_policy = environment.get("deployment_branch_policy") or {}
        if (environment["name"] != REVIEW_ENVIRONMENT
                or branch_policy.get("custom_branch_policies") is not True
                or branch_policy.get("protected_branches") is not False
                or policies["total_count"] != 1 or len(policies["branch_policies"]) != 1
                or policies["branch_policies"][0]["type"] != "branch"
                or policies["branch_policies"][0]["name"] != "main"
                or environment["updated_at"] > deployment["created_at"]):
            raise Blocked("The review environment must allow only main and predate the review deployment.")

    def require_fresh_checkout(self):
        # Fetch objects into a trusted checkout. Candidate files are never checked out here.
        if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != self.base:
            raise Blocked("Freshness must be evaluated using the reviewed main checkout.")
        subprocess.run(["git", "-c", "credential.helper=!gh auth git-credential", "fetch", "--no-tags", "origin",
                        f"refs/pull/{self.number}/head"], check=True)
        fetched = subprocess.check_output(["git", "rev-parse", "FETCH_HEAD"], text=True).strip()
        if fetched != self.head:
            raise Blocked("The pull request head changed before path selection.")
        subprocess.run(["git", "fetch", "--no-tags", "https://github.com/anomalyco/opencode-rune.git", "refs/heads/dev"],
                       check=True)
        upstream = subprocess.check_output(["git", "rev-parse", "FETCH_HEAD"], text=True).strip()
        if not SHA.fullmatch(upstream):
            raise Blocked("Could not resolve the current canonical Rune dev revision.")
        with tempfile.TemporaryDirectory(dir=os.environ["RUNNER_TEMP"]) as scope:
            try:
                subprocess.run(["bash", ".github/review/scope.sh", self.base, self.head, upstream, scope], check=True)
                mode = (Path(scope) / "freshness-mode").read_text().strip()
            except (OSError, subprocess.CalledProcessError) as error:
                raise Blocked("The reviewed commit did not pass the current Rune freshness and scope checks.") from error
        if mode not in {"standard", "clean-import", "adapted-import"}:
            raise Blocked("The Rune freshness check did not report a recognized mode.")
        if mode != "standard" and self.require_review_proof() != IMPORT_PROOF:
            raise Blocked("This import has no passing compatibility review for the exact review attempt.")

    def changed_paths(self):
        merge_base = unique_merge_base(self.base, self.head)
        paths = subprocess.check_output(["git", "diff", "--no-ext-diff", "--no-textconv", "--no-renames",
                                         "--name-only", "-z", merge_base, self.head, "--"])
        return [os.fsdecode(path) for path in paths.split(b"\0") if path]


def read_worker_event():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    if (os.environ["GITHUB_EVENT_NAME"] == "workflow_dispatch" and os.environ["GITHUB_ACTOR"] == "github-actions[bot]"
            and os.environ["GITHUB_RUN_ATTEMPT"] == "1"):
        match = TAG.fullmatch(os.environ["GITHUB_REF"])
        inputs = event["inputs"]
        if (match and match["pr"] == inputs["pr-number"] and match["review"] == inputs["review-run"]
                and match["review_attempt"] == inputs["review-attempt"]):
            return int(match["pr"]), int(match["review"]), int(match["review_attempt"])
    raise Blocked("Untrusted candidate build ref.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("plan",))
    parser.parse_args()
    repo = os.environ["GITHUB_REPOSITORY"]
    pr_number, run_id, attempt = read_worker_event()
    for retry in range(3):
        try:
            gate = BuildGate(repo, run_id, attempt)
            if os.environ["GITHUB_SHA"] != gate.base or pr_number != gate.number:
                raise Blocked("This workflow is not running from the reviewed main revision.")
            live = gate.require_success()
            break
        except ApiUnavailable:
            if retry == 2:
                raise
            time.sleep(3)
    gate.require_fresh_checkout()
    desktop, web = read_path_selection(gate.changed_paths())
    gate.require_exact_base()
    gate.require_latest_success()
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"pr-number={gate.number}\nhead-ref={live['head']['ref']}\nhead-sha={gate.head}\nbase-sha={gate.base}",
              file=output)
        print(f"desktop={str(desktop).lower()}\nweb={str(web).lower()}", file=output)


if __name__ == "__main__":
    try:
        main()
    except (Blocked, ApiUnavailable) as error:
        raise SystemExit(str(error)) from error
