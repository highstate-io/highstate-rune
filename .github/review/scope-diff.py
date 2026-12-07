"""Scope a PR diff to downstream changes, including every import conflict."""
import json
import os
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

from rune_freshness import FreshnessError, PIN, read_pin, require_ancestor, require_current_pin, trusted_base_pin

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


def main(base, merge_base, head, upstream, output):
    previous = trusted_base_pin(base, upstream)
    if merge_base != base and read_pin(merge_base) != previous:
        raise FreshnessError("The Rune pin changed on main. Rebase onto current main and request a fresh review.")
    imported = read_pin(head)
    is_import = imported != previous
    if is_import:
        if merge_base != base:
            raise FreshnessError("Base the Rune import on current main.")
        require_ancestor(previous, imported, "A Rune import must advance the Rune pin.")
        require_ancestor(imported, upstream, "The new Rune pin is not in canonical Rune dev.")
        if tree_entry(imported, PIN.encode()) is not None:
            raise FreshnessError(f"Rune now uses Highstate's reserved pin path {PIN}.")
    else:
        require_current_pin(previous, upstream)

    baseline = merge_base
    stages, messages = {}, []
    if is_import:
        # A squash import does not add Rune ancestors to main. Use the
        # previous pin as the explicit ancestor of the two input trees.
        merge = subprocess.run(["git", "merge-tree", "--write-tree", "--messages", "-z",
                                f"--merge-base={previous}", base, imported], stdout=subprocess.PIPE)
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
    with (output / "pr.diff").open("wb") as patch:
        if stages or messages:
            conflict_evidence(patch, baseline, head, stages, messages, sorted(conflict_paths))
            changed.update(conflict_paths)
            patch.flush()
        subprocess.run(["git", *DIFF, "--find-renames", *scope], stdout=patch, check=True)
    (output / "pr-paths").write_bytes(b"".join(path + b"\0" for path in sorted(changed)))
    mode = "standard"
    passes = ["correctness", "architecture"]
    if is_import:
        mode = "adapted-import" if changed else "clean-import"
        passes = [*passes, "compatibility"] if changed else ["compatibility"]
        (output / "previous-rune-revision").write_text(previous + "\n")
        # A caller broken by the import may be unchanged in the PR. Supply
        # both the canonical delta and the fork's pre-import patch, not just
        # paths where Git reported conflicts.
        for label, tip in (("rune", imported), ("highstate", base)):
            with (output / f"{label}.diff").open("wb") as patch:
                subprocess.run(["git", *DIFF, "--find-renames", previous, tip, "--"], stdout=patch, check=True)
            (output / f"{label}-paths").write_bytes(git(*DIFF, "--no-renames", "--name-only", "-z", previous, tip, "--"))
    (output / "review-passes").write_text("\n".join(passes) + "\n")
    (output / "freshness-mode").write_text(mode + "\n")
    (output / "rune-revision").write_text(imported + "\n")


if __name__ == "__main__":
    try:
        main(*sys.argv[1:-1], Path(sys.argv[-1]))
    except (FreshnessError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Unable to scope trusted review: {error}") from error
