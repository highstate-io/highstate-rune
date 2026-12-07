---
description: Plan a Highstate feature, including ownership, replacement and verification
agent: plan
subagent: false
---

Plan this Highstate change with the user, in their language: $ARGUMENTS

1. Establish the Designer scenario and desired observable outcome. Read the
   applicable sections of AGENTS.md and ARCHITECTURE.md, and the owning contract
   or spec where one exists. Separate implemented behaviour from product intent.
2. Before asking questions, trace the normal entry point to its state owner and
   data source. Find callers in both directions, including indirect consumers
   such as Luau IDs, registrations, feature flags, web and persisted data when
   relevant. Cite the paths and symbols you actually inspected. Use the explore
   subagent for independent searches when the change crosses boundaries.
   Apply AGENTS.md's upstream ownership rule to the plan and all delegated
   searches. Identify the Highstate-owned behaviour to change. Check mixed or
   renamed files against the exact imported commit in docs/upstream-sync/rune.rev.
   Exclude all unrelated upstream improvements, refactors and fixes: even one
   requires changes in a mixed PR. If a proposed edit crosses the boundary,
   cite its path, upstream provenance and lack of a specific Highstate need,
   and identify exactly what to withdraw. Plan Highstate-specific adaptations
   here, including in inherited files. For a bug in Rune itself, cite the
   pinned implementation and leave any upstream PR to a maintainer's decision.
3. Ask the user only questions whose answers change behaviour, compatibility,
   placement or acceptance. Explain the decision each answer affects; wait for
   the answer instead of silently choosing a product requirement.
4. Recommend the smallest fitting change. Prefer an existing owner; justify a
   new plugin, feature or shared crate against the three-lane rule. Identify
   dependency direction, state/events/effects and host wiring where relevant.
   For each replaced path, name what disappears, which callers move, and which
   compatibility reader or API must remain, with its consumer and lifetime.
5. For a cross-layer change, migration or replacement with multiple consumers,
   ask the read-only architecture-reviewer to challenge the draft. Give it the
   scenario, proposed ownership, replacement list and relevant paths. Verify
   its findings against the tree and integrate the substantiated ones.
6. Deliver one actionable plan in the conversation: ordered changes with
   concrete locations, decisions on old paths and existing data, the owning
   documents/contracts or generated outputs that actually change, and how to
   verify the result through the real entry point (story/fixture as applicable),
   guardrails and relevant target builds. State unresolved decisions. Do not
   implement the plan or create a plan file unless separately requested.
7. End the finished plan with one copyable `/goal` command in a fenced text
   block, with nothing after it. Write `/goal ` followed by a single line in
   the user's language stating the observable outcome, the constraints that
   matter for this change, and what evidence will demonstrate completion.
   Name the relevant scenario and checks from the plan so the goal makes
   sense on its own. Ask for the evidence to be shown in the conversation
   (for example, fixture results or command output). Keep the objective
   within OpenCode's 4,000-character limit. Print the command; do not run it
   or emit it while still asking clarifying questions.
