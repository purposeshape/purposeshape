#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_reify_audit_ptodo_orphan_hardgate.sh
#
# Meta-test for task #4733: PTODO orphan hard-gate must run even when the
# reify-audit binary is present-but-stale + REIFY_AUDIT_NO_COLD_BUILD=1.
#
# Proves that test_reify_audit_ptodo.sh's High-severity hard gate (scenarios
# (c)-(h)) is NOT bypassed by the budget-safe skip path when the binary is
# stale.
#
# Design:
#   - Copies the real target/release/reify-audit to a temp path and touches
#     it to an old mtime (year 2000) → a "present-but-stale" binary.
#   - Runs test_reify_audit_ptodo.sh with REIFY_AUDIT_BIN=<stale copy> and
#     REIFY_AUDIT_NO_COLD_BUILD=1, capturing combined stdout+stderr.
#   - Asserts the hard-gate scenarios executed via stable machine-readable
#     sentinels emitted by test_reify_audit_ptodo.sh only when all scenario
#     asserts pass.
#
# Assertions:
#   (1) One sentinel per hard-gate scenario, (c) through (h): each
#       @@HARDGATE_<X>_PASSED@@ in HARDGATE_SENTINELS was emitted → that
#       scenario ran under the stale binary and every one of its asserts
#       passed.
#   (2) Completeness: every @@HARDGATE_*_PASSED@@ token the run EMITTED is in
#       HARDGATE_SENTINELS.  The rule is derived from the captured output, not
#       from the script's source, so a new scenario that emits a sentinel reds
#       this file until its token is added to the list.
#   (3) test_reify_audit_ptodo.sh exited 0 (defense-in-depth: a gate break
#       that makes the underlying test fail would be caught here independently
#       of the sentinel check).
#
# Sentinel contract (decoupled from prose):
#   - Each sentinel is echoed ONLY when the FAIL counter is unchanged across
#     all of its scenario's asserts → a broken gate suppresses it (RED).
#   - These tokens contain no TODO/FIXME/HACK substring and appear only in
#     echo lines and this list, so they do not trip the repo's own PTODO
#     self-sweep.
#
# Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
PTODO_TEST="$SCRIPT_DIR/test_reify_audit_ptodo.sh"
REAL_BIN="$REPO_ROOT/target/release/reify-audit"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh" >&2
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== PTODO orphan hard-gate meta-test (task #4733) ==="

# Graceful skip when the PTODO test script is absent.
if [ ! -f "$PTODO_TEST" ]; then
    echo "test_reify_audit_ptodo_orphan_hardgate.sh: $PTODO_TEST not found — skipping" >&2
    exit 0
fi

# Graceful skip when the real reify-audit binary is absent.
# (The gate can only be tested with a real binary to copy and make stale.)
if [ ! -x "$REAL_BIN" ]; then
    echo "test_reify_audit_ptodo_orphan_hardgate.sh: $REAL_BIN absent — skipping" >&2
    exit 0
fi

# Graceful skip when required tools are absent.
# Mirror the underlying test_reify_audit_ptodo.sh tool set exactly: if any of
# these is missing that test exits 0 with no sentinels, which would cause
# spurious assertion failures here.  That file has probed only these four
# since #8811 removed its sqlite3 use; probing more would skip this meta-test
# on a host where the gate it pins still runs.
for _tool in git cargo comm sort; do
    if ! command -v "$_tool" >/dev/null 2>&1; then
        echo "test_reify_audit_ptodo_orphan_hardgate.sh: $_tool not on PATH — skipping" >&2
        exit 0
    fi
done

# ---------------------------------------------------------------------------
# Setup: copy the real binary to a temp path and touch it to an old mtime.
# A year-2000 timestamp predates all crates/reify-audit commits, so the
# freshness guard always flags it STALE → returns 75 under NO_COLD_BUILD=1.
# ---------------------------------------------------------------------------
OHGM_TMPDIR=$(mktemp -d /tmp/test-ptodo-orphan-hardgate-XXXXXX)
trap 'rm -rf "$OHGM_TMPDIR"' EXIT

STALE_BIN="$OHGM_TMPDIR/reify-audit"
cp "$REAL_BIN" "$STALE_BIN"
touch -t 200001010000 "$STALE_BIN"

# ---------------------------------------------------------------------------
# Invoke test_reify_audit_ptodo.sh under controlled env:
#   REIFY_AUDIT_BIN=<stale copy>   — present-but-stale binary (exists, old mtime)
#   REIFY_AUDIT_NO_COLD_BUILD=1    — arms the budget-safe skip mode
#
# Capture combined stdout+stderr for PASS-marker assertion.
# Use set +e so we can inspect the exit code independently.
# ---------------------------------------------------------------------------
echo ""
echo "--- Invoking test_reify_audit_ptodo.sh with stale binary + NO_COLD_BUILD=1 ---"

OHGM_OUTPUT_FILE="$OHGM_TMPDIR/ptodo-output"
set +e
REIFY_AUDIT_BIN="$STALE_BIN" \
REIFY_AUDIT_NO_COLD_BUILD=1 \
    bash "$PTODO_TEST" >"$OHGM_OUTPUT_FILE" 2>&1
OHGM_EXIT=$?
set -e

echo "test_reify_audit_ptodo.sh exited: $OHGM_EXIT"
echo "--- Captured output (tail) ---"
tail -20 "$OHGM_OUTPUT_FILE"
echo "--- End captured output ---"

# ---------------------------------------------------------------------------
# Assertions
# ---------------------------------------------------------------------------
echo ""
echo "--- Assertions ---"

# (1) One all-asserts-passed sentinel per hard-gate scenario.  Each token is
#     spelled out in full so a reader (and a grep) finds the exact string the
#     emitter echoes.
HARDGATE_SENTINELS=(
    "@@HARDGATE_C_PASSED@@"
    "@@HARDGATE_D_PASSED@@"
    "@@HARDGATE_E_PASSED@@"
    "@@HARDGATE_F_PASSED@@"
    "@@HARDGATE_G_PASSED@@"
    "@@HARDGATE_H_PASSED@@"
)
for _s in "${HARDGATE_SENTINELS[@]}"; do
    assert "scenario sentinel $_s emitted under the stale binary (its scenario ran and every assert passed)" \
        grep -qF -- "$_s" "$OHGM_OUTPUT_FILE"
done

# (2) Completeness: an emitted sentinel nobody consumes is a scenario whose
#     stale-binary property is unpinned.  Derived from the captured OUTPUT,
#     never from the script source.  The process substitutions keep a
#     no-match grep from tripping set -euo pipefail.
_unconsumed="$(comm -23 \
    <(grep -oE '@@HARDGATE_[A-Z]+_PASSED@@' "$OHGM_OUTPUT_FILE" | sort -u) \
    <(printf '%s\n' "${HARDGATE_SENTINELS[@]}" | sort -u))"
assert "every emitted @@HARDGATE_*_PASSED@@ sentinel is consumed (unconsumed: ${_unconsumed:-none})" \
    test -z "$_unconsumed"

# (3) Defense-in-depth: the underlying test must have exited 0.
#     A gate break that makes test_reify_audit_ptodo.sh exit 1 is caught here
#     independently of the sentinel check (sentinels are suppressed on failure
#     anyway, but this provides a second independent guard).
assert "test_reify_audit_ptodo.sh exited 0 (underlying test did not fail)" \
    bash -c '[ "$1" -eq 0 ]' -- "$OHGM_EXIT"

test_summary
