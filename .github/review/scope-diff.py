"""Scope a PR diff to downstream changes, including every import conflict."""
import json
import os
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

from rune_freshness import FreshnessError, IMPORT_INSTRUCTION, PIN, require_import_only

DIFF = ("diff", "--no-ext-diff", "--no-textconv", "--no-color")
STAGES = ("1 (merge ancestor)", "2 (Highstate)", "3 (imported Rune)")
BLOB_MODES = {b"100644", b"100755", b"120000"}


def git(*args, **kwargs):
    return subprocess.check_output(["git", *args], **kwargs)


def parse_conflicts(fields):
    # merge-tree -z separates the unmerged index entries from the messages
    # with an empty field. Message records are counted path lists, then type
    # and detail; only the type is stable, so never parse the prose for paths.
    if fields[-1:] != [b""]:
        raise ValueError("Unterminated merge-tree conflict output")
    boundary = fields.index(b"")
    stages = defaultdict(dict)
    for field in fields[:boundary]:
        entry, path = field.split(b"\t", 1)
        mode, oid, stage = entry.split()
        stages[path][int(stage)] = (mode, oid)

    messages = []
    cursor = boundary + 1
    while cursor < len(fields) - 1:
        count = int(fields[cursor])
        end = cursor + count + 3
        if count < 0 or end >= len(fields):
            raise ValueError("Invalid merge-tree message path count")
        paths = fields[cursor + 1:end - 2]
        kind, detail = fields[end - 2:end]
        if kind.startswith(b"CONFLICT"):
            messages.append((kind, paths, detail))
        cursor = end
    if not stages and not messages:
        raise ValueError("Conflicted Rune import had no structured conflict evidence")
    return stages, messages


def tree_entry(tree, path):
    entries = git("--literal-pathspecs", "ls-tree", "-z", "--full-tree", tree, "--", path)
    for item in entries.split(b"\0")[:-1]:
        header, name = item.split(b"\t", 1)
        if name == path:
            mode, _, oid = header.split()
            return mode, oid
    return None


def describe(entry):
    return b" ".join(entry).decode("ascii") if entry else "absent"


def conflict_evidence(out, baseline, head, stages, messages, paths):
    def line(text=""):
        out.write((text + "\n").encode("utf-8"))

    line("=== Conflicted Rune import: review the chosen PR-head resolutions ===")
    line("The provisional merge tree is not a verified import, even where PR head matches it.")
    for kind, related, detail in messages:
        line(json.dumps({"conflict": os.fsdecode(kind), "paths": list(map(os.fsdecode, related)),
                         "detail": os.fsdecode(detail)}))

    for path in paths:
        chosen = tree_entry(head, path)
        provisional = tree_entry(baseline, path)
        line()
        line(f"Conflict path: {json.dumps(os.fsdecode(path))}")
        inputs = stages.get(path, {})
        for stage, label in enumerate(STAGES, start=1):
            description = describe(inputs.get(stage)) if inputs else "not recorded for this path"
            line(f"  Stage {label}: {description}")
        line(f"  Provisional merge: {describe(provisional)}")
        line(f"  Chosen PR head: {describe(chosen)}"
             + (" (matches provisional merge)" if chosen == provisional else ""))
        if not chosen or chosen[0] not in BLOB_MODES:
            continue
        # Compare actual stage objects, not commit paths: Git may have moved
        # an input to a different path while resolving a rename or collision.
        compared = {chosen[1]}
        for stage, (mode, oid) in inputs.items():
            if mode in BLOB_MODES and oid not in compared:
                compared.add(oid)
                line(f"  Content difference from stage {STAGES[stage - 1]} to chosen PR head:")
                out.write(git(*DIFF, oid, chosen[1], "--"))

    line()
    line("=== Downstream patch relative to the provisional merge ===")


def main(base, merge_base, head, previous, imported, upstream, output):
    import_only = require_import_only(base, merge_base, imported, upstream)
    baseline = merge_base
    stages, messages = {}, []
    if imported != previous:
        merge = subprocess.run(["git", "merge-tree", "--write-tree", "--messages", "-z", merge_base, imported],
                               stdout=subprocess.PIPE)
        if merge.returncode not in (0, 1):
            merge.check_returncode()
        baseline, *fields = merge.stdout.split(b"\0")
        git("cat-file", "-e", baseline + b"^{tree}")
        if merge.returncode == 1:
            stages, messages = parse_conflicts(fields)

    # Some logical conflicts (e.g. directory renames) have no index stages.
    conflict_paths = stages.keys() | {path for _, related, _ in messages for path in related}
    scope = (baseline, head, "--", ".", f":(exclude){PIN}")
    changed = set(git(*DIFF, "--no-renames", "--name-only", "-z", *scope).split(b"\0")) - {b""}
    if import_only and changed - conflict_paths:
        raise FreshnessError(f"This Rune import also changes paths outside the merge conflicts. {IMPORT_INSTRUCTION}")
    with (output / "pr.diff").open("wb") as patch:
        if stages or messages:
            conflict_evidence(patch, baseline, head, stages, messages, sorted(conflict_paths))
            changed.update(conflict_paths)
            patch.flush()
        subprocess.run(["git", *DIFF, "--find-renames", *scope], stdout=patch, check=True)
    (output / "pr-paths").write_bytes(b"".join(path + b"\0" for path in sorted(changed)))
    mode = ("conflict-import" if stages or messages else "clean-import") if import_only else "standard"
    (output / "freshness-mode").write_text(mode + "\n")


if __name__ == "__main__":
    try:
        main(*sys.argv[1:-1], Path(sys.argv[-1]))
    except (FreshnessError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Unable to scope trusted review: {error}") from error
