#!/usr/bin/env bash
# scripts/land.sh — the sanctioned manual path to land a task branch onto main.
#
# This is the blessed alternative to routing a merge through the orchestrator's
# merge queue (/merge-queue) when the orchestrator is congested or down. It
# replaces the dangerous ad-hoc fallbacks (`git merge --no-verify`,
# `git update-ref`, manual `commit-tree` + `update-ref`) and closes the two traps
# that made them necessary/dangerous:
#
#   1. It REFUSES a dirty working tree. The pre-merge-commit gate verifies the
#      WHOLE working tree (a merge cannot trust `git diff --cached`), so unrelated
#      dirt produced false negatives — which is exactly why the old fallback
#      reached for --no-verify. Refusing dirt removes that pressure at the source.
#   2. It runs a REAL `git merge --no-ff` (NOT --no-verify), so the
#      hooks/pre-merge-commit gate runs the full `--scope all --profile both`
#      verification. No bypass.
#
# Before the merge it also arms the main-gate hooks for this checkout and REFUSES
# when they cannot be armed (`scripts/hooks-armed-guard.sh arm` exits non-zero),
# so the tripwire is live when refs/heads/main moves. The guard's header owns
# what "armed" means.
#
# It neither marks nor removes the main-gate sentinel. hooks/pre-merge-commit
# marks it after the gate passes, immediately before the merge commit moves
# refs/heads/main, and a token another marker (dark-factory's advance_main) mints
# during the gate must survive a failed land. Token rules: hooks/main-gate-lib.sh
# and PRD D9.
#
# Usage: scripts/land.sh <task-branch>

set -uo pipefail

usage() {
    echo "usage: scripts/land.sh <task-branch>" >&2
    echo "  Lands <task-branch> onto main via a verified --no-ff merge." >&2
    echo "  Requires: current branch = main, clean working tree, existing branch," >&2
    echo "  main-gate hooks armable (scripts/hooks-armed-guard.sh arm exits 0)." >&2
}

_SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(git rev-parse --show-toplevel 2>/dev/null || true)"
if [ -z "$ROOT" ]; then
    echo "land.sh: ERROR — not inside a git repository." >&2
    exit 1
fi
cd "$ROOT"

BRANCH="${1:-}"
if [ -z "$BRANCH" ]; then
    echo "land.sh: ERROR — no task branch given." >&2
    usage
    exit 64
fi

# Refuse off-main (the gate, and the sentinel handshake, are main-only).
current="$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo '?')"
if [ "$current" != "main" ]; then
    echo "land.sh: ERROR — current branch is '$current', not 'main'. Check out main first." >&2
    exit 1
fi

# Refuse merging main into itself.
if [ "$BRANCH" = "main" ]; then
    echo "land.sh: ERROR — refusing to merge 'main' into itself." >&2
    exit 1
fi

# Refuse a branch that does not resolve to a commit.
if ! git rev-parse --verify --quiet "${BRANCH}^{commit}" >/dev/null 2>&1; then
    echo "land.sh: ERROR — branch '$BRANCH' does not exist (no such commit-ish)." >&2
    exit 1
fi

# Refuse a dirty working tree — see header trap (1).
if [ -n "$(git status --porcelain)" ]; then
    echo "land.sh: ERROR — working tree is dirty. The merge gate verifies the WHOLE" >&2
    echo "  working tree, so unrelated changes would cause false failures. Commit or" >&2
    echo "  clean them first, then re-run." >&2
    exit 1
fi

# hooks/reference-transaction must be live at the refs/heads/main move below.
# The guard owns the pin, its preconditions and the liveness probe; its contract
# is the scripts/hooks-armed-guard.sh header.
arm_rc=0
"$_SCRIPT_DIR/hooks-armed-guard.sh" arm "$ROOT" >&2 || arm_rc=$?
case "$arm_rc" in
    0) ;;
    2) echo "land.sh: ERROR — hooks-armed-guard.sh arm: the pin cannot make the main-gate hooks live (exit 2); restore hooks/reference-transaction. Aborting before the main move." >&2; exit 1 ;;
    *) echo "land.sh: ERROR — hooks-armed-guard.sh arm failed (exit $arm_rc); aborting before the main move to avoid landing with a dark gate." >&2; exit 1 ;;
esac

# Run the merge gate as role=merge so the held test-run slot and PSI gate exempt
# the manual-land path — without this a manual land queues behind a task slot
# (merge-starvation / livelock; PRD §5 D5). Exporting propagates the role to the
# pre-merge-commit child spawned by git merge.
#
# That same child inherits REIFY_GATE_EXCLUDE_HEAVY. The env var decides nothing by
# itself: verify scopes its effect by role (the `heavy` field of ROLE_TABLE,
# scripts/reify_verify/policy.py). This path runs as DF_VERIFY_ROLE=merge, a role on
# which it takes effect, so the PAIR of exports below keeps the heavy-filter members
# (scripts/heavy-test-filter-lib.sh) out of this local gate. Effect on every role:
# `REIFY_GATE_EXCLUDE_HEAVY=1 scripts/verify.sh --print-role-policy` (each role's
# `resolved.heavy_partition`); why the per-test ceiling is safe where heavy members
# do and do not run: docs/prds/offline-deep-test-lane.md DA6.
#
# Defaulting it to 1 is the ruling recorded in DA5 (esc-6485-3 option B, Leo
# 2026-08-31), with why the hook is left alone and the accepted residual. Changing
# the default re-opens DA5 with its owner; its original diagnosability ground no
# longer holds (DA5's PREMISE CHANGED note, §10 open question). Propagation into the
# gate child is pinned behaviourally, not by grep, in tests/infra/test_land_script.sh.
#
# `:-` rather than a bare 1, deliberately: DA5 settles the DEFAULT, not whether an
# operator may override it. `REIFY_GATE_EXCLUDE_HEAVY=0 scripts/land.sh <branch>`
# still buys full local heavy coverage — the behaviour every local land had before
# task 6485.
export DF_VERIFY_ROLE=merge
export REIFY_GATE_EXCLUDE_HEAVY="${REIFY_GATE_EXCLUDE_HEAVY:-1}"
echo "land.sh: merging '$BRANCH' into main (--no-ff; pre-merge-commit runs the full gate)..." >&2
rc=0
git merge --no-ff "$BRANCH" || rc=$?
if [ "$rc" -eq 0 ]; then
    landed="$(git rev-parse HEAD)"
    echo "land.sh: landed '$BRANCH' on main as $landed" >&2
    echo "$landed"
    exit 0
fi

echo "land.sh: ERROR — merge failed (exit $rc). Aborting; main is left unchanged." >&2
git merge --abort 2>/dev/null || true
exit "$rc"
