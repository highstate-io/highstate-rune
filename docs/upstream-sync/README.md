# Upstream audit data

`ledger.json` records the pre-fork comparison of OpenCode and OpenCode Rune. It is input to [upstream-sync-check.ts](../../scripts/upstream-sync-check.ts), not a Highstate backlog or compatibility checklist. For Highstate development, compare the Rune fork with the upstream change under consideration and evaluate its relevance to Designer.

Paths in the ledger’s evidence refer to the repositories and revisions under review. The [archived Rune reports](https://github.com/anomalyco/opencode-rune/tree/f9f9b93ac9d2f3d7fb8ff90cbac1558bb08c64c7/docs/upstream-sync) include the browser, keyboard and port-verification notes cited there.

## Rune imports and PR review

The [upstream ownership rule](../../AGENTS.md#upstream-behaviour) applies
inside this checkout as well as on GitHub. Sync imports the upstream team's
work as provided. Resolve integration differences on the Highstate side; if a
resolution requires changing Rune-owned behaviour, surface it as a dependency.
The diff identifies candidate changes, not ownership of a whole file or module.

`rune.rev` pins the exact imported commit from `anomalyco/opencode-rune:dev`
(initially the fork point). Merge the upstream revision preserving its ancestry,
update the pin in the same PR, and keep downstream adaptations separate where
possible. Do not squash/rebase an import when landing it: the shared commit is
the provenance. A cherry-pick without upstream ancestry is reviewed as a local
patch. CI verifies the pin against the common history; missing, ambiguous or
inconsistent provenance fails preparation rather than silently skipping review.

For ordinary PRs both reviewers inspect the three-dot PR diff. For an import
CI reconstructs Git's merge of the PR merge base and pinned upstream revision;
only the difference from that expected tree is reviewed. Conflict resolutions
are ours. An exact import plus its verified pin needs no model calls and receives
an explicit verified-import verdict for PR builds. Each model pass gets inert,
read-only snapshots of the PR head and
the exact verified imported Rune commit, never a checkout of candidate code.
The architecture criteria are maintained in
[the project reviewer](../../.opencode/agents/architecture-reviewer.md).

**Request changes for even one unrelated improvement, refactor or fix to
Rune-owned behaviour, including within a valid Highstate PR.** Follow renames
to the implementation in the pinned Rune commit. The finding must identify the
changed path and hunk, cite its upstream provenance, explain why the edit has no
specific Highstate necessity, and tell the author exactly what to withdraw.
Context lines, renames and adjacent local changes do not transfer ownership.

Both passes return a bounded verdict with separate evidence for Rune ownership
violations and blocking Highstate correctness or architecture findings. A
Highstate blocker must cite a scoped changed path and location, describe the
concrete failure scenario or violated rule and its impact, and give a specific
fix. Only defects or rule violations that must be resolved before merge belong
in that list. Advisory notes do not block.

A valid result from either pass with an evidenced violation or blocker triggers
a commit-bound GitHub **Request changes** review and fails the trusted CI job,
even if the other pass could not complete. Missing, inconclusive or malformed
output prevents a pass. Two valid passes with neither kind of blocker publish a
commit-bound advisory review. Full findings and reports are attached as a
workflow artifact when the GitHub review body is shortened. A verified empty
downstream diff passes without model output. Repository merge protection is
configured separately.

Before publishing or dismissing requests, CI checks that the PR remains eligible
and its head is unchanged. When `main` advances, CI fails the stale review if the
PR diff changed or if the reviewed and current base tips differ in `AGENTS.md`, `ARCHITECTURE.md`, the
architecture reviewer, the review workflow (which supplies the shared prompt
and pins the correctness template version), or any helper in `.github/review/`.
Unrelated base advances do not prevent posting when the PR diff is unchanged.
A retry reuses an identical review when available. A current replacement verdict,
including a verified empty diff, dismisses superseded requests created by this
workflow. It leaves human reviews and other workflows' reviews alone. If GitHub
rejects a required publication or dismissal, the job fails.

### PR build prerequisite

The existing desktop and WebGPU path filters decide which PR workflows run.
Compiling guardrails and macOS, Windows, Linux and WebGPU PR builds depend on a
read-only gate. It matches the trusted `pull_request_target` review run to the
same PR event and head/base SHAs. The latest run and its latest attempt must
complete successfully and record either two independent passing reviews or a
verified pure import. Requests for changes and skipped, cancelled, failed,
inconclusive, missing or stale reviews grant no build permission. GitHub reviews
and comments do not authorize builds.

Opening, synchronizing, reopening, marking ready, or retargeting to `main`
requests a fresh review for an eligible same-repository PR. The gate checks live
PR eligibility and lifecycle events, and build jobs recheck before checking out
or compiling PR code, including on partial reruns. This also prevents use of
an earlier successful attempt while a newer review is running or has failed.
The build check requires the event's base SHA to still be current; unlike comment
publication, it cannot reuse a review across a base advance. Update the PR
branch after a base advance to trigger a fresh review and build.

The lightweight gate waits up to 35 minutes for the review. For a failed or
cancelled review, rerun the review first; once it passes, rerun the PR build
workflow. Review is evaluated in the trusted context; automated PR builds run
candidate code in `pull_request` jobs with read-only tokens, no release environment,
and the PR merge-ref cache scope. PR builds do not write `main` caches. Manual
builds and WebGPU pushes to `main` remain independent of PR review. The gate
requires the updated review workflow and helper on `main`; runs from before
that workflow was deployed cannot authorize builds.
