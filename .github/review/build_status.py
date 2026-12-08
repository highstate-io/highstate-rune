"""Trusted dispatch, status publication and cleanup for disposable PR builds."""
import argparse
import json
import os
import re
import secrets
import subprocess
import time
from dataclasses import dataclass
from enum import Enum, auto
from hashlib import sha256
from pathlib import Path

from build_gate import (ApiNotFound, ApiUnavailable, Blocked, BuildGate, Gate, BUILD_WORKFLOW, GITHUB_API_TIMEOUT, RUN_PREFIX, SHA, TAG, TAG_PREFIX,
                        TIMESTAMP, WORKFLOW, api, gh, identified_run, read_worker_event)

LIFECYCLE_WORKFLOW = "highstate-rune-pr-lifecycle.yml"
RESULT_WORKFLOW = "highstate-rune-pr-build-result.yml"
DISPATCH_TITLE = re.compile(r"Dispatch reviewed PR \| (?P<review>[1-9][0-9]*) \| (?P<attempt>[1-9][0-9]*)(?: \| (?P<number>[1-9][0-9]*) \| (?P<title>.+))?")
WORKER_TITLE = "Reviewed PR build | "
REVIEW_RECORD = re.compile(rf"({SHA.pattern}) ([1-9][0-9]*) ({TIMESTAMP.pattern})")
REVIEW_TITLE_RECORD = re.compile(
    rf"{re.escape(RUN_PREFIX)} ([1-9][0-9]*) \| ({SHA.pattern}) \| ({SHA.pattern})"
    rf" \| [a-z_]+ \| ({TIMESTAMP.pattern}) \| .+"
)
ACTIVE = ("queued", "in_progress", "waiting", "requested", "pending")
AGGREGATE_JOB = "Aggregate selected builds"
JOB_CONCLUSIONS = ("success", "failure", "cancelled", "timed_out", "skipped", "neutral", "action_required", "stale", "startup_failure")
DISPATCH_COMPLETION_TIMEOUT = 90
AGGREGATE_LOOKUP_TIMEOUT = 30
REVIEW_START_TIMEOUT = 25
WORKER_COMPLETION_TIMEOUT = 230 * 60
LIFECYCLE_MARKER = rf"-lifecycle-(?P<event_time>{TIMESTAMP.pattern})-(?P<event_key>[0-9a-f]{{64}})"


@dataclass(frozen=True, order=True)
class Owner:
    epoch: str
    review: int
    review_attempt: int
    dispatch: int
    dispatch_attempt: int


@dataclass(frozen=True)
class LifecycleMarker:
    epoch: str
    key: str


class CompletionEvidence(Enum):
    STORED_RUN = auto()
    DELETED_WORKER = auto()


@dataclass(frozen=True)
class AwaitingWorker:
    deadline: float


@dataclass(frozen=True)
class ObservingActiveWorker:
    deadline: float


@dataclass(frozen=True)
class FinishedWorker:
    run: dict


@dataclass(frozen=True)
class WorkerPollTimer:
    now: float


class WorkerObservation(Enum):
    ACTIVE = auto()
    UNAVAILABLE = auto()


class WorkerInspectionEnd(Enum):
    RESUME = auto()
    UNVERIFIED = auto()


class WorkerPollEffect(Enum):
    FETCH = auto()
    WAIT = auto()


def status_context(gate):
    return f"Highstate PR Build / PR #{gate.number}"


def status_target(gate, run_id, attempt, owner):
    base = f"{os.environ['GITHUB_SERVER_URL']}/{gate.repo}/actions/runs/{run_id}/attempts/{attempt}"
    return (f"{base}#pr-{gate.number}-event-{owner.epoch or 'none'}"
            f"-review-{owner.review}-{owner.review_attempt}-build-{owner.dispatch}")


@dataclass(frozen=True)
class MissingReview:
    # Enough to compare exact status bindings; never authorizes a build or success.
    repo: str
    number: int
    head: str
    base: str
    epoch: str
    run_number: int
    run_id: int
    attempt: int


@dataclass(frozen=True)
class Review:
    gate: BuildGate | MissingReview

    @property
    def owner(self):
        return Owner(self.gate.epoch, self.gate.run_number, self.gate.attempt, 0, self.gate.attempt)

    @property
    def target(self):
        return status_target(self.gate, self.gate.run_id, self.gate.attempt, self.owner)


@dataclass(frozen=True)
class Dispatch:
    gate: BuildGate | MissingReview
    run: dict

    @property
    def owner(self):
        return Owner(self.gate.epoch, self.gate.run_number, self.gate.attempt, self.run["run_number"], self.run["run_attempt"])

    @property
    def tag_prefix(self):
        return f"{TAG_PREFIX}{self.gate.number}-{self.gate.run_id}-{self.gate.attempt}-{self.run['id']}-{self.run['run_attempt']}-"

    @property
    def target(self):
        return status_target(self.gate, self.run["id"], self.owner.dispatch_attempt, self.owner)


@dataclass(frozen=True)
class Worker:
    dispatch: Dispatch
    run_id: int
    nonce: str

    @property
    def gate(self):
        return self.dispatch.gate

    @property
    def owner(self):
        return self.dispatch.owner

    @property
    def ref(self):
        return f"refs/tags/{self.dispatch.tag_prefix}{self.nonce}"

    @property
    def target(self):
        target = status_target(self.gate, self.run_id, 1, self.owner)
        return (f"{target}-dispatcher-{self.dispatch.run['id']}-{self.owner.dispatch_attempt}"
                f"-worker-{self.run_id}-{self.nonce}")


@dataclass(frozen=True)
class WorkerWithoutDispatcher:
    gate: MissingReview
    tag: re.Match
    run_id: int

    @property
    def ref(self):
        return self.tag.string

    def owns_pending(self, status):
        if not status or status["creator"]["login"] != "github-actions[bot]" or status["state"] != "pending":
            return False
        try:
            dispatcher, owner, binding = status_identity(self.gate, status["target_url"])
        except Blocked:
            return False
        return (binding == (self.run_id, self.ref.rsplit("-", 1)[-1])
                and dispatcher == int(self.tag["dispatch"]) and owner.dispatch_attempt == int(self.tag["dispatch_attempt"])
                and owner.dispatch > 0 and owner.epoch == self.gate.epoch
                and owner.review == self.gate.run_number and owner.review_attempt == self.gate.attempt)


