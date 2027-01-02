#!/usr/bin/env bash
# The single definition of how the reify-gui vitest suites are invoked, shared
# by the merge gate (GUI_VITEST_RUN in scripts/reify_verify/build.py) and the
# frontend checkpoint runner (scripts/gui-test.sh). Both call this; neither
# calls `npm test` directly, so the command shape cannot drift between them.
#
# Usage:
#   scripts/gui-vitest-run.sh                 # full suite
#   scripts/gui-vitest-run.sh <vitest args>   # forwarded verbatim to `npm test --`

set -euo pipefail

# Resolve the repo root from this script's path so it works from ANY cwd,
# including a warm-lane worktree (same idiom as scripts/gui-test.sh).
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
GUI_DIR="$REPO_ROOT/gui"

[ -d "$GUI_DIR" ] || { echo "gui-vitest-run.sh: no gui/ directory at $GUI_DIR" >&2; exit 1; }
cd "$GUI_DIR"

if [ "$#" -gt 0 ]; then
    npm test -- "$@"
else
    npm test
fi
