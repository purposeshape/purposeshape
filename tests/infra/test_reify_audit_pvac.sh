#!/usr/bin/env bash
# run-all-bucket: intra-run-serial
# test_reify_audit_pvac.sh (task #7102): reify_audit_guard rebuild-budget-safe
# may fork cargo build and mutate the lane-shared CoW target/.
#
# tests/infra/test_reify_audit_pvac.sh
#
# Infra hard gate for PVAC, the INV-PD-2 result-field vacuity detector
# (task #7102; docs/prds/v0_6/result-field-vacuity-closure.md contract C4′).
# This wrapper only provisions: it checks the tools, vouches for the
# reify-audit binary's freshness, exports the fixture-git scrub list, and runs
# tests/infra/test_reify_audit_pvac.py (stdlib unittest), which holds every
# case:
#
#   - hermetic staged fixture repos, one per C4′ failure mode the gate must
#     red (exact exit codes, findings of the expected kind and severity);
#   - the REAL TREE: `reify-audit --pattern PVAC --project-root $REPO_ROOT`
#     with no status file exits exactly 0, its stdout scan line shows a
#     non-vacuous scan, and its Low allowlist and registry lines match the
#     scan line's counts.  No status file is given, so no owner High can
#     fire: the gate is hermetic with respect to task state, and owner
#     liveness is the on-demand `/audit --pattern PVAC` run's job.
#
# PVAC has no baseline file, generator or ledger (PRD D8): the allowlist is
# the declarations' own `allowlisted` sets, which the gate lists on stdout.
#
# Budget-safe partition, test_reify_audit_pdrop.sh's: a present-but-possibly-
# stale binary sets REIFY_PVAC_BIN_MAY_BE_STALE=1, and the .py then skips
# every case, since a pre-PVAC binary does not know the token.  An absent
# binary exits 1.  The RAN floor refuses a green that asserted nothing.
#
# Auto-discovered by tests/infra/run_all.sh; bucketed intra-run-serial by
# its `# run-all-bucket:` line (the freshness guard may fork cargo and mutate
# the lane-shared CoW target/).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh" >&2
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

for _tool in git cargo python3; do
    if ! command -v "$_tool" >/dev/null 2>&1; then
        echo "test_reify_audit_pvac.sh: $_tool not on PATH — skipping" >&2
        exit 0
    fi
done

echo "=== PVAC detector infra gate ==="

# Overridable so meta-tests can exercise the skip paths.
REIFY_AUDIT_BIN="${REIFY_AUDIT_BIN:-$REPO_ROOT/target/release/reify-audit}"

source "$REPO_ROOT/scripts/reify-audit-freshness.sh"

BIN_MAY_BE_STALE=0
RAN=0

set +e
reify_audit_guard "$REIFY_AUDIT_BIN" rebuild-budget-safe "$REPO_ROOT" 2>&1
_guard_rc=$?
set -e

if [ "$_guard_rc" -eq 75 ]; then
    echo "test_reify_audit_pvac.sh: reify-audit binary absent/stale and REIFY_AUDIT_NO_COLD_BUILD=1 — the PVAC cases SKIP (budget-safe)" >&2
    BIN_MAY_BE_STALE=1
elif [ "$_guard_rc" -ne 0 ]; then
    # 125: still judged stale after the rebuild path ran.  Split on USABILITY,
    # as test_reify_audit_pdrop.sh does: an executable binary still runs the
    # .py, which skips what a stale binary cannot know; an absent one cannot
    # run anything.
    if [ -x "$REIFY_AUDIT_BIN" ]; then
        echo "test_reify_audit_pvac.sh: reify-audit freshness guard failed (rc=$_guard_rc) but '$REIFY_AUDIT_BIN' is executable — the PVAC cases SKIP" >&2
        BIN_MAY_BE_STALE=1
    else
        echo "test_reify_audit_pvac.sh: reify-audit freshness guard failed (rc=$_guard_rc) — the detector could not be made usable and no budget-safe skip was requested; refusing to report green" >&2
        exit 1
    fi
fi

if [ -x "$REIFY_AUDIT_BIN" ]; then
    echo ""
    echo "--- PVAC matrix and real tree: tests/infra/test_reify_audit_pvac.py ---"
    RAN=1

    source "$REPO_ROOT/scripts/lib_git_env_scrub.sh"
    export REIFY_AUDIT_BIN
    export REIFY_GIT_ENV_SCRUB_VARS
    export REIFY_PVAC_BIN_MAY_BE_STALE="$BIN_MAY_BE_STALE"

    assert "tests/infra/test_reify_audit_pvac.py exits 0" \
        python3 "$SCRIPT_DIR/test_reify_audit_pvac.py"
else
    echo ""
    echo "test_reify_audit_pvac.sh: reify-audit binary absent at '$REIFY_AUDIT_BIN' — the PVAC cases could not run" >&2
fi

test_summary

if [ "$RAN" -eq 0 ]; then
    echo "test_reify_audit_pvac.sh: NO scenario executed (REIFY_AUDIT_BIN='$REIFY_AUDIT_BIN' not executable; BIN_MAY_BE_STALE=$BIN_MAY_BE_STALE, guard rc=$_guard_rc) — refusing to report green for a hard gate that asserted nothing" >&2
    exit 1
fi