def build_run(repository, run, event):
    return (run["event"] == event and run["path"].split("@", 1)[0] == f".github/workflows/{BUILD_WORKFLOW}"
            and (run["repository"] or {}).get("full_name") == repository)


def require_canonical_runs(repository, workflow, ref, *runs, request=None):
    path = f".github/workflows/{workflow}"
    registered = (request or api)(f"repos/{repository}/actions/workflows/{workflow}")
    if registered["path"] != path:
        raise Blocked("GitHub did not identify the canonical workflow file.")
    for run in runs:
        actual_path, separator, source_ref = run["path"].partition("@")
        if (run["workflow_id"] != registered["id"] or actual_path != path
                or (separator and source_ref not in (ref, ref.split("/", 2)[2]))
                or (run["repository"] or {}).get("full_name") != repository):
            raise Blocked("The GitHub run does not match the canonical workflow identity.")


def require_completed_source(source, stored):
    keys = ("id", "run_attempt", "workflow_id", "event", "head_sha", "display_title", "conclusion")
    if (source["status"] != "completed" or stored["status"] != "completed" or not stored["conclusion"]
            or any(source[key] != stored[key] for key in keys)):
        raise Blocked("The completion event does not match the historical GitHub attempt.")


def worker_tag(repository, run):
    if not build_run(repository, run, "workflow_dispatch") or run["actor"]["login"] != "github-actions[bot]":
        return None
    title = run["display_title"]
    if not title.startswith(WORKER_TITLE):
        return None
    tag, separator, record = title.removeprefix(WORKER_TITLE).partition(" | ")
    if separator and not REVIEW_RECORD.fullmatch(record):
        return None
    if run.get("head_branch") not in (None, tag, f"refs/tags/{tag}"):
        return None
    return TAG.fullmatch(f"refs/tags/{tag}")


def dispatch_metadata(repository, run, *, completion=False):
    if not build_run(repository, run, "workflow_run"):
        raise Blocked("This is not a trusted PR build dispatcher.")
    review = DISPATCH_TITLE.fullmatch(run["display_title"])
    if not review:
        raise Blocked("The dispatcher did not identify a review attempt.")
    run_id, attempt = int(review["review"]), int(review["attempt"])
    try:
        gate = BuildGate(repository, run_id, attempt, historical=True)
    except ApiNotFound:
        record = REVIEW_TITLE_RECORD.fullmatch(review["title"] or "")
        if not completion or not record:
            raise
        require_canonical_runs(repository, BUILD_WORKFLOW, "refs/heads/main", run)
        pr, head, base, epoch = record.groups()
        gate = MissingReview(repository, int(pr), head, base, epoch, int(review["number"]), run_id, attempt)
    else:
        if review["title"] and (review["title"] != gate.title or int(review["number"]) != gate.run_number):
            raise Blocked("The dispatcher does not match the reviewed event.")
    return Dispatch(gate, run)


def worker_metadata(repository, run, tag, *, completion=False):
    record = REVIEW_RECORD.fullmatch(run["display_title"].rsplit(" | ", 1)[-1])
    try:
        router = api(f"repos/{repository}/actions/runs/{int(tag['dispatch'])}/attempts/{int(tag['dispatch_attempt'])}")
    except ApiNotFound:
        if not completion or not record or run["run_attempt"] != 1:
            raise
        head, review_number, epoch = record.groups()
        gate = MissingReview(repository, int(tag["pr"]), head, run["head_sha"], epoch,
                             int(review_number), int(tag["review"]), int(tag["review_attempt"]))
        return WorkerWithoutDispatcher(gate, tag, run["id"])
    try:
        dispatch = dispatch_metadata(repository, router, completion=completion)
    except ApiNotFound:
        # dispatch_metadata's only lookup is the historical review attempt.
        if not completion or not record:
            raise
        require_canonical_runs(repository, BUILD_WORKFLOW, "refs/heads/main", router)
        title = DISPATCH_TITLE.fullmatch(router["display_title"])
        if (not title or title["review"] != tag["review"] or title["attempt"] != tag["review_attempt"]
                or router["id"] != int(tag["dispatch"]) or router["run_attempt"] != int(tag["dispatch_attempt"])):
            raise Blocked("The worker does not match the recorded dispatcher attempt.")
        head, review_number, epoch = record.groups()
        dispatch = Dispatch(MissingReview(repository, int(tag["pr"]), head, router["head_sha"], epoch,
                                          int(review_number), int(tag["review"]), int(tag["review_attempt"])), router)
    if record and record.groups() != (dispatch.gate.head, str(dispatch.gate.run_number), dispatch.gate.epoch):
        raise Blocked("The worker does not match the reviewed head and event.")
    prefix = f"refs/tags/{dispatch.tag_prefix}"
    if not tag.string.startswith(prefix) or run["head_sha"] != dispatch.gate.base:
        raise Blocked("Worker tag does not match the dispatcher and reviewed main revision.")
    return Worker(dispatch, int(run["id"]), tag.string.removeprefix(prefix))


def event_source():
    payload = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    if (os.environ["GITHUB_EVENT_NAME"] != "workflow_run" or os.environ["GITHUB_REF"] != "refs/heads/main"
            or payload["action"] != "completed"):
        raise Blocked("Only trusted workflow completions on main can manage PR builds.")
    return payload["workflow_run"]


def result_worker_id(repository):
    if (os.environ["GITHUB_REF"] != "refs/heads/main"
            or os.environ["GITHUB_WORKFLOW_REF"] != f"{repository}/.github/workflows/{RESULT_WORKFLOW}@refs/heads/main"
            or os.environ["GITHUB_ACTOR"] != "github-actions[bot]"):
        raise Blocked("Only the trusted dispatcher can request worker result inspection.")
    payload = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    worker_id = (payload.get("inputs") or {}).get("worker-run", "")
    if not isinstance(worker_id, str) or not re.fullmatch(r"[1-9][0-9]*", worker_id):
        raise Blocked("The result workflow needs the exact worker run ID.")
    return int(worker_id)


