#!/usr/bin/env bash
# Run from the trusted base checkout. Arguments are immutable commit IDs.
set -euo pipefail
base=$1 head=$2 upstream=$3 output=$4
helpers=$(dirname "$0")
if ! merge_base=$(git merge-base --all "$base" "$head") || [[ ! "$merge_base" =~ ^[0-9a-f]{40}$ ]]; then
  echo 'Cannot determine a unique PR merge base. Update the PR branch by merging the current base branch, then rerun review.' >&2
  exit 1
fi

previous=$(python3 "$helpers/rune_freshness.py" read-pin "$merge_base")
imported=$(python3 "$helpers/rune_freshness.py" read-pin "$head")
if [[ -z "$previous" ]]; then
  # A still-open PR may predate the introduction of the pin. Recover its
  # baseline from history, not from a guessed hash or the current fork tip.
  previous=$(git merge-base --all "$upstream" "$merge_base")
  imported=${imported:-$previous}
elif [[ -z "$imported" ]]; then
  echo "Expected the PR head $head to retain the Rune pin." >&2
  exit 1
fi
# Require ancestry-preserving imports. Detect a forgotten pin as well as a pin
# that claims an upstream change not actually present in this branch's history.
actual=$(git merge-base --all "$upstream" "$head")
if [[ "$actual" != "$imported" ]] || ! git merge-base --is-ancestor "$previous" "$imported"; then
  echo "Rune import provenance mismatch: pin=$imported, common ancestor(s)=$actual" >&2
  exit 1
fi

python3 "$helpers/scope-diff.py" "$base" "$merge_base" "$head" "$previous" "$imported" "$upstream" "$output"
printf '%s\n' "$merge_base" > "$output/merge-base"
printf '%s\n' "$imported" > "$output/rune-revision"
