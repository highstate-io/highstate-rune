"""Trusted dispatch, status publication and cleanup for disposable PR builds."""
import argparse
import json
import os
import re
import secrets
import subprocess
import time
from dataclasses import dataclass
from pathlib import Path

from build_gate import ApiUnavailable, Blocked, BuildGate, BUILD_WORKFLOW, TAG, TAG_PREFIX, api, gh

CONTEXT = "Highstate PR Build"
DISPATCH_TITLE = re.compile(r"Dispatch reviewed PR \| ([1-9][0-9]*) \| ([1-9][0-9]*)")
WORKER_TITLE = "Reviewed PR build | "
ACTIVE = ("queued", "in_progress", "waiting", "requested", "pending")
AGGREGATE_JOB = "Aggregate selected builds"


@dataclass(frozen=True, order=True)
class Owner:
    review: int
    review_attempt: int
    dispatch: int
    dispatch_attempt: int


@dataclass(frozen=True)
class Dispatch:
    gate: BuildGate
    run: dict

    @property
    def owner(self):
        return Owner(self.gate.run_number, self.gate.attempt, self.run["run_number"], self.run["run_attempt"])

    @property
    def tag_prefix(self):
        return f"{TAG_PREFIX}{self.gate.number}-{self.gate.run_id}-{self.gate.attempt}-{self.run['id']}-{self.run['run_attempt']}-"

    @property
    def target(self):
        base = f"{os.environ['GITHUB_SERVER_URL']}/{self.gate.repo}/actions/runs/{self.run['id']}"
        return f"{base}/attempts/{self.owner.dispatch_attempt}#review-{self.owner.review}-{self.owner.review_attempt}-build-{self.owner.dispatch}"


def build_run(repository, run, event):
    return (run["event"] == event and run["path"].split("@", 1)[0] == f".github/workflows/{BUILD_WORKFLOW}"
            and (run["repository"] or {}).get("full_name") == repository)


def worker_tag(repository, run):
    if not build_run(repository, run, "workflow_dispatch") or run["actor"]["login"] != "github-actions[bot]":
        return None
    title = run["display_title"]
    if not title.startswith(WORKER_TITLE):
        return None
    tag = title.removeprefix(WORKER_TITLE)
    if run.get("head_branch") not in (None, tag, f"refs/tags/{tag}"):
        return None
    return TAG.fullmatch(f"refs/tags/{tag}")


def dispatch_metadata(repository, run):
    if not build_run(repository, run, "workflow_run"):
        raise Blocked("This is not a trusted PR build dispatcher.")
    review = DISPATCH_TITLE.fullmatch(run["display_title"])
    if not review:
        raise Blocked("The dispatcher did not identify a review attempt.")
    gate = BuildGate(repository, *map(int, review.groups()), historical=True)
    return Dispatch(gate, run)


def worker_metadata(repository, run, tag):
    router = api(f"repos/{repository}/actions/runs/{int(tag['dispatch'])}/attempts/{int(tag['dispatch_attempt'])}")
    dispatch = dispatch_metadata(repository, router)
    if (not tag.string.startswith(f"refs/tags/{dispatch.tag_prefix}")
            or run["head_sha"] != dispatch.gate.base):
        raise Blocked("Worker tag does not match the dispatcher and reviewed main revision.")
    return dispatch


def event_source():
    payload = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    if (os.environ["GITHUB_EVENT_NAME"] != "workflow_run" or os.environ["GITHUB_REF"] != "refs/heads/main"
            or payload["action"] != "completed"):
        raise Blocked("Only trusted workflow completions on main can manage PR builds.")
    return payload["workflow_run"]


def current_dispatch(repository, source):
    run_id = int(os.environ["GITHUB_RUN_ID"])
    attempt = int(os.environ["GITHUB_RUN_ATTEMPT"])
    router = api(f"repos/{repository}/actions/runs/{run_id}/attempts/{attempt}")
    dispatch = dispatch_metadata(repository, router)
    gate = dispatch.gate
    if (gate.run_id != source["id"] or gate.attempt != source["run_attempt"]
            or os.environ["GITHUB_SHA"] != gate.base):
        raise Blocked("The dispatcher is not running from the reviewed main revision and attempt.")
    gate.require_success()
    return dispatch


