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
are ours. An exact import plus its verified pin needs no model calls. PR builds
still apply. Each model pass gets inert, read-only snapshots of the PR head and
the exact verified imported Rune commit, never a checkout of candidate code.
The architecture criteria are maintained in
[the project reviewer](../../.opencode/agents/architecture-reviewer.md).

**Request changes for even one unrelated improvement, refactor or fix to
Rune-owned behaviour, including within a valid Highstate PR.** Follow renames
to the implementation in the pinned Rune commit. The finding must identify the
changed path and hunk, cite its upstream provenance, explain why the edit has no
specific Highstate necessity, and tell the author exactly what to withdraw.
Context lines, renames and adjacent local changes do not transfer ownership.

Both passes return a bounded verdict and cite evidence separately from advisory
findings. One valid ownership violation triggers a GitHub **Request changes**
review bound to the reviewed commit and fails the trusted CI job. Without such
a violation, missing, inconclusive or malformed output fails the job instead
of publishing a pass. Two valid passes without ownership violations publish a
commit-bound advisory review. A verified empty downstream diff passes without
model output. These are review workflow outcomes; repository merge protection
is configured separately.

Before publishing or dismissing requests, CI checks that the PR remains eligible
and its head is unchanged. When `main` advances, CI skips posting if the PR diff
changed or if the reviewed and current base tips differ in `AGENTS.md`, `ARCHITECTURE.md`, the
architecture reviewer, the review workflow (which supplies the shared prompt
and pins the correctness template version), or any helper in `.github/review/`.
Unrelated base advances do not prevent posting when the PR diff is unchanged.
A retry reuses an identical review when available. A current replacement verdict,
including a verified empty diff, dismisses superseded requests created by this
workflow. It leaves human reviews and other workflows' reviews alone. If GitHub
rejects a required publication or dismissal, the job fails.
