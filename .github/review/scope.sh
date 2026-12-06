#!/usr/bin/env bash
# Run from the trusted base checkout. Arguments are immutable commit IDs.
set -euo pipefail
base=$1 head=$2 upstream=$3 output=$4
pin=docs/upstream-sync/rune.rev
merge_base=$(git merge-base "$base" "$head")
read_pin() {
  local revision
  if [[ "$(git ls-tree --format='%(objectmode)' "$1" -- "$pin")" != 100644 ]]; then
    echo "Expected a regular, non-executable file at $1:$pin" >&2
    return 1
  fi
  revision=$(git show "$1:$pin")
  [[ "$revision" =~ ^[0-9a-f]{40}$ ]] && git cat-file -e "$revision^{commit}" || {
    echo "Expected a full Rune commit SHA in $pin at $1" >&2; return 1;
  }
  printf '%s\n' "$revision"
}

if git cat-file -e "$merge_base:$pin" 2>/dev/null; then
  previous=$(read_pin "$merge_base")
  imported=$(read_pin "$head")
else
  # A still-open PR may predate the introduction of the pin. Recover its
  # baseline from history, not from a guessed hash or the current fork tip.
  previous=$(git merge-base --all "$upstream" "$merge_base")
  imported=$previous
  if git cat-file -e "$head:$pin" 2>/dev/null; then
    imported=$(read_pin "$head")
  fi
fi
# Require ancestry-preserving imports. Detect a forgotten pin as well as a pin
# that claims an upstream change not actually present in this branch's history.
actual=$(git merge-base --all "$upstream" "$head")
if [[ "$actual" != "$imported" ]] || ! git merge-base --is-ancestor "$previous" "$imported"; then
  echo "Rune import provenance mismatch: pin=$imported, common ancestor(s)=$actual" >&2
  exit 1
fi

baseline=$merge_base
if [[ "$imported" != "$previous" ]]; then
  # Reconstruct the unadapted import. In a conflicted merge Git writes an
  # expected tree with conflict markers; resolutions are downstream decisions.
  merge_status=0
  merge_result=$(git merge-tree --write-tree "$merge_base" "$imported") || merge_status=$?
  (( merge_status <= 1 )) || exit "$merge_status"
  baseline=${merge_result%%$'\n'*}
  git cat-file -e "$baseline^{tree}"
fi
git diff --no-ext-diff --no-textconv --no-color --find-renames "$baseline" "$head" -- . ":(exclude)$pin" > "$output/pr.diff"
git diff --no-ext-diff --no-textconv --no-renames --name-only -z "$baseline" "$head" -- . ":(exclude)$pin" > "$output/pr-paths"
printf '%s\n' "$merge_base" > "$output/merge-base"
printf '%s\n' "$imported" > "$output/rune-revision"