def describe_owner(dispatch, target):
    repo = re.escape(f"{os.environ['GITHUB_SERVER_URL']}/{dispatch.gate.repo}/actions/runs/")
    match = re.fullmatch(repo + r"[1-9][0-9]*/attempts/([0-9]+)#review-([0-9]+)-([0-9]+)-build-([0-9]+)", target or "")
    if not match:
        raise Blocked(f"Unexpected owner of the {CONTEXT} status.")
    attempt, review, review_attempt, router = map(int, match.groups())
    return Owner(review, review_attempt, router, attempt)


def previous_status(dispatch):
    gate = dispatch.gate
    pages = api(f"repos/{gate.repo}/commits/{gate.head}/statuses?per_page=100", "--paginate", "--slurp")
    return next((row for page in pages for row in page if row["context"] == CONTEXT), None)


def publish_status(dispatch, state, description, *, claim=False):
    # The dispatcher and completion share a queue on the SHA so this read and
    # write cannot race each other. A terminal result can only finish its lease.
    previous = previous_status(dispatch)
    if previous:
        if previous["creator"]["login"] != "github-actions[bot]":
            raise Blocked(f"The {CONTEXT} status was not created by GitHub Actions.")
        owner = describe_owner(dispatch, previous.get("target_url"))
        if owner > dispatch.owner or (owner != dispatch.owner and not claim):
            return False
        if owner == dispatch.owner:
            if previous["target_url"] != dispatch.target or previous["state"] != "pending" or state == "pending":
                return False
    elif not claim:
        return False
    gate = dispatch.gate
    gh("--method", "POST", f"repos/{gate.repo}/statuses/{gate.head}", "--input", "-",
       payload={"context": CONTEXT, "state": state, "description": description, "target_url": dispatch.target})
    return True


def cancel_superseded(dispatch):
    gate = dispatch.gate
    visited = set()
    for status in ACTIVE:
        pages = api(f"repos/{gate.repo}/actions/workflows/{BUILD_WORKFLOW}/runs", "--method", "GET",
                    "--paginate", "--slurp", "-f", "event=workflow_dispatch", "-f", f"status={status}", "-f", "per_page=100")
        for page in pages:
            if page["total_count"] >= 1000:
                raise Blocked("Too many active worker runs to identify superseded builds.")
            for run in page["workflow_runs"]:
                tag = worker_tag(gate.repo, run)
                if tag is None or int(tag["pr"]) != gate.number or run["id"] in visited:
                    continue
                visited.add(run["id"])
                if worker_metadata(gate.repo, run, tag).owner >= dispatch.owner:
                    continue
                resource = f"repos/{gate.repo}/actions/runs/{int(run['id'])}"
                try:
                    gh("--method", "POST", f"{resource}/cancel")
                except ApiUnavailable:
                    if api(resource)["status"] != "completed":
                        raise


def matching_refs(repository, prefix):
    return api(f"repos/{repository}/git/matching-refs/tags/{prefix}")


def remove_tag(repository, ref):
    if not TAG.fullmatch(ref):
        raise Blocked("Ref is not a disposable PR build tag.")
    tag = ref.removeprefix("refs/tags/")
    if any(row["ref"] == ref for row in matching_refs(repository, tag)):
        try:
            gh("--method", "DELETE", f"repos/{repository}/git/{ref}")
        except ApiUnavailable:
            if any(row["ref"] == ref for row in matching_refs(repository, tag)):
                raise


def launch(dispatch):
    gate = dispatch.gate
    if not publish_status(dispatch, "pending", "Waiting for the selected PR builds", claim=True):
        print("A newer or terminal status already owns this build.")
        return
    tag = f"{dispatch.tag_prefix}{secrets.token_hex(16)}"
    ref = f"refs/tags/{tag}"
    try:
        cancel_superseded(dispatch)
        gate.require_fresh_checkout()
        gate.require_current()
        gate.require_latest_success()
        created = json.loads(gh("--method", "POST", f"repos/{gate.repo}/git/refs", "--input", "-",
                                payload={"ref": ref, "sha": gate.base}))
        if created["ref"] != ref or created["object"]["type"] != "commit" or created["object"]["sha"] != gate.base:
            raise Blocked("GitHub did not create an isolated tag at the trusted main revision.")
        gh("--method", "POST", f"repos/{gate.repo}/actions/workflows/{BUILD_WORKFLOW}/dispatches", "--input", "-",
           payload={"ref": tag, "inputs": {"pr-number": str(gate.number), "review-run": str(gate.run_id),
                                          "review-attempt": str(gate.attempt)}})
    except (ApiUnavailable, Blocked, ValueError, KeyError, subprocess.CalledProcessError):
        publish_status(dispatch, "failure", "PR build dispatch failed or was superseded")
        raise
    print(f"Dispatched read-only PR candidate jobs on {ref}.")