def worker_observation(repository, worker_id, run):
    if worker_tag(repository, run) is None or run["id"] != worker_id or run["run_attempt"] != 1:
        raise Blocked("The requested run is not an isolated PR build worker.")
    if run["status"] == "completed" and run["conclusion"] in JOB_CONCLUSIONS:
        return FinishedWorker(run)
    if run["status"] in ACTIVE or (run["status"] == "completed" and run["conclusion"] is None):
        return WorkerObservation.ACTIVE
    raise Blocked("The requested worker has no verifiable terminal result.")


def step_worker_inspection(state, event):
    if isinstance(event, FinishedWorker):
        return event, None
    if event is WorkerObservation.ACTIVE:
        return ObservingActiveWorker(state.deadline), WorkerPollEffect.WAIT
    if event is WorkerObservation.UNAVAILABLE:
        return state, WorkerPollEffect.WAIT
    if event.now < state.deadline:
        return state, WorkerPollEffect.FETCH
    end = WorkerInspectionEnd.RESUME if isinstance(state, ObservingActiveWorker) else WorkerInspectionEnd.UNVERIFIED
    return end, None


def inspect_worker(repository, worker_id):
    resource = f"repos/{repository}/actions/runs/{worker_id}/attempts/1"
    state = AwaitingWorker(time.monotonic() + WORKER_COMPLETION_TIMEOUT)
    effect = WorkerPollEffect.FETCH
    print(f"Inspecting isolated worker {worker_id}, attempt 1.", flush=True)
    while effect is not None:
        remaining = state.deadline - time.monotonic()
        if effect is WorkerPollEffect.FETCH and remaining > 0:
            try:
                run = api(resource, timeout=min(GITHUB_API_TIMEOUT, remaining))
            except ApiUnavailable:
                event = WorkerObservation.UNAVAILABLE
            else:
                event = worker_observation(repository, worker_id, run)
        else:
            time.sleep(max(0, min(45, remaining)))
            event = WorkerPollTimer(time.monotonic())
        state, effect = step_worker_inspection(state, event)
    return state


def worker_result_record(run):
    keys = ("id", "run_attempt", "workflow_id", "event", "path", "head_sha", "head_branch",
            "display_title", "status", "conclusion")
    return {**{key: run.get(key) for key in keys},
            "repository": {"full_name": run["repository"]["full_name"]},
            "actor": {"login": run["actor"]["login"]}}


def trusted_pr_event(repository, workflow):
    if (os.environ["GITHUB_EVENT_NAME"] != "pull_request_target" or os.environ["GITHUB_REF"] != "refs/heads/main"
            or os.environ["GITHUB_WORKFLOW_REF"] != f"{repository}/.github/workflows/{workflow}@refs/heads/main"):
        raise Blocked("Only the trusted main workflow can manage this PR event.")
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    expected = Gate(repository, event)
    if expected.base != os.environ["GITHUB_SHA"]:
        raise Blocked("This workflow does not match the main revision from the PR event.")
    return expected


def current_review(repository):
    expected = trusted_pr_event(repository, WORKFLOW)
    run_id = int(os.environ["GITHUB_RUN_ID"])
    attempt = int(os.environ["GITHUB_RUN_ATTEMPT"])
    deadline = time.monotonic() + REVIEW_START_TIMEOUT
    while time.monotonic() < deadline:
        try:
            gate = BuildGate(repository, run_id, attempt)
            if gate.title != expected.title:
                raise Blocked("The review does not match the authorized main event and revision.")
            live = gate.require_current_pr(startup_run=gate.run)
            if time.monotonic() >= deadline:
                break
            # Compare against the authenticated run even when the listing lags.
            # Only a running row from the listing can authorize status ownership.
            reviews = gate.eligible_review_runs()
            visible = any(gate.matches_review(run) for run in reviews)
            latest = gate.select_latest_review(reviews if visible else [*reviews, gate.run], live=live)
            if not gate.matches_review(latest):
                raise Blocked("This review run or attempt was superseded.")
            if visible:
                if latest["status"] == "in_progress" and time.monotonic() < deadline:
                    return Review(gate)
                if latest["status"] not in ACTIVE:
                    raise Blocked("Only the current running review can begin a build status.")
        except ApiUnavailable:
            pass
        remaining = deadline - time.monotonic()
        if remaining > 0:
            time.sleep(min(2, remaining))
    raise Blocked("GitHub did not list the current review attempt as running before timeout.")


def start_review(review):
    if not publish_status(review, "pending", "Waiting for Rune freshness and PR review"):
        raise Blocked("A newer or terminal status already owns this review.")
    cancel_superseded(review)


def failed_review(repository, source):
    if (source["conclusion"] in (None, "success") or not identified_run(repository, source)
            or not source["display_title"].startswith(RUN_PREFIX + " ")):
        return None
    gate = BuildGate(repository, int(source["id"]), int(source["run_attempt"]), historical=True)
    require_canonical_runs(repository, WORKFLOW, "refs/heads/main", source, gate.run)
    require_completed_source(source, gate.run)
    # This proves a result for the event, not that the review entered the
    # protected environment or acquired the right to authorize a build.
    return Review(gate)


def complete_review(review):
    gate = review.gate
    previous = previous_status(gate)
    reason = "Rune freshness or PR review failed, was skipped, or was cancelled"
    if owns_pending_status(previous, review.target):
        # An exact lease can be closed even after the PR moves.
        write_status(gate, "failure", reason, review.target)
        return
    older_green, old = superseded_green(gate, previous)
    marker = pending_lifecycle_marker(gate, previous)
    if marker_matches(gate, marker) or marker_precedes(gate, marker) or older_green:
        # The result can also reach the serialized queue before the lifecycle
        # job. In that case settle the older green directly.
        live = gate.require_current_pr()
        gate.require_latest(live=live)
        write_status(gate, "failure", reason, review.target)
        return
    # GitHub re-runs the same workflow revision on the same run ID. If this
    # was a retry of the review behind an authenticated green status, we can
    # invalidate that green without pretending the retry ever held a lease.
    if old is not None and old.gate.run_id == gate.run_id and old.gate.attempt < gate.attempt:
        gate.require_current_pr()
        gate.require_latest()
        require_new_review(gate)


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
    if not gate.started_in_review_environment():
        raise Blocked("This review did not start in the protected status job. Request a fresh review.")
    return dispatch


