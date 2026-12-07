#!/usr/bin/env bash
# Run from the trusted base checkout. Arguments are immutable commit IDs.
set -euo pipefail
base=$1 head=$2 upstream=$3 output=$4
helpers=$(dirname "$0")
if ! merge_base=$(git merge-base --all "$base" "$head") || [[ ! "$merge_base" =~ ^[0-9a-f]{40}$ ]]; then
  echo 'Cannot determine a unique PR merge base. Rebase the PR onto current main, then rerun review.' >&2
  exit 1
fi

python3 "$helpers/scope-diff.py" "$base" "$merge_base" "$head" "$upstream" "$output"
printf '%s\n' "$merge_base" > "$output/merge-base"