def completed_build(repository, run, dispatch, tag):
    if tag is None:
        # Success means the dispatcher handed off; only the worker can finish that status.
        if run["conclusion"] != "success":
            dispatch.gate.require_review_proof()
            publish_status(dispatch, "failure", "PR build dispatcher failed or was cancelled", claim=True)
        return
    if run["run_attempt"] != 1:
        return
    gate = dispatch.gate
    if run["conclusion"] != "success":
        publish_status(dispatch, "failure", "Selected PR builds failed, were skipped, or were cancelled")
        return
    jobs = api(f"repos/{repository}/actions/runs/{int(run['id'])}/attempts/1/jobs")["jobs"]
    results = [job for job in jobs if job["name"] == AGGREGATE_JOB]
    if (len(results) != 1 or results[0]["run_id"] != run["id"] or results[0]["run_attempt"] != 1
            or results[0]["head_sha"] != gate.base or results[0]["status"] != "completed"
            or results[0]["conclusion"] != "success"):
        publish_status(dispatch, "failure", "PR builds did not report all selected results")
        return
    try:
        gate.require_current()
        gate.require_latest_success()
    except Blocked:
        publish_status(dispatch, "failure", "PR build was superseded")
        return
    steps = results[0].get("steps") or []
    no_builds = any(step["name"] == "No build paths matched" and step["conclusion"] == "success" for step in steps)
    publish_status(dispatch, "success", "No build paths matched" if no_builds else "All selected PR builds passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("prepare", "dispatch", "authorize-worker", "inspect", "complete", "cleanup"))
    mode = parser.parse_args().mode
    repository = os.environ["GITHUB_REPOSITORY"]
    if mode == "authorize-worker":
        run = api(f"repos/{repository}/actions/runs/{int(os.environ['GITHUB_RUN_ID'])}")
        tag = worker_tag(repository, run)
        if (tag is None or tag.string != os.environ["GITHUB_REF"] or run["run_attempt"] != 1):
            raise Blocked("This is not the first attempt at an isolated PR worker.")
        dispatch = worker_metadata(repository, run, tag)
        for retry in range(3):
            status = previous_status(dispatch)
            if status is not None:
                if (status["target_url"] == dispatch.target and status["state"] == "pending"
                        and status["creator"]["login"] == "github-actions[bot]"):
                    return
                if describe_owner(dispatch, status["target_url"]) >= dispatch.owner:
                    break
            if retry < 2:
                time.sleep(2)
        raise Blocked("The dispatcher no longer owns the pending PR build status.")
    source = event_source()
    if mode in ("prepare", "dispatch"):
        dispatch = current_dispatch(repository, source)
        if mode == "dispatch":
            launch(dispatch)
            return
    else:
        tag = worker_tag(repository, source)
        if tag is None and not build_run(repository, source, "workflow_run"):
            return
        if tag is not None:
            dispatch = worker_metadata(repository, source, tag)
        else:
            if source["conclusion"] == "success" or not DISPATCH_TITLE.fullmatch(source["display_title"]):
                return
            dispatch = dispatch_metadata(repository, source)
        if mode == "complete":
            completed_build(repository, source, dispatch, tag)
            return
        if mode == "cleanup":
            if tag is not None:
                remove_tag(repository, tag.string)
            else:
                for row in matching_refs(repository, dispatch.tag_prefix):
                    remove_tag(repository, row["ref"])
            return
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"head-sha={dispatch.gate.head}", file=output)


if __name__ == "__main__":
    try:
        main()
    except (Blocked, ApiUnavailable) as error:
        raise SystemExit(str(error)) from error