def status_identity(gate, target):
    repo = re.escape(f"{os.environ['GITHUB_SERVER_URL']}/{gate.repo}/actions/runs/")
    match = re.fullmatch(
        repo + rf"(?P<run>[1-9][0-9]*)/attempts/(?P<attempt>[1-9][0-9]*)#pr-{gate.number}"
        rf"-event-(?P<epoch>{TIMESTAMP.pattern}|none)-review-(?P<review>[0-9]+)-(?P<review_attempt>[0-9]+)"
        r"-build-(?P<dispatch>[0-9]+)(?:-dispatcher-(?P<dispatcher_id>[1-9][0-9]*)"
        r"-(?P<dispatcher_attempt>[1-9][0-9]*)-worker-(?P<worker_id>[1-9][0-9]*)-(?P<nonce>[0-9a-f]{32}))?"
        rf"(?:{LIFECYCLE_MARKER})?",
        target or "",
    )
    if not match:
        raise Blocked(f"Unexpected owner of the {status_context(gate)} status.")
    run, attempt, review, review_attempt, dispatch_number = (
        int(match[field]) for field in ("run", "attempt", "review", "review_attempt", "dispatch")
    )
    epoch = match["epoch"]
    if epoch == "none":
        if review or review_attempt or dispatch_number or match["worker_id"]:
            raise Blocked(f"Unexpected neutral owner of the {status_context(gate)} status.")
        return run, Owner("", 0, 0, 0, attempt), None
    if match["event_key"]:
        raise Blocked("Only a neutral status can carry a lifecycle event.")
    # Worker links carry the dispatcher's identity separately from the page they open.
    if match["worker_id"]:
        if match["run"] != match["worker_id"] or attempt != 1:
            raise Blocked(f"Unexpected worker binding of the {status_context(gate)} status.")
        owner = Owner(epoch, review, review_attempt, dispatch_number, int(match["dispatcher_attempt"]))
        return int(match["dispatcher_id"]), owner, (run, match["nonce"])
    return run, Owner(epoch, review, review_attempt, dispatch_number, attempt), None


def describe_owner(reporting, target):
    return status_identity(reporting.gate, target)[1]


def outranks(reporting, other):
    owner = reporting.owner
    if owner.epoch != other.epoch or owner.review == other.review:
        return owner > other
    # Event time and the status URL alone cannot distinguish two reviewed
    # bases. Use the same live-revision ordering as the review gate, but never
    # take a lease from a run that hasn't appeared in the listing yet.
    gate = reporting.gate
    reviews = gate.eligible_review_runs()
    return (any(run["run_number"] == other.review for run in reviews)
            and gate.matches_review(gate.select_latest_review(reviews)))


def status_history(gate):
    pages = api(f"repos/{gate.repo}/commits/{gate.head}/statuses?per_page=100", "--paginate", "--slurp")
    context = status_context(gate)
    return (row for page in pages for row in page if row["context"] == context)


def previous_status(gate):
    return next(status_history(gate), None)


def write_status(gate, state, description, target):
    gh("--method", "POST", f"repos/{gate.repo}/statuses/{gate.head}", "--input", "-",
       payload={"context": status_context(gate), "state": state, "description": description, "target_url": target})


def completed_dispatch_job(dispatch, *, request=None):
    run = dispatch.run
    jobs = (request or api)(f"repos/{dispatch.gate.repo}/actions/runs/{run['id']}/attempts/{run['run_attempt']}/jobs")["jobs"]
    return next((job for job in jobs if job["name"] == "dispatch" and job["run_id"] == run["id"]
                 and job["run_attempt"] == run["run_attempt"] and job["status"] == "completed" and job["conclusion"]), None)


def await_successful_dispatch(dispatch):
    # GitHub can start a dispatched worker before it has recorded the result
    # of the dispatcher's last step. Wait for this exact historical attempt.
    repository = dispatch.gate.repo
    expected = dispatch.run
    resource = f"repos/{repository}/actions/runs/{expected['id']}/attempts/{expected['run_attempt']}"
    identity = ("id", "run_attempt", "run_number", "workflow_id", "event", "head_sha", "display_title")
    deadline = time.monotonic() + DISPATCH_COMPLETION_TIMEOUT

    def remaining_budget():
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise ApiUnavailable("Dispatcher completion could not be verified before timeout. Retry the lookup.")
        return remaining

    def request(resource):
        return api(resource, timeout=min(GITHUB_API_TIMEOUT, remaining_budget()))

    while True:
        try:
            run = request(resource)
            if any(run[key] != expected[key] for key in identity):
                raise Blocked("The dispatcher attempt does not match the reviewed worker tag.")
            if run["status"] == "completed" and run["conclusion"]:
                require_canonical_runs(repository, BUILD_WORKFLOW, "refs/heads/main", run, request=request)
                if run["conclusion"] != "success":
                    raise Blocked("The dispatcher failed or was cancelled.")
                job = completed_dispatch_job(dispatch, request=request)
                if job:
                    if job["conclusion"] != "success":
                        raise Blocked("The dispatch job did not succeed.")
                    remaining_budget()
                    return
        except ApiUnavailable:
            # The run and its jobs may become visible at different times.
            pass
        time.sleep(min(3, remaining_budget()))


def previous_green_dispatch(gate, previous):
    run_id, owner, binding = status_identity(gate, previous["target_url"])
    if owner.dispatch <= 0:
        return None
    router = api(f"repos/{gate.repo}/actions/runs/{run_id}/attempts/{owner.dispatch_attempt}")
    require_canonical_runs(gate.repo, BUILD_WORKFLOW, "refs/heads/main", router)
    old = dispatch_metadata(gate.repo, router)
    target = Worker(old, *binding).target if binding is not None else old.target
    if (target != previous["target_url"] or old.gate.head != gate.head
            or router["status"] != "completed" or router["conclusion"] != "success"):
        return None
    require_canonical_runs(gate.repo, WORKFLOW, "refs/heads/main", old.gate.run)
    job = completed_dispatch_job(old)
    return old if job and job["conclusion"] == "success" else None


