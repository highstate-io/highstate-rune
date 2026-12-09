# Upstream audit data

`ledger.json` records the pre-fork comparison of OpenCode and OpenCode Rune. It is input to [upstream-sync-check.ts](../../scripts/upstream-sync-check.ts), not a Highstate backlog or compatibility checklist. For Highstate development, compare the Rune fork with the upstream change under consideration and evaluate its relevance to Designer.

Paths in the ledger’s evidence refer to the repositories and revisions under review. The [archived Rune reports](https://github.com/anomalyco/opencode-rune/tree/f9f9b93ac9d2f3d7fb8ff90cbac1558bb08c64c7/docs/upstream-sync) include the browser, keyboard and port-verification notes cited there.

## Rune imports and PR review

The [upstream ownership rule](../../AGENTS.md#upstream-behaviour) applies
inside this checkout as well as on GitHub. Sync imports the upstream team's
work as provided. Adapt inherited code here when Highstate needs different
behaviour. For a Rune bug, record the upstream evidence; a maintainer decides
whether to open an upstream PR. For a confirmed upstream bug encountered
during review, the Highstate PR report includes an **Upstream follow-up**
note, even on a pass: the symptom, triggering conditions, expected behaviour
and a reference to the relevant lines at the pinned Rune SHA. Import the
revision containing the fix once it lands upstream.
The diff identifies candidate changes, not ownership of a whole file or module.

`rune.rev` pins the exact imported commit from `anomalyco/opencode-rune:dev`.
Import the delta from that pin to a newer canonical revision in a dedicated PR
based on current `main`. Update the pin, resolve conflicts and adapt Highstate
consumers that would break at the new revision in the same PR. Land it with
**Squash and merge**. Unrelated Highstate work belongs in a separate PR.

To prepare the import, start with a clean branch at current `main`. Fetch
canonical `dev` and apply its changes since the pin as one three-way patch:

```sh
git fetch --no-tags https://github.com/anomalyco/opencode-rune.git refs/heads/dev
previous=$(cat docs/upstream-sync/rune.rev)
imported=$(git rev-parse FETCH_HEAD)
delta=$(git commit-tree "${imported}^{tree}" -p "$previous" -m 'Apply the Rune import')
git cherry-pick --no-commit "$delta"
```

Resolve any conflicts and stage the results. Write the new pin with
`printf '%s\n' "$imported" > docs/upstream-sync/rune.rev`, stage it, and commit
with a subject such as `chore(upstream): import OpenCode Rune at <short SHA>`.

After merging the import, record it using the
[Highstate changelog rules](../releasing.md#changelog).

### PR check order

1. **Check Rune freshness.** Compare the Rune commit imported into Highstate
   `main` with the live upstream `dev` branch. Block an ordinary PR if the oldest
   pending upstream first-parent commit has a committer timestamp at least
   14 elapsed days old. Without pending commits there is no freshness failure,
   regardless of the age of the pin. Catch up in a dedicated Rune import PR
   based on current `main` before retrying the feature PR. That import must
   advance the pin and contain only Rune changes and necessary Highstate
   adaptations or conflict resolutions. A large backlog may land in successive
   reviewed imports. Ordinary PRs remain blocked until the remaining work is
   below the 14-day threshold.
2. **Review.** Every import goes to the dedicated
   [compatibility reviewer](../../.github/review/compatibility.md), even with
   no downstream diff. Imports with adaptations or conflicts also get the
   independent correctness and architecture reviews in parallel. Ordinary PRs
   get correctness and architecture reviews. Each pass has a 25-minute
   deadline. If GitHub reports the matching status job as complete before its
   setup step appears, CI waits up to three minutes for that evidence before
   proceeding. CI rechecks live `main` and Rune
   `dev` before publishing a passing verdict.
3. **Build.** Schedule official builds only after the trusted review workflow
   succeeds for the current PR head and base. A failed freshness check stops
   reviews and builds. A blocker or inconclusive result in any required review
   stops builds.

### Review scope and verdicts

Review and build path selection require exactly one best common ancestor of
the PR head and base branch. If Git cannot find a unique merge base, rebase
the PR onto current `main` and rerun review. For ordinary PRs both reviewers
inspect the three-dot PR diff using the Rune pin already on `main`.

For an import, CI checks that the new pin advances within canonical Rune
history, then reconstructs a three-way merge of current `main` and the
new Rune revision using the previous pin as the merge ancestor.
Differences from that tree are downstream edits. Reviewers check every
resolution and adaptation against the Rune change that made it necessary.
The compatibility pass reads the old-to-new Rune diff and the existing Highstate
patch and traces changed contracts to actual consumers. It can block on an
unchanged caller, a lost upstream fix, or an adaptation outside a conflict.
Its report identifies the revision pair, Rune paths, affected Highstate consumers
(or why there are none), and the workflow to verify. The author fixes blockers in
the import PR and requests review of the new head; the reviewer cannot edit code.
Each model pass gets inert, read-only snapshots of the PR head and the pinned
Rune commit, never a checkout of candidate code.
The passes use ExetRouter's Responses WebSocket transport with the configured
model's advertised context limits. Reviewers read scoped evidence in bounded
ranges and keep it in context throughout the pass. A pass that exceeds the
context limit fails closed.
The architecture criteria are maintained in
[the project reviewer](../../.opencode/agents/architecture-reviewer.md).

**Request changes for even one unrelated improvement, refactor or fix to
Rune-owned behaviour, including within a valid Highstate PR.** Follow renames
to the implementation in the pinned Rune commit. The finding must identify the
changed path and hunk, cite its upstream provenance, explain why the edit has no
specific Highstate necessity, and tell the author exactly what to withdraw.
Context lines, renames and adjacent local changes do not transfer ownership.

Each pass returns a bounded verdict with separate evidence for Rune ownership
violations and blocking Highstate correctness or architecture findings. A
Highstate blocker must cite a scoped path and location, describe the
concrete failure scenario or violated rule and its impact, and give a specific
fix. Only defects or rule violations that must be resolved before merge belong
in that list. Advisory notes do not block.

A valid result from any required pass with an evidenced violation or blocker triggers
a commit-bound GitHub **Request changes** review (a **Comment** with the same
blocking findings on the bot's own PR) and fails the trusted CI job,
even if another pass could not complete. Missing, inconclusive or malformed
output prevents a pass. When all required passes succeed, CI publishes a
commit-bound advisory review. If the body is shortened, CI uploads the full findings and
reports first and links that attempt's artifact directly in the review. Repository merge protection is
configured separately.

Before publishing or dismissing requests, CI checks that the PR remains eligible
and its head is unchanged. When `main` advances, CI requires a unique merge
base with the PR head and fails the stale review if the PR diff changed or if
the reviewed and current base tips differ in `AGENTS.md`, `ARCHITECTURE.md`, the
architecture reviewer, the review workflow (which supplies the shared prompt
and pins the correctness template version), any helper in `.github/review/`,
or the Rune pin. Unrelated base advances do not prevent posting for ordinary
PRs when the PR diff is unchanged. Imports must be reviewed against current
`main`.
A retry reuses an identical review when available. A current replacement verdict
dismisses superseded requests created by this
workflow. It leaves human reviews and other workflows' reviews alone. If GitHub
rejects a required publication or dismissal, the job fails.

### PR build prerequisite

Only the orchestration workflow on `main` schedules official PR builds. It
starts on completion of OpenCode Review and checks that the latest review run
and attempt succeeded for the current PR head and base with all required
passes. GitHub must link the exact
successful job check run to a deployment in `opencode-review`, whose only
deployment branch policy must be `main`. The workflow name or a lookalike job
alone confers no permission. No credentials or proof files are uploaded. A PR
review or comment and a missing, skipped, failed or stale review cannot authorize
a build. Official build workflows have no `pull_request` trigger.

Opening, synchronizing, reopening, marking ready, or retargeting to `main`
requests a fresh review for an eligible same-repository PR. The read-only build
plan applies the desktop and WebGPU path filters to the reviewed three-dot diff.
Before dispatch and again before planning, CI evaluates Rune freshness against
a fresh fetch of canonical `dev` from a trusted checkout. An older verdict
without the freshness check cannot authorize a build. Every import also
requires the explicit passing compatibility verdict from that exact attempt.
Compiling guardrails and macOS, Windows, Linux and WebGPU jobs recheck the
current PR lifecycle, review attempt and exact checkout SHA before running PR
code. A commit-bound review can publish after a `main` advance when the PR
diff and trusted review inputs are unchanged. Builds still require the exact
reviewed base. If the dispatcher rejects that base, the pending build status
finishes as a failure even though the review passed. Update the PR branch to
trigger a fresh review and build.

The dispatcher does not check out or execute candidate code. It launches a
separate run at a disposable `highstate-pr-ci-*` tag of the trusted workflow
revision, which must be the current reviewed `main` SHA. The worker plan and
candidate jobs check the same workflow SHA and use the exact reviewed candidate
SHA only as build input. Candidate jobs have read-only tokens, no environment
or secrets, and a per-tag cache scope that cannot write `main` caches. They only
restore caches and produce artifacts. The dispatcher cancels older workers for
the same review when retrying a dispatch. It records GitHub's returned worker
run ID and tag in the pending status. Its Details link opens that worker
attempt. The dispatcher also starts a read-only result watcher on `main`
for that exact worker attempt, because GitHub may omit the completion trigger
for a token-dispatched worker. Waiting never holds the PR status lock. If the
worker is still active when a watcher reaches its time budget, a separate job
resumes inspection of the same attempt. The watcher passes the observed
terminal record to the existing publication and cleanup checks, so those
checks can still settle a bound worker if its run was deleted after
inspection. Either path can run without overwriting a newer status or
deleting another worker's tag.
Keep worker run records until the result and tag cleanup finish. If the run
is deleted before inspection records completion and GitHub emits no
completion event, request a fresh reviewed build. The old binding and tag
must be checked by a maintainer; CI has no terminal record to recover them.

The trusted plan verifies the completed review's protected deployment
and the dispatcher and passes the exact status URL to its candidate jobs.
Before checking out candidate code, each job rechecks the live PR revision,
latest review attempt and pending worker binding. Publication still verifies
the full proof. Only that run can build, finish the status, or clean
up its bound tag. A separate trusted cleanup job uses the recorded binding even
if a newer review owns the current status. The dispatcher and worker titles also identify the reviewed head, run
number and event time. If the historical review returns 404, the result job
can fail the exact pending status and clean any bound worker tag, even if
dispatch stopped before a worker was launched. It cannot grant build
permission or publish success. If the dispatcher itself was removed, the
completed worker can only fail its own pending status and clean its bound
tag, using the bot's recorded binding and the worker's verified run.
If the worker run was deleted, its canonical completion event and recorded
binding can still be used for failure and cleanup. Cleanup uses a Git lease
to remove a tag only while it points at the exact worker workflow commit, or
the reviewed base commit for a failed dispatch's unbound tag. Reserve this
tag prefix for the dispatcher.

The trusted workflows report `Highstate PR Build / PR #<number>` on the
reviewed head. The PR number in the context keeps reviews and builds separate
even when two PRs share the same commit. A trusted lifecycle job returns an
earlier bot-owned green status to pending when GitHub recorded it strictly
before the current PR event, even if the linked build run was deleted.
For a status posted at or after the event, the job only revokes it if it can
verify that the owning review predates the event. Tied or unverifiable review
timestamps leave the status alone. The protected review start claims the
status and cancels older workers for that PR before Rune freshness or either
review pass runs. The dispatcher can take over only for the exact review
attempt that passed. Status ownership orders reviews by PR event time. For
different runs tied on time, both must be visible: the live head and base
take precedence over run number, just as they do when selecting a review.
An unclaimed lifecycle marker carries its event time and identity. A newer
event can replace it before protected review starts, and the latest verified
review failure can settle it even if the newer lifecycle job arrives later.
Writes are serialized by PR number and SHA.

These statuses are informational: a fixed branch-protection context on
`main` cannot require the correct PR-specific status for every PR. `main`
currently has no required status contexts, and these workflows do not change
repository protection settings. Update the PR branch to request a fresh review
and builds after `main` advances.

| Outcome | Status on the reviewed SHA |
| --- | --- |
| A new eligible PR event supersedes an earlier green status or unclaimed lifecycle marker | Pending for the newer event. If its latest review is verified failed or cancelled before claiming the status, the result records failure. An earlier event or unverifiable result cannot close it. |
| A cancelled retry is for the same authenticated review run that produced an earlier green status | Pending until a trusted review starts again; the retry cannot invent a terminal result. |
| A review, dispatcher or worker fails or is cancelled after taking ownership | Failure, only if its exact bot-created status is still pending. A branch, head, or protected-environment change does not prevent this closure. |
| Dispatch fails before taking over a passing review's status | Failure on the exact pending review status. |
| The worker succeeds, including when no build paths match | Success only on its own pending status, after its exact dispatcher attempt completes successfully, with a current review and valid protected-environment proof. A failed dispatcher or invalid review proof closes the status as failure. |
| The status has already finished, belongs to another attempt, was never claimed, or was not written by the bot | The completion leaves it alone. |

Before reporting selected builds as successful, the aggregate job checks GitHub's
artifact inventory for that worker run, including both Windows architectures.
If the aggregate or dispatcher result is not yet visible or GitHub is unavailable during
the final checks, the status stays pending: rerun the result job to verify the
existing builds. A superseded or invalid review still fails immediately.

A failed or cancelled review can be retried by rerunning all its jobs;
successful completion starts dispatch automatically. To retry a build after
tag cleanup, rerun its trusted dispatch job. If the review is no longer current,
trigger a fresh review.
Manual builds and WebGPU pushes to `main` remain independent.
