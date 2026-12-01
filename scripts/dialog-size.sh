#!/usr/bin/env bash
# Checks that dialogs take one of the shared size presets (`highstate_ui::dialog::DialogSize`,
# re-exported as `session_view::dialog::DialogSize`: Normal, Tall, Large, XLarge)
# instead of sizing themselves. A line that really needs a literal ends in `// dialog-size: ok`.
# Usage: scripts/dialog-size.sh
set -euo pipefail
ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"
exec bash "$ROOT/scripts/guardrails/run-js.sh" "$ROOT/scripts/guardrails/dialog-size.mjs" "$@"