def lifecycle_event_key(gate):
    return sha256(gate.title.encode()).hexdigest()


def pending_lifecycle_marker(gate, status):
    if not status or status["state"] != "pending" or status["creator"]["login"] != "github-actions[bot]":
        return None
    target = status.get("target_url") or ""
    match = re.search(LIFECYCLE_MARKER + "$", target)
    if not match:
        return None
    status_identity(gate, target)
    return LifecycleMarker(match["event_time"], match["event_key"])


def marker_matches(gate, marker):
    return marker is not None and marker.epoch == gate.epoch and marker.key == lifecycle_event_key(gate)


def marker_precedes(gate, marker):
    if marker is None or marker_matches(gate, marker):
        return False
    if marker.epoch != gate.epoch:
        return marker.epoch < gate.epoch
    # GitHub timestamps have second precision. A different event at the same
    # time can be superseded only when both events are visible in run history.
    reviews = gate.eligible_review_runs()
    if not any(sha256(run["display_title"].encode()).hexdigest() == marker.key for run in reviews):
        return False
    return gate.matches_review(gate.select_latest_review(reviews))


def require_new_review(gate, *, lifecycle=False):
    # This is not a review attempt's lease. It only prevents an older green
    # from remaining valid until an authenticated review claims the status.
    attempt = int(os.environ["GITHUB_RUN_ATTEMPT"])
    target = status_target(gate, int(os.environ["GITHUB_RUN_ID"]), attempt, Owner("", 0, 0, 0, attempt))
    if lifecycle:
        target += f"-lifecycle-{gate.epoch}-{lifecycle_event_key(gate)}"
    write_status(gate, "pending", "A new trusted PR review is required", target)


def superseded_green(gate, previous):
    if not previous or previous["state"] != "success" or previous["creator"]["login"] != "github-actions[bot]":
        return False, None
    created = previous.get("created_at")
    if not isinstance(created, str) or not TIMESTAMP.fullmatch(created):
        raise Blocked("GitHub did not report a valid creation timestamp for the PR build status.")
    # A worker may post green just after a newer PR event. Only consult run
    # history when the status timestamp alone cannot establish that it is old.
    if created < gate.epoch:
        return True, None
    try:
        owner = previous_green_dispatch(gate, previous)
    except (ApiUnavailable, Blocked) as error:
        print(f"Leaving the build status unchanged because its owner could not be verified: {error}")
        return False, None
    return owner is not None and owner.gate.epoch < gate.epoch, owner


def invalidate_older_success(gate):
    gate.require_current_pr()
    previous = previous_status(gate)
    older_green, _ = superseded_green(gate, previous)
    marker = pending_lifecycle_marker(gate, previous)
    if older_green or marker_precedes(gate, marker):
        gate.require_current_pr()
        require_new_review(gate, lifecycle=True)


def publish_status(reporting, state, description):
    # All writers for this PR and SHA share a queue. Only pending may change the owner;
    # a terminal result must close the exact pending status it already owns.
    previous = previous_status(reporting.gate)
    if state == "pending":
        if previous and previous["creator"]["login"] != "github-actions[bot]":
            raise Blocked(f"The {status_context(reporting.gate)} status was not created by GitHub Actions.")
        if previous and not outranks(reporting, describe_owner(reporting, previous.get("target_url"))):
            return False
        marker = pending_lifecycle_marker(reporting.gate, previous)
        if marker is not None and not (marker_matches(reporting.gate, marker) or marker_precedes(reporting.gate, marker)):
            return False
    elif not owns_pending_status(previous, reporting.target):
        return False
    write_status(reporting.gate, state, description, reporting.target)
    return True


def require_review_claim(dispatch):
    # An authorized retry can resume after an earlier dispatcher closed the
    # passing review's pending status without starting a worker.
    previous = previous_status(dispatch.gate)
    if previous and previous["creator"]["login"] == "github-actions[bot]":
        review = Review(dispatch.gate)
        owner = describe_owner(dispatch, previous["target_url"])
        if (owner.epoch == review.owner.epoch and owner.review == review.owner.review
                and owner.review_attempt == review.owner.review_attempt
                and (owner.dispatch > 0 or (previous["target_url"] == review.target and previous["state"] in {"pending", "failure"}))):
            return
    raise Blocked("The exact review attempt does not own the PR build status.")


def owns_pending_status(status, target):
    return (status is not None and status["creator"]["login"] == "github-actions[bot]"
            and status["state"] == "pending" and status["target_url"] == target)


def require_pending_status(reporting):
    worker = isinstance(reporting, Worker)
    retries = 10 if worker else 3
    for retry in range(retries):
        status = previous_status(reporting.gate)
        if owns_pending_status(status, reporting.target):
            return
        # A dispatched runner can see the initial pending status before the
        # dispatcher records the returned ID. An already bound ID is final.
        awaiting_binding = worker and owns_pending_status(status, reporting.dispatch.target)
        if status is not None and not awaiting_binding and not outranks(reporting, describe_owner(reporting, status["target_url"])):
            break
        if retry < retries - 1:
            time.sleep(2)
    raise Blocked("This attempt no longer owns the pending PR build status.")


def bound_worker(dispatch, status):
    if not status or status["creator"]["login"] != "github-actions[bot]" or status["state"] != "pending":
        return None
    run_id, owner, binding = status_identity(dispatch.gate, status["target_url"])
    if binding is not None and run_id == dispatch.run["id"] and owner == dispatch.owner:
        return Worker(dispatch, *binding)
    return None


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
                try:
                    owner = worker_metadata(gate.repo, run, tag).owner
                except ApiNotFound:
                    # Completion will settle a bound worker with a deleted review.
                    # Don't cancel an unverifiable run or strand the next review.
                    continue
                if not outranks(dispatch, owner):
                    continue
                resource = f"repos/{gate.repo}/actions/runs/{int(run['id'])}"
                try:
                    gh("--method", "POST", f"{resource}/cancel")
                except ApiUnavailable:
                    if api(resource)["status"] != "completed":
                        raise


def matching_refs(repository, prefix):
    return api(f"repos/{repository}/git/matching-refs/tags/{prefix}")


