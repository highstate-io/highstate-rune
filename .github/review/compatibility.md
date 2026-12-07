Review the compatibility of this Rune import with Highstate. The question is
whether the fork can take this revision and preserve its own behaviour, even if
Git merged everything cleanly. Rune is trusted: do not audit or repair Rune.

1. Read the old and new SHA in `context/previous-rune-revision` and
   `context/rune-revision`. Inventory the change from old to new in
   `context/rune.diff`. Use `context/highstate.diff` (old Rune to pre-import
   Highstate) to identify existing downstream integrations, including renamed
   files. Read large diffs in sections. Do not rely on intersecting filenames.
2. Trace changed or removed interfaces, registrations, lifecycle, persistence,
   dependency and build contracts to their consumers in the final tree.
   Follow indirect consumers such as plugin IDs. For an upstream security fix,
   check whether a Highstate override still takes the old path or a conflict
   resolution discarded the fix. For unaffected areas, explain why. Do not
   treat a clean merge, a version bump or a proposed build as proof.
3. Check every resolution and adaptation in `context/pr.diff` against the
   canonical change that required it. Request changes for unrelated edits,
   omitted upstream changes, a missing migration, or a broken Highstate
   caller, even if that caller is unchanged in the PR. Cite the upstream
   transition, the Highstate path/symbol and scenario, and the smallest
   necessary adaptation, including in inherited files. If a bug in Rune itself
   prevents integration, block on an upstream fix and import the fixed revision.
4. In the report, explain the impact on Highstate, the adaptations checked
   (or why none are needed), and how to verify the affected workflow. Distinguish
   source evidence from checks actually run. Return INCONCLUSIVE if you cannot
   establish compatibility, including when a large import exceeds your review
   budget. The author can split the import at an earlier canonical revision.

For this pass only, add a fifth JSON key, `checks`: up to 100 representative
contract checks. Each has `rune_path` (original path changed by this import),
`highstate_path` (consumer path in the pre-import or final Highstate tree, or
null if there is no consumer), and `assessment` (one line, up to 1000 bytes,
explaining the change, impact or reason it does not apply). A PASS for a
nonempty upstream delta requires concrete checks. For blockers you may cite a
file in the pre-existing downstream patch or the pin for an import-wide
blocker. To cite an unchanged inherited caller as a blocker, include that
same path as `highstate_path` in a check that names its changed Rune contract.
Ownership violations still require an actual downstream edit.