def remove_tag(repository, ref, *, commit):
    if not TAG.fullmatch(ref) or not SHA.fullmatch(commit):
        raise Blocked("Cleanup requires a disposable PR build tag and its exact workflow commit.")
    remote = f"{os.environ['GITHUB_SERVER_URL']}/{repository}.git"
    # The lease compares the advertised ref with the expected commit; the
    # receive-pack transaction rejects a ref that changes after advertisement.
    try:
        subprocess.run(
            ["git", "-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential",
             "push", "--no-follow-tags", f"--force-with-lease={ref}:{commit}", remote, f":{ref}"],
            check=True, timeout=GITHUB_API_TIMEOUT,
        )
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
        tag = ref.removeprefix("refs/tags/")
        row = next((row for row in matching_refs(repository, tag) if row["ref"] == ref), None)
        if row is None:
            return
        if (row["object"]["type"], row["object"]["sha"]) != ("commit", commit):
            raise Blocked("The tag no longer points at its recorded workflow commit.") from error
        raise ApiUnavailable("Could not delete the tag with its expected commit. Retry cleanup.") from error


class WorkerHandoffPhase(Enum):
    DISPATCHING = auto()
    FAILED = auto()


@dataclass(frozen=True)
class RequestingWatcher:
    worker: Worker


@dataclass(frozen=True)
class BindingWorker:
    worker: Worker


@dataclass(frozen=True)
class WorkerBound:
    worker: Worker


class WorkerHandoffEvent(Enum):
    WATCHER_ACCEPTED = auto()
    BINDING_WRITTEN = auto()
    FAILED = auto()


class WorkerHandoffEffect(Enum):
    REQUEST_WATCHER = auto()
    BIND = auto()
    FAIL_DISPATCH = auto()


@dataclass(frozen=True)
class ReconcileWorkerBinding:
    worker: Worker


def step_worker_handoff(state, event):
    match state, event:
        case WorkerHandoffPhase.DISPATCHING, Worker() as worker:
            return RequestingWatcher(worker), WorkerHandoffEffect.REQUEST_WATCHER
        case RequestingWatcher(worker), WorkerHandoffEvent.WATCHER_ACCEPTED:
            return BindingWorker(worker), WorkerHandoffEffect.BIND
        case BindingWorker(worker), WorkerHandoffEvent.BINDING_WRITTEN:
            return WorkerBound(worker), None
        case BindingWorker(worker), WorkerHandoffEvent.FAILED:
            return WorkerHandoffPhase.FAILED, ReconcileWorkerBinding(worker)
        case (WorkerHandoffPhase.DISPATCHING | RequestingWatcher()), WorkerHandoffEvent.FAILED:
            return WorkerHandoffPhase.FAILED, WorkerHandoffEffect.FAIL_DISPATCH
    raise AssertionError("Invalid worker handoff transition.")


def launch(dispatch):
    gate = dispatch.gate
    require_review_claim(dispatch)
    if not publish_status(dispatch, "pending", "Waiting for the selected PR builds"):
        print("A newer or terminal status already owns this build.")
        return
    nonce = secrets.token_hex(16)
    tag = f"{dispatch.tag_prefix}{nonce}"
    ref = f"refs/tags/{tag}"
    state = WorkerHandoffPhase.DISPATCHING
    try:
        cancel_superseded(dispatch)
        gate.require_fresh_checkout()
        gate.require_exact_base()
        gate.require_latest_success()
        created = json.loads(gh("--method", "POST", f"repos/{gate.repo}/git/refs", "--input", "-",
                                payload={"ref": ref, "sha": gate.base}))
        if created["ref"] != ref or created["object"]["type"] != "commit" or created["object"]["sha"] != gate.base:
            raise Blocked("GitHub did not create an isolated tag at the trusted main revision.")
        response = json.loads(gh("--method", "POST", f"repos/{gate.repo}/actions/workflows/{BUILD_WORKFLOW}/dispatches",
                                 "-H", "X-GitHub-Api-Version: 2026-03-10", "--input", "-",
                                 payload={"ref": tag,
                                          "inputs": {"pr-number": str(gate.number), "review-run": str(gate.run_id),
                                                     "review-attempt": str(gate.attempt),
                                                     "review-record": f"{gate.head} {gate.run_number} {gate.epoch}"}}))
        run_id = response.get("workflow_run_id") if isinstance(response, dict) else None
        if type(run_id) is not int or run_id <= 0:
            raise Blocked("GitHub did not return a valid dispatched worker run ID.")
        state, effect = step_worker_handoff(state, Worker(dispatch, run_id, nonce))
        while effect is not None:
            if effect is WorkerHandoffEffect.REQUEST_WATCHER:
                require_pending_status(dispatch)
                # Token-dispatched workers can finish without a workflow_run trigger.
                gh("--method", "POST", f"repos/{gate.repo}/actions/workflows/{RESULT_WORKFLOW}/dispatches",
                   "--input", "-", payload={"ref": "main", "inputs": {"worker-run": str(state.worker.run_id)}})
                event = WorkerHandoffEvent.WATCHER_ACCEPTED
            else:
                write_status(gate, "pending", "Waiting for the selected PR builds", state.worker.target)
                event = WorkerHandoffEvent.BINDING_WRITTEN
            state, effect = step_worker_handoff(state, event)
    except (ApiUnavailable, Blocked, ValueError, KeyError, subprocess.CalledProcessError):
        reason = "PR build dispatch or worker binding failed or was superseded"
        _, recovery = step_worker_handoff(state, WorkerHandoffEvent.FAILED)
        if isinstance(recovery, ReconcileWorkerBinding):
            # GitHub may have accepted the binding before the request failed.
            # Compare both exact targets against one read under the status lock.
            previous = previous_status(gate)
            for target in (recovery.worker.target, dispatch.target):
                if owns_pending_status(previous, target):
                    write_status(gate, "failure", reason, target)
                    break
        else:
            publish_status(dispatch, "failure", reason)
        raise
    print(f"Dispatched read-only PR candidate jobs on {ref} in run {state.worker.run_id}.")


def verify_build_completion(repository, run, reporting):
    worker = isinstance(reporting, (Worker, WorkerWithoutDispatcher))
    ref = reporting.ref if worker else "refs/heads/main"
    try:
        stored = api(f"repos/{repository}/actions/runs/{int(run['id'])}/attempts/{int(run['run_attempt'])}")
    except ApiNotFound:
        if not worker or run["run_attempt"] != 1:
            raise
        tag = worker_tag(repository, run)
        if (tag is None or tag.string != ref or run["id"] != reporting.run_id
                or run["head_sha"] != reporting.gate.base or run["status"] != "completed"
                or run["conclusion"] not in JOB_CONCLUSIONS):
            raise Blocked("The deleted worker's event does not match the recorded completion.")
        require_canonical_runs(repository, BUILD_WORKFLOW, ref, run)
        # Only failure publication and cleanup may use the event and pending
        # binding without a stored run. They check that binding separately.
        return CompletionEvidence.DELETED_WORKER
    require_canonical_runs(repository, BUILD_WORKFLOW, ref, run, stored)
    require_completed_source(run, stored)
    return CompletionEvidence.STORED_RUN


def terminal_aggregate(jobs, worker):
    if any(not isinstance(job, dict) or not isinstance(job.get("name"), str) for job in jobs):
        raise Blocked("GitHub returned malformed PR build jobs.")
    matches = [job for job in jobs if job["name"] == AGGREGATE_JOB]
    if not matches:
        return None
    if len(matches) != 1:
        raise Blocked("GitHub returned duplicate PR build aggregate jobs.")
    job = matches[0]
    if (type(job.get("run_id")) is not int or job["run_id"] != worker.run_id
            or type(job.get("run_attempt")) is not int or job["run_attempt"] != 1
            or job.get("head_sha") != worker.gate.base):
        raise Blocked("The PR build aggregate job does not match the authorized worker attempt.")
    status, conclusion = job.get("status"), job.get("conclusion")
    if status in ACTIVE or (status == "completed" and conclusion is None):
        return None
    if status != "completed" or conclusion not in JOB_CONCLUSIONS:
        raise Blocked("The PR build aggregate job has an invalid status or conclusion.")
    return job


def await_worker_aggregate(repository, worker):
    resource = f"repos/{repository}/actions/runs/{worker.run_id}/attempts/1/jobs"
    deadline = time.monotonic() + AGGREGATE_LOOKUP_TIMEOUT
    while (remaining := deadline - time.monotonic()) > 0:
        try:
            response = api(resource, timeout=min(GITHUB_API_TIMEOUT, remaining))
        except (ApiUnavailable, json.JSONDecodeError):
            response = None
        jobs = response.get("jobs") if isinstance(response, dict) else None
        aggregate = terminal_aggregate(jobs, worker) if isinstance(jobs, list) else None
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        if aggregate is not None:
            return aggregate
        time.sleep(min(2, remaining))
    raise ApiUnavailable("The worker aggregate result is not yet available. Retry the result job.")


def completed_build(repository, run, reporting):
    evidence = verify_build_completion(repository, run, reporting)
    gate = reporting.gate
    if isinstance(reporting, WorkerWithoutDispatcher):
        previous = previous_status(gate)
        if reporting.owns_pending(previous):
            reason = ("The completed worker run was deleted" if evidence is CompletionEvidence.DELETED_WORKER
                      else "The dispatcher for this completed worker is no longer available")
            write_status(gate, "failure", reason, previous["target_url"])
        return
    if not isinstance(reporting, Worker):
        # Success means the dispatcher handed off; only the worker can finish that status.
        if run["conclusion"] != "success":
            worker = bound_worker(reporting, previous_status(gate))
            if not publish_status(worker or reporting, "failure", "PR build dispatcher failed or was cancelled"):
                # The dispatcher can reject an obsolete base before it
                # takes over the review's pending status. An exact lease
                # is sufficient for failure, not for granting build permission.
                publish_status(Review(gate), "failure", "Review passed, but the build dispatcher failed or did not start")
        return
    if run["run_attempt"] != 1:
        return
    if evidence is CompletionEvidence.DELETED_WORKER:
        publish_status(reporting, "failure", "The completed worker run was deleted")
        return
    if isinstance(gate, MissingReview):
        publish_status(reporting, "failure", "The review for this completed worker is no longer available")
        return
    try:
        require_pending_status(reporting)
    except Blocked as error:
        print(f"Ignoring unassigned or superseded worker completion: {error}")
        return
    if run["conclusion"] != "success":
        publish_status(reporting, "failure", "Selected PR builds failed, were skipped, or were cancelled")
        return
    try:
        aggregate = await_worker_aggregate(repository, reporting)
    except Blocked as error:
        print(error)
        publish_status(reporting, "failure", "Could not verify selected PR build results")
        return
    if aggregate["conclusion"] != "success":
        publish_status(reporting, "failure", "PR builds did not report all selected results")
        return
    try:
        await_successful_dispatch(reporting.dispatch)
    except Blocked as error:
        print(error)
        publish_status(reporting, "failure", "PR build dispatcher did not verifiably succeed")
        return
    for attempt in range(3):
        try:
            gate.require_success()
            break
        except Blocked:
            publish_status(reporting, "failure", "PR build was superseded or its review is no longer verifiable")
            return
        except ApiUnavailable:
            if attempt == 2:
                # Leave the status pending: retrying this result job can
                # verify the original worker without running its builds again.
                raise
            time.sleep(2 ** attempt)
    steps = aggregate.get("steps")
    no_builds = isinstance(steps, list) and any(
        isinstance(step, dict) and step.get("name") == "No build paths matched" and step.get("conclusion") == "success"
        for step in steps
    )
    publish_status(reporting, "success", "No build paths matched" if no_builds else "All selected PR builds passed")


def cleanup_build(repository, run, reporting):
    verify_build_completion(repository, run, reporting)
    if isinstance(reporting, WorkerWithoutDispatcher):
        if any(reporting.owns_pending(row) for row in status_history(reporting.gate)):
            remove_tag(repository, reporting.ref, commit=run["head_sha"])
        return
    if isinstance(reporting, Worker):
        if run["run_attempt"] != 1:
            return
        for retry in range(3):
            history = list(status_history(reporting.gate))
            if any(owns_pending_status(row, reporting.target) for row in history):
                remove_tag(repository, reporting.ref, commit=run["head_sha"])
                return
            if history and not owns_pending_status(history[0], reporting.dispatch.target):
                return
            if retry < 2:
                time.sleep(2)
        return
    # A failed dispatcher can clean up tags it never bound to a worker. Bound
    # tags are the responsibility of that exact worker's completion, even if
    # another PR attempt already replaced its pending status.
    bound_refs = {worker.ref for row in status_history(reporting.gate) if (worker := bound_worker(reporting, row))}
    for row in matching_refs(repository, reporting.tag_prefix):
        if row["ref"] not in bound_refs:
            remove_tag(repository, row["ref"], commit=reporting.gate.base)


def recheck_worker(repository, candidate, target):
    # The required plan checked the completed review's deployment and the
    # dispatcher before producing this exact worker status URL. Only mutable
    # eligibility, review order and status ownership need rechecking per job.
    pr, review, attempt = read_worker_event()
    tag = TAG.fullmatch(os.environ["GITHUB_REF"])
    run_id = int(os.environ["GITHUB_RUN_ID"])
    gate = BuildGate(repository, review, attempt)
    if pr != gate.number or candidate != gate.head or os.environ["GITHUB_SHA"] != gate.base:
        raise Blocked("The build job does not match the reviewed PR revision.")
    dispatch, owner, binding = status_identity(gate, target)
    if (binding != (run_id, tag.string.rsplit("-", 1)[-1]) or dispatch != int(tag["dispatch"])
            or owner.dispatch_attempt != int(tag["dispatch_attempt"]) or owner.dispatch <= 0
            or (owner.epoch, owner.review, owner.review_attempt) != (gate.epoch, gate.run_number, gate.attempt)):
        raise Blocked("The trusted build plan does not bind this worker and review attempt.")
    live = gate.require_exact_base()
    gate.require_latest_success(live=live)
    if not owns_pending_status(previous_status(gate), target):
        raise Blocked("This worker no longer owns the pending PR build status.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("invalidate-older-success", "start-review", "require-review-start", "prepare", "dispatch",
                                         "authorize-worker", "recheck-worker", "inspect", "complete", "cleanup"))
    mode = parser.parse_args().mode
    repository = os.environ["GITHUB_REPOSITORY"]
    if mode == "invalidate-older-success":
        invalidate_older_success(trusted_pr_event(repository, LIFECYCLE_WORKFLOW))
        return
    if mode == "start-review":
        start_review(current_review(repository))
        return
    if mode == "require-review-start":
        review = current_review(repository)
        if not review.gate.started_in_review_environment():
            raise Blocked("Could not verify the status job's setup in this review attempt. Rerun all review jobs.")
        review.gate.require_latest(live=review.gate.require_current_pr())
        require_pending_status(review)
        return
    if mode == "authorize-worker":
        run_id = int(os.environ["GITHUB_RUN_ID"])
        run = api(f"repos/{repository}/actions/runs/{run_id}")
        tag = worker_tag(repository, run)
        if (run["id"] != run_id or tag is None or tag.string != os.environ["GITHUB_REF"] or run["run_attempt"] != 1):
            raise Blocked("This is not the first attempt at an isolated PR worker.")
        worker = worker_metadata(repository, run, tag)
        require_canonical_runs(repository, BUILD_WORKFLOW, worker.ref, run)
        await_successful_dispatch(worker.dispatch)
        require_pending_status(worker)
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            print(f"worker-target={worker.target}", file=output)
        return
    if mode == "recheck-worker":
        for retry in range(3):
            try:
                recheck_worker(repository, os.environ["BUILD_REF"], os.environ["WORKER_TARGET"])
                break
            except ApiUnavailable:
                if retry == 2:
                    raise
                time.sleep(3)
        return
    explicit_result = (mode in ("inspect", "complete", "cleanup")
                       and os.environ["GITHUB_EVENT_NAME"] == "workflow_dispatch")
    if explicit_result:
        worker_id = result_worker_id(repository)
        if mode == "inspect":
            inspected = inspect_worker(repository, worker_id)
            if inspected is WorkerInspectionEnd.RESUME:
                with open(os.environ["GITHUB_OUTPUT"], "a") as output:
                    print(f"waiting-worker-run={worker_id}", file=output)
                return
            if inspected is WorkerInspectionEnd.UNVERIFIED:
                raise ApiUnavailable("Cannot verify the requested worker. Retry result inspection.")
        else:
            source = json.loads(os.environ["WORKER_RESULT"])
            inspected = worker_observation(repository, worker_id, source)
        if not isinstance(inspected, FinishedWorker):
            raise Blocked("The inspected record is not a terminal result for this worker.")
        source = inspected.run
    else:
        source = event_source()
    if mode in ("inspect", "complete") and source["event"] == "pull_request_target":
        review = failed_review(repository, source)
        if review is None:
            return
        if mode == "complete":
            complete_review(review)
            return
        gate = review.gate
    elif mode in ("prepare", "dispatch"):
        dispatch = current_dispatch(repository, source)
        gate = dispatch.gate
        if mode == "dispatch":
            launch(dispatch)
            return
    else:
        tag = worker_tag(repository, source)
        if tag is None and not build_run(repository, source, "workflow_run"):
            return
        if tag is not None:
            reporting = worker_metadata(repository, source, tag, completion=True)
        else:
            if source["conclusion"] == "success" or not DISPATCH_TITLE.fullmatch(source["display_title"]):
                return
            reporting = dispatch_metadata(repository, source, completion=True)
        gate = reporting.gate
        if mode == "complete":
            completed_build(repository, source, reporting)
            return
        if mode == "cleanup":
            cleanup_build(repository, source, reporting)
            return
        if isinstance(reporting, WorkerWithoutDispatcher):
            verify_build_completion(repository, source, reporting)
        elif explicit_result:
            require_canonical_runs(repository, BUILD_WORKFLOW, reporting.ref, source)
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"pr-number={gate.number}", file=output)
        print(f"head-sha={gate.head}", file=output)
        if explicit_result:
            print(f"worker-result={json.dumps(worker_result_record(source), separators=(',', ':'))}", file=output)


if __name__ == "__main__":
    try:
        main()
    except (Blocked, ApiUnavailable) as error:
        raise SystemExit(str(error)) from error
