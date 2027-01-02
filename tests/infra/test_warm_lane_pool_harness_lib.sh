#!/usr/bin/env bash
# run-all-bucket: pool
# pool: no cargo, no mount and no seed runs here; every path is private to the run.
#
# Tests tests/infra/warm_lane_pool_harness_lib.sh, the harness of the
# end-to-end gate test_warm_lane_pool.sh (task 8723): the substrate detectors,
# the skip path, the pinning reader and the pass-set runner. Substrate teardown
# is tested in the sibling test_warm_lane_pool_harness_lib.py, which this file
# runs last.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/warm_lane_pool_harness_lib.sh" ] || {
    echo "ERROR: warm_lane_pool_harness_lib.sh not found at $SCRIPT_DIR/warm_lane_pool_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/warm_lane_pool_harness_lib.sh
source "$SCRIPT_DIR/warm_lane_pool_harness_lib.sh"

[ -f "$SCRIPT_DIR/slot_holder_handshake_lib.sh" ] || {
    echo "ERROR: slot_holder_handshake_lib.sh not found at $SCRIPT_DIR/slot_holder_handshake_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/slot_holder_handshake_lib.sh
source "$SCRIPT_DIR/slot_holder_handshake_lib.sh"

_TMPDIRS=()
cleanup() {
    for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done
}
trap cleanup EXIT

echo "=== warm-lane pool harness (task #8723) ==="

# _CP_STUB_DIR — a `cp` that answers the detectors' one question, whether a
# reflink copy succeeds: yes when REIFY_TEST_REFLINK_OK=1, else no.
_CP_STUB_DIR="$(mktemp -d /tmp/test-warm-pool-cp-stub-XXXXXX)"
_TMPDIRS+=("$_CP_STUB_DIR")
cat > "$_CP_STUB_DIR/cp" << 'CP_STUB_EOF'
#!/usr/bin/env bash
if [ "${REIFY_TEST_REFLINK_OK:-}" = "1" ]; then
    exit 0
fi
echo "cp: failed to clone: Operation not supported" >&2
exit 1
CP_STUB_EOF
chmod +x "$_CP_STUB_DIR/cp"

# ─────────────────────────────────────────────────────────────────────────────
# _PSRC_STUB_DIR — dedicated PATH-stub for run_passset()'s rc-classification
# coverage (Block PS-RC, task #5885). SEPARATE from _CP_STUB_DIR above, which
# Blocks SG and PRIV put on PATH to fake the substrate probe and nothing else.
# Nothing here compiles anything — argv is recorded, output/rc are canned via
# env knobs — so Block PS-RC's arms run in milliseconds with zero cargo
# invocations.
#
# Split into two directories so a caller can independently control whether
# `command -v cargo-nextest` succeeds, which run_passset's branch-selection
# `if` OR-gates against `cargo nextest --version`:
#   $_PSRC_STUB_DIR          — the `cargo` stub only.
#   $_PSRC_STUB_DIR_NEXTEST  — a NESTED dir holding a `cargo-nextest` stub,
#                              kept out of $_PSRC_STUB_DIR itself so a PATH
#                              can include the former without the latter.
#                              Arm C (nextest branch) puts BOTH dirs on PATH;
#                              arm D (cargo-test fallback) puts ONLY
#                              $_PSRC_STUB_DIR on PATH (plus /usr/bin:/bin,
#                              excluding ~/.cargo/bin) so `command -v
#                              cargo-nextest` genuinely fails rather than
#                              finding either our stub or the host's real
#                              plugin — the only way to reach the `cargo
#                              nextest --version` half of the OR-gate that
#                              REIFY_TEST_PASSSET_NEXTEST=0 controls.
# Nested under $_PSRC_STUB_DIR (not a second _TMPDIRS entry): the parent's
# `rm -rf` in cleanup() already reclaims it.
#
# Env knobs read by the `cargo` stub:
#   REIFY_TEST_PASSSET_CALLS    — argv sink (both stubs); default /dev/null.
#   REIFY_TEST_PASSSET_NEXTEST  — `cargo nextest --version` probe result:
#                                 "1" (default) → exit 0 (available);
#                                 anything else → exit 1 (unavailable).
#   REIFY_TEST_PASSSET_OUT      — path to a file whose contents are cat'd to
#                                 stdout for a `nextest run` / `test`
#                                 invocation (the canned fixture).
#   REIFY_TEST_PASSSET_RC       — exit code for a `nextest run` / `test`
#                                 invocation; default 0.
# ─────────────────────────────────────────────────────────────────────────────
_PSRC_STUB_DIR="$(mktemp -d /tmp/test-warm-pool-psrc-stub-XXXXXX)"
_TMPDIRS+=("$_PSRC_STUB_DIR")

_PSRC_STUB_DIR_NEXTEST="$_PSRC_STUB_DIR/nextest-plugin"
mkdir -p "$_PSRC_STUB_DIR_NEXTEST"

_PSRC_CALLS_FILE="$(mktemp /tmp/test-warm-pool-psrc-calls-XXXXXX)"
_TMPDIRS+=("$_PSRC_CALLS_FILE")

_PSRC_ERRF="$(mktemp /tmp/test-warm-pool-psrc-err-XXXXXX)"
_TMPDIRS+=("$_PSRC_ERRF")

# cargo stub: record argv; answer `nextest --version` per
# REIFY_TEST_PASSSET_NEXTEST; for `nextest run …` / `test …`, cat the canned
# fixture named by REIFY_TEST_PASSSET_OUT (if set) to stdout, then exit
# REIFY_TEST_PASSSET_RC (default 0). Any other invocation shape is a loud
# failure rather than a silent pass-through, so a call this stub does not
# recognize cannot masquerade as a canned result.
cat > "$_PSRC_STUB_DIR/cargo" << 'PSRC_CARGO_EOF'
#!/usr/bin/env bash
echo "cargo $*" >> "${REIFY_TEST_PASSSET_CALLS:-/dev/null}"

if [ "${1:-}" = "nextest" ] && [ "${2:-}" = "--version" ]; then
    if [ "${REIFY_TEST_PASSSET_NEXTEST:-1}" = "1" ]; then
        echo "cargo-nextest-stub 0.0.0 (canned)"
        exit 0
    fi
    exit 1
fi

case "${1:-}" in
    nextest|test)
        if [ -n "${REIFY_TEST_PASSSET_OUT:-}" ] && [ -f "${REIFY_TEST_PASSSET_OUT:-}" ]; then
            cat "${REIFY_TEST_PASSSET_OUT}"
        fi
        exit "${REIFY_TEST_PASSSET_RC:-0}"
        ;;
esac

echo "cargo-stub (Block PS-RC, #5885): unhandled invocation: $*" >&2
exit 127
PSRC_CARGO_EOF
chmod +x "$_PSRC_STUB_DIR/cargo"

# cargo-nextest stub: argv-recording only, always exit 0. Lives in the nested
# $_PSRC_STUB_DIR_NEXTEST (see header above) so it can be included/excluded
# from PATH independently of the cargo stub.
cat > "$_PSRC_STUB_DIR_NEXTEST/cargo-nextest" << 'PSRC_NEXTEST_EOF'
#!/usr/bin/env bash
echo "cargo-nextest $*" >> "${REIFY_TEST_PASSSET_CALLS:-/dev/null}"
exit 0
PSRC_NEXTEST_EOF
chmod +x "$_PSRC_STUB_DIR_NEXTEST/cargo-nextest"

# ─────────────────────────────────────────────────────────────────────────────
# Block SG — Substrate detector + skip path (ALWAYS-RUN)
#
# Unit-tests detect_substrate() and _skip(). This block runs first: _skip ends
# in test_summary, so SG3's exit status is 0 only while nothing has failed yet.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block SG: substrate detection + skip path ---"

# ── SG1: detect_substrate returns non-zero when no reflink substrate is available
_SG_DETECT_NO_SUB_RC=0
(
    REIFY_WARM_LANE_MOUNT="" \
    REIFY_RUN_WARM_LANE_GATE="" \
    PATH="$_CP_STUB_DIR:$PATH" \
    REIFY_TEST_REFLINK_OK=0 \
        detect_substrate 2>/dev/null
) || _SG_DETECT_NO_SUB_RC=$?

# ── SG2: detect_substrate returns 0 when a valid mount + probe succeeds
_SG2_FAKE_MOUNT="$(mktemp -d /tmp/test-warm-pool-SG2-XXXXXX)"
_TMPDIRS+=("$_SG2_FAKE_MOUNT")
_SG_DETECT_WITH_SUB_RC=1
(
    REIFY_WARM_LANE_MOUNT="$_SG2_FAKE_MOUNT" \
    PATH="$_CP_STUB_DIR:$PATH" \
    REIFY_TEST_REFLINK_OK=1 \
        detect_substrate 2>/dev/null
) && _SG_DETECT_WITH_SUB_RC=0 || _SG_DETECT_WITH_SUB_RC=$?

# ── SG3: _skip exits 0 and emits SKIP on stderr (invoked in subshell)
_SG_SKIP_RC=0
_SG_SKIP_ERR="$( _skip "unit-test-sentinel" 2>&1 1>/dev/null )" || _SG_SKIP_RC=$?

# ── SG4: command -v cargo returns non-zero when cargo is absent from PATH
_SG_CARGO_MISS_RC=0
( PATH="/nonexistent_path_for_cargo_test_xyz" command -v cargo >/dev/null 2>&1 ) \
    || _SG_CARGO_MISS_RC=$?

assert "SG1: detect_substrate returns non-zero when no substrate available" \
    test "$_SG_DETECT_NO_SUB_RC" -ne 0
assert "SG2: detect_substrate returns 0 when valid mount+reflink provided" \
    test "$_SG_DETECT_WITH_SUB_RC" -eq 0
assert "SG3: _skip exits 0 (graceful skip, not hard abort)" \
    test "$_SG_SKIP_RC" -eq 0
assert "SG3: _skip emits a SKIP line on stderr" \
    bash -c 'printf "%s\n" "$1" | grep -qi "SKIP"' _ "$_SG_SKIP_ERR"
assert "SG4: gate detects absent cargo (command -v cargo in empty PATH)" \
    test "$_SG_CARGO_MISS_RC" -ne 0

# ─────────────────────────────────────────────────────────────────────────────
# Block PRIV — Private-substrate detector for B11's df measurement (ALWAYS-RUN)
#
# Unit-tests detect_private_substrate() (task #4928): the substrate detector of
# test_warm_lane_pool.sh's Block B11, which mirrors detect_substrate()'s rung 1
# (REIFY_WARM_LANE_MOUNT env override) and rung 3 (provision-warm-lane-fs.sh
# self-provisioned loopback), but DELIBERATELY OMITS rung 2 (the shared
# ${TMPDIR:-/tmp} scratch probe). A df --output=avail delta measured on shared
# /tmp is not immune to a concurrent disk-writer (OS, other tasks) diluting the
# free-space reading; only a private, dedicated mount is acceptable for B11's
# df-flatness assertion.
#
# No new numeric bound is introduced here (G6) — these assertions cover
# detector return-code/output behavior and the rung-2 bypass only.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block PRIV: private-substrate detector (B11 df immune to shared /tmp) ---"

# ── PRIV1: rung-1 mount succeeds → returns 0, sets _B11_GATE_DIR
_PRIV1_FAKE_MOUNT="$(mktemp -d /tmp/test-warm-pool-PRIV1-XXXXXX)"
_TMPDIRS+=("$_PRIV1_FAKE_MOUNT")
_PRIV1_DIR="$(
    export REIFY_WARM_LANE_MOUNT="$_PRIV1_FAKE_MOUNT"
    export REIFY_RUN_WARM_LANE_GATE=""
    export REIFY_TEST_REFLINK_OK=1
    export PATH="$_CP_STUB_DIR:$PATH"
    if detect_private_substrate >/dev/null 2>&1; then
        printf '%s' "${_B11_GATE_DIR:-}"
    else
        printf 'FAIL'
    fi
)"

# ── PRIV2a (baseline contrast): unmodified detect_substrate succeeds via
# rung-2 shared ${TMPDIR:-/tmp} scratch probe when no mount/gate is given.
_PRIV2A_RC=1
(
    REIFY_WARM_LANE_MOUNT="" \
    REIFY_RUN_WARM_LANE_GATE="" \
    REIFY_TEST_REFLINK_OK=1 \
    PATH="$_CP_STUB_DIR:$PATH" \
        detect_substrate 2>/dev/null
) && _PRIV2A_RC=0 || _PRIV2A_RC=$?

# ── PRIV2b (rung-2 BYPASS): detect_private_substrate REJECTS the identical
# env — rung 2 is never attempted (only rung 1 / rung 3, both off here).
_PRIV2B_RC=0
(
    REIFY_WARM_LANE_MOUNT="" \
    REIFY_RUN_WARM_LANE_GATE="" \
    REIFY_TEST_REFLINK_OK=1 \
    PATH="$_CP_STUB_DIR:$PATH" \
        detect_private_substrate 2>/dev/null
) || _PRIV2B_RC=$?

assert "PRIV1: detect_private_substrate returns 0 via rung-1 mount and sets _B11_GATE_DIR" \
    test "$_PRIV1_DIR" = "$_PRIV1_FAKE_MOUNT"
assert "PRIV2a: baseline detect_substrate returns 0 via rung-2 shared /tmp scratch" \
    test "$_PRIV2A_RC" -eq 0
assert "PRIV2b: detect_private_substrate returns exactly 1 under the identical env (rung-2 bypassed, not a crash/127)" \
    test "$_PRIV2B_RC" -eq 1

# ─────────────────────────────────────────────────────────────────────────────
# Block BH — pinning-reader hold contract (ALWAYS-RUN)
#
# Unit-tests the _spawn_pinning_reader helper that
# models a consumer holding a shared flock -s across an operation rather
# than releasing it the instant the operation completes — the seam the fixture
# of test_warm_lane_pool.sh's Block B11 was missing (task #5866).
#
# The marker barrier this helper's handshakes rely on is
# holder_wait_for_marker from tests/infra/slot_holder_handshake_lib.sh,
# unit-tested in tests/infra/test_slot_holder_handshake_lib.sh section (b) —
# Block BH deliberately does NOT retest that poll contract here. The
# handshake waits below are plumbing to set up BH1-BH3, guarded so a stuck
# handshake FAILs by name instead of aborting the suite under
# set -euo pipefail.
#
# _spawn_pinning_reader <lock> <ready> <clone-done> <src> <dst> contract
# (task #5866 — the actual regression this block exists to guard):
#   (BH1) the concurrent clone lands and is byte-identical to src.
#   (BH2, REGRESSION ANCHOR) a foreground flock -n -x probe on the lock
#     FAILS even though the clone-done marker is already present — proving
#     the reader still holds flock -s after its copy finished. This is
#     what the pre-#5866 B11 reader (whose subshell ended at the cp) did
#     NOT do, and exactly what refresh-warm-base.sh's Step 6 GC
#     (`_gc_reap_gen`) tests with the identical flock -n -x idiom.
#   (BH3, negative control) after kill+wait teardown, the same probe
#     SUCCEEDS — proving teardown genuinely releases the lock, so a
#     post-drain GC still has a free lock to reap against.
#   (BH4, task #12364) the reader's death releases the lock even while the
#     clone-done marker writer it spawned is still running: once a marker is
#     visible the reader PID must be the only process carrying the lock fd.
#
# Task: #5866
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block BH: pinning-reader hold contract ---"

_BH_PARENT="$(mktemp -d /tmp/test-warm-pool-BH-XXXXXX)"
_TMPDIRS+=("$_BH_PARENT")

# ── Setup: a tiny 3-file source dir + lock/ready/clone-done paths — plain
# flock, no reflink required, so this runs on every host (merge gate incl.).
_BH_SRC="$_BH_PARENT/src"
mkdir -p "$_BH_SRC"
echo "one"   > "$_BH_SRC/a"
echo "two"   > "$_BH_SRC/b"
echo "three" > "$_BH_SRC/c"
_BH_DST="$_BH_PARENT/dst"
_BH_LOCK="$_BH_PARENT/pin.lock"
_BH_READY="$_BH_PARENT/pin-ready"
_BH_CLONE_DONE="$_BH_PARENT/pin-clone-done"

_spawn_pinning_reader "$_BH_LOCK" "$_BH_READY" "$_BH_CLONE_DONE" "$_BH_SRC" "$_BH_DST"
_BH_READER_PID="$_PINNING_READER_PID"

# Guarded handshake waits: capture the rc via `|| var=$?` (the same idiom as
# BH2's probe below) rather than calling holder_wait_for_marker bare — a bare
# non-zero return here would trip set -euo pipefail and abort the whole suite
# mid-block, surfacing as an unattributable abort instead of a named FAIL line
# in run_all.sh's per-test summary.
_BH_HS_READY_RC=0
holder_wait_for_marker "$_BH_READY" 150 || _BH_HS_READY_RC=$?
assert "BH-HANDSHAKE: _spawn_pinning_reader signals ready within deadline" \
    test "$_BH_HS_READY_RC" -eq 0
_BH_HS_CLONE_RC=0
holder_wait_for_marker "$_BH_CLONE_DONE" 150 || _BH_HS_CLONE_RC=$?
assert "BH-HANDSHAKE: _spawn_pinning_reader signals clone-done within deadline" \
    test "$_BH_HS_CLONE_RC" -eq 0

# ── BH1: the concurrent clone actually landed and matches src ──
assert "BH1: _spawn_pinning_reader's clone lands (dst exists)" \
    test -d "$_BH_DST"
assert "BH1: _spawn_pinning_reader's clone is byte-identical to src" \
    diff -r "$_BH_SRC" "$_BH_DST"

# ── BH2 (REGRESSION ANCHOR): reader still holds flock -s AFTER its copy
# completed. Mirrors the GC's own `flock -n -x` probe idiom (see this block's
# header) on the same lock.
_BH2_PROBE_RC=0
flock -n -x "$_BH_LOCK" true 2>/dev/null || _BH2_PROBE_RC=$?
assert "BH2: flock -n -x probe FAILS after clone-done (reader still holds flock -s post-copy)" \
    test "$_BH2_PROBE_RC" -ne 0

# ── BH3 (negative control): kill+wait teardown genuinely releases the lock ──
kill "$_BH_READER_PID" 2>/dev/null || true
wait "$_BH_READER_PID" 2>/dev/null || true
_BH3_PROBE_RC=1
flock -n -x "$_BH_LOCK" true 2>/dev/null && _BH3_PROBE_RC=0 || _BH3_PROBE_RC=$?
assert "BH3: flock -n -x probe SUCCEEDS after kill+wait teardown (lock released)" \
    test "$_BH3_PROBE_RC" -eq 0

# ── BH4 (task #12364): the reader's death must release the lock even while the
# clone-done marker writer it spawned is still running. A marker is visible the
# instant its writer creates it, before that writer exits, so a kill can land
# while the writer is alive; a writer that inherited the lock fd would then keep
# the flock past its parent's death. The writer is a PATH `touch` shim that
# lingers after creating ONE chosen operand (the clone-done marker), which holds
# that window open with no timing assumption. It lingers on a single operand
# because the reader runs two marker writers and must still reach the second.
# The shim writes writer-ran before its operands, so seeing the marker implies it ran.
_BH4_SHIM="$_BH_PARENT/shim"
mkdir -p "$_BH4_SHIM"
cat > "$_BH4_SHIM/touch" << 'BH4_SHIM_TOUCH_EOF'
#!/usr/bin/env bash
shim_dir="${0%/*}"
linger=0
for f in "$@"; do
    if [ "$f" = "${REIFY_TEST_LINGER_TOUCH_TARGET:-}" ]; then
        linger=1
    fi
done
if [ "$linger" -eq 1 ]; then
    : > "$shim_dir/writer-ran"
fi
for f in "$@"; do
    : > "$f"
done
if [ "$linger" -eq 1 ]; then
    ticks=0
    while [ ! -e "$shim_dir/release" ] && [ -d "$shim_dir" ] && [ "$ticks" -lt 6000 ]; do
        sleep 0.05
        ticks=$(( ticks + 1 ))
    done
fi
BH4_SHIM_TOUCH_EOF
chmod +x "$_BH4_SHIM/touch"

_BH4_LOCK="$_BH_PARENT/bh4.lock"
_BH4_READY="$_BH_PARENT/bh4-ready"
_BH4_CLONE_DONE="$_BH_PARENT/bh4-clone-done"
_BH4_DST="$_BH_PARENT/bh4-dst"

REIFY_TEST_LINGER_TOUCH_TARGET="$_BH4_CLONE_DONE" PATH="$_BH4_SHIM:$PATH" \
    _spawn_pinning_reader "$_BH4_LOCK" "$_BH4_READY" "$_BH4_CLONE_DONE" "$_BH_SRC" "$_BH4_DST"
_BH4_READER_PID="$_PINNING_READER_PID"

_BH4_HS_READY_RC=0
holder_wait_for_marker "$_BH4_READY" 150 || _BH4_HS_READY_RC=$?
assert "BH4-setup: _spawn_pinning_reader signals ready within deadline" \
    test "$_BH4_HS_READY_RC" -eq 0
_BH4_HS_CLONE_RC=0
holder_wait_for_marker "$_BH4_CLONE_DONE" 150 || _BH4_HS_CLONE_RC=$?
assert "BH4-setup: _spawn_pinning_reader signals clone-done within deadline" \
    test "$_BH4_HS_CLONE_RC" -eq 0

assert "BH4-setup: the lingering PATH shim wrote the clone-done marker (non-vacuity: the shim ran)" \
    test -e "$_BH4_SHIM/writer-ran"
_BH4_SETUP_PROBE_RC=0
flock -n -x "$_BH4_LOCK" true 2>/dev/null || _BH4_SETUP_PROBE_RC=$?
assert "BH4-setup: flock -n -x probe FAILS while the reader is up (lock held)" \
    test "$_BH4_SETUP_PROBE_RC" -ne 0

kill "$_BH4_READER_PID" 2>/dev/null || true
wait "$_BH4_READER_PID" 2>/dev/null || true
_BH4_PROBE_RC=1
flock -n -x "$_BH4_LOCK" true 2>/dev/null && _BH4_PROBE_RC=0 || _BH4_PROBE_RC=$?
assert "BH4: flock -n -x probe SUCCEEDS after kill+wait even while the reader's clone-done marker writer is still running" \
    test "$_BH4_PROBE_RC" -eq 0

: > "$_BH4_SHIM/release"

# ─────────────────────────────────────────────────────────────────────────────
# Block PS-NORM — Pass-set normalizer volatile-column regression (ALWAYS-RUN)
#
# Exercises run_passset()'s nextest-branch normalization WITHOUT invoking cargo.
# Covers BOTH volatile columns real nextest output carries per result line:
# the bracketed per-test duration (`[   0.0NNs]`) and the `(N/M)` progress
# counter.
#
# Arm 1 (timing): feeds two canned `cargo nextest run` outputs that are
# byte-identical EXCEPT for the duration column through
# _passset_normalize_nextest and asserts:
#   (a) the two normalized outputs are BYTE-IDENTICAL;
#   (b) their derived PASS/FAIL counts match.
# Premise (exactness): the inputs differ ONLY inside the bracketed `[...]`
# token; the normalizer strips every `[...]` token so post-normalization byte
# streams are identical by construction.
#
# Arm 2 (progress counter, #5878): feeds two canned outputs shaped like REAL
# nextest 0.9.136 output — every line carries BOTH the `[...]` duration AND
# the `(N/M)` counter, the counter positioned after the bracket, matching a
# probe of actual nextest output — that differ in the counter-TO-TEST
# binding (i.e. which test won the completion race), mirroring the genuine
# nondeterminism of nextest's parallel test execution, and asserts the same
# (a)/(b) pair.
# Premise (exactness): the inputs differ ONLY inside the `[...]` and `(N/M)`
# tokens, both of which the normalizer strips; post-normalization byte
# streams contain the same token multiset and `sort` is a total order on
# test identifiers, so byte-identity is a theorem, not a tolerance.
#
# Arm 1 without timing-column stripping: the `[   0.0NNs]` column survives →
# strings differ → assertion (a) fails → RED.
#
# Arm 2 without progress-counter stripping: the `(N/M)` counter survives, its
# binding to a test varies by completion order, and the trailing `sort` keys
# off it → strings differ → assertion (a) fails → RED (#5878).
#
# Also asserts cargo-test fallback lines (already timing-free) are sort-stable
# across different emission orderings (regression guard).
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block PS-NORM: pass-set normalizer volatile-column regression ---"

# ── Canned nextest outputs — differ ONLY in the [   0.0NNs] timing column ─────
_PSNORM_COLD_INPUT="$(cat << 'PSNORM_EOF'
  PASS [   0.012s] warm_dep tests::dep_smoke
  PASS [   0.008s] warm_leaf tests::leaf_smoke
PSNORM_EOF
)"
_PSNORM_WARM_INPUT="$(cat << 'PSNORM_EOF'
  PASS [   0.034s] warm_dep tests::dep_smoke
  PASS [   0.019s] warm_leaf tests::leaf_smoke
PSNORM_EOF
)"

# Normalize through the timing-strip helper.
_PSNORM_COLD_NORM="$(printf '%s\n' "$_PSNORM_COLD_INPUT" | _passset_normalize_nextest)"
_PSNORM_WARM_NORM="$(printf '%s\n' "$_PSNORM_WARM_INPUT" | _passset_normalize_nextest)"

assert "PS-NORM: nextest normalized output is byte-identical across timing differences" \
    test "$_PSNORM_COLD_NORM" = "$_PSNORM_WARM_NORM"

# ── Derived PASS counts must also match ──────────────────────────────────────
_PSNORM_COLD_PASS="$(printf '%s\n' "$_PSNORM_COLD_NORM" | grep -c 'PASS' || echo 0)"
_PSNORM_WARM_PASS="$(printf '%s\n' "$_PSNORM_WARM_NORM" | grep -c 'PASS' || echo 0)"
assert "PS-NORM: derived PASS count matches between cold and warm normalized outputs" \
    test "$_PSNORM_COLD_PASS" -eq "$_PSNORM_WARM_PASS"

# ── Canned nextest outputs (#5878) — nextest right-aligns the `(N/M)` counter's
# numerator to the width of the run total, so the counter has THREE observed
# shapes: unpadded at ≤9 total (`(1/2)`), one-space-padded at 10-99 total
# (`( 1/12)`), and two-space-padded at 100+ total (`(  1/105)`). This arm pins
# the UNPADDED width — every line carries both the `[...]` duration AND the
# unpadded `(N/M)` counter (probed against real nextest 0.9.136). Differ in
# the counter-TO-TEST binding (which test won the completion race), mirroring
# nextest's genuine parallel-run nondeterminism — not just in counter values.
# Arm 3 (below) pins the padded widths.
_PSNORM_CTR_COLD_INPUT="$(cat << 'PSNORM_EOF'
  PASS [   0.017s] (1/2) warm_leaf tests::leaf_smoke
  PASS [   0.024s] (2/2) warm_dep tests::dep_smoke
PSNORM_EOF
)"
_PSNORM_CTR_WARM_INPUT="$(cat << 'PSNORM_EOF'
  PASS [   0.031s] (1/2) warm_dep tests::dep_smoke
  PASS [   0.052s] (2/2) warm_leaf tests::leaf_smoke
PSNORM_EOF
)"

# Normalize through the same helper. Discriminating power: a normalizer
# that leaves the `(N/M)` counter unstripped keeps a token that encodes
# nondeterministic test-completion order, so the trailing `sort` keys off
# it — swapping which test claims which counter slot then yields two
# different byte streams → assertion (a) fails (#5878). The shipped
# normalizer strips the counter → GREEN.
_PSNORM_CTR_COLD_NORM="$(printf '%s\n' "$_PSNORM_CTR_COLD_INPUT" | _passset_normalize_nextest)"
_PSNORM_CTR_WARM_NORM="$(printf '%s\n' "$_PSNORM_CTR_WARM_INPUT" | _passset_normalize_nextest)"

assert "PS-NORM: nextest normalized output is byte-identical across progress-counter assignment (#5878)" \
    test "$_PSNORM_CTR_COLD_NORM" = "$_PSNORM_CTR_WARM_NORM"

# ── Derived PASS count must be exactly 2 (the preceding byte-identity
# assertion already proves cold == warm, so cross-comparing the two counts
# would be tautological; asserting the absolute value instead genuinely
# discriminates a normalizer that drops or duplicates a result line) ──────
_PSNORM_CTR_COLD_PASS="$(printf '%s\n' "$_PSNORM_CTR_COLD_NORM" | grep -c 'PASS' || echo 0)"
_PSNORM_CTR_WARM_PASS="$(printf '%s\n' "$_PSNORM_CTR_WARM_NORM" | grep -c 'PASS' || echo 0)"
assert "PS-NORM: derived PASS count for progress-counter arm (cold) is exactly 2 (#5878)" \
    test "$_PSNORM_CTR_COLD_PASS" -eq 2
assert "PS-NORM: derived PASS count for progress-counter arm (warm) is exactly 2 (#5878)" \
    test "$_PSNORM_CTR_WARM_PASS" -eq 2

# ── Canned nextest outputs (#5878) — PADDED progress-counter shapes. nextest
# right-aligns the `(N/M)` numerator to the width of the run total: a 12-test
# run pads single-digit numerators with ONE leading space (`( 1/12)`) while
# double-digit numerators need no padding (`(12/12)`); a 105-test run pads
# single-digit numerators with TWO leading spaces (`(  1/105)`) while
# triple-digit numerators need no padding (`(105/105)`) — so a single run's
# output MIXES padded and unpadded counters. This arm mixes BOTH the
# one-space (10-99 total) and two-space (100+ total) widths on one fixture
# pair, differing in the counter-TO-TEST binding as arm 2 does — so all
# three documented counter widths (arm 2's unpadded plus this arm's two
# padded widths) are pinned by fixtures.
_PSNORM_PAD_COLD_INPUT="$(cat << 'PSNORM_EOF'
  PASS [   0.009s] ( 1/12) warm_leaf tests::leaf_smoke
  PASS [   0.031s] (12/12) warm_dep tests::dep_smoke
  PASS [   0.011s] (  1/105) nxprobe2 tests::t001
  PASS [   0.044s] (105/105) nxprobe2 tests::t105
PSNORM_EOF
)"
_PSNORM_PAD_WARM_INPUT="$(cat << 'PSNORM_EOF'
  PASS [   0.014s] ( 1/12) warm_dep tests::dep_smoke
  PASS [   0.052s] (12/12) warm_leaf tests::leaf_smoke
  PASS [   0.017s] (  1/105) nxprobe2 tests::t105
  PASS [   0.061s] (105/105) nxprobe2 tests::t001
PSNORM_EOF
)"

# Normalize through the same helper. Discriminating power: a counter regex
# that anchors `(` directly against a digit leaves padded tokens like
# `( 1/12)` and `(  1/105)` intact while stripping unpadded tokens like
# `(12/12)` and `(105/105)` on the SAME fixture, producing a
# partially-normalized, interleaved stream whose sort order flips →
# assertion (a) fails (#5878). The shipped `[[:space:]]*`-tolerant regex
# strips every width uniformly → GREEN.
_PSNORM_PAD_COLD_NORM="$(printf '%s\n' "$_PSNORM_PAD_COLD_INPUT" | _passset_normalize_nextest)"
_PSNORM_PAD_WARM_NORM="$(printf '%s\n' "$_PSNORM_PAD_WARM_INPUT" | _passset_normalize_nextest)"

assert "PS-NORM: nextest normalized output is byte-identical across PADDED progress-counter assignment (#5878)" \
    test "$_PSNORM_PAD_COLD_NORM" = "$_PSNORM_PAD_WARM_NORM"

# ── Derived PASS count must be exactly 4 (the preceding byte-identity
# assertion already proves cold == warm, so cross-comparing the two counts
# would be tautological; asserting the absolute value instead genuinely
# discriminates a normalizer that drops or duplicates a result line) ──────
_PSNORM_PAD_COLD_PASS="$(printf '%s\n' "$_PSNORM_PAD_COLD_NORM" | grep -c 'PASS' || echo 0)"
_PSNORM_PAD_WARM_PASS="$(printf '%s\n' "$_PSNORM_PAD_WARM_NORM" | grep -c 'PASS' || echo 0)"
assert "PS-NORM: derived PASS count for padded progress-counter arm (cold) is exactly 4 (#5878)" \
    test "$_PSNORM_PAD_COLD_PASS" -eq 4
assert "PS-NORM: derived PASS count for padded progress-counter arm (warm) is exactly 4 (#5878)" \
    test "$_PSNORM_PAD_WARM_PASS" -eq 4

# ── Cargo-test fallback regression guard ─────────────────────────────────────
# Cargo-test `... ok/FAILED/ignored` lines carry no timing column; they are
# normalized by the cargo branch (grep + sort only, no sed strip).  Assert that
# two different emission orderings of the same tests sort to byte-identical
# output — regression guard confirming the cargo-test branch is unaffected.
_PSNORM_CT_FWD="$(printf 'test a::smoke ... ok\ntest b::smoke ... ok\n' | \
    _passset_normalize_cargo_test)"
_PSNORM_CT_REV="$(printf 'test b::smoke ... ok\ntest a::smoke ... ok\n' | \
    _passset_normalize_cargo_test)"
assert "PS-NORM: cargo-test lines normalize stably via _passset_normalize_cargo_test" \
    test "$_PSNORM_CT_FWD" = "$_PSNORM_CT_REV"

# ─────────────────────────────────────────────────────────────────────────────
# Block PS-RC — run_passset() rc classification (ALWAYS-RUN, task #5885)
#
# Charter: unit + wiring coverage for the rc-classification layer that keeps
# run_passset() from swallowing cargo's exit status with `|| true`. Nothing
# in this block invokes a real cargo build — arm A is pure-function table
# testing, arm B is a diagnostic-emitter contract test, and arms C/D drive
# run_passset() end-to-end through the _PSRC_STUB_DIR canned cargo (prereq
# above) — so the whole block runs in milliseconds, always, on every host.
#
# Background (#5885): run_passset()'s nextest AND cargo-test branches both
# discard cargo's exit code via `| _passset_normalize_* || true`. One side
# failing to build silently empties that side's pass-set, which the identity
# assert (`_PS_COLD = _PS_WARM`) of test_warm_lane_pool.sh's Block PS misreports
# as "warm-lane test identifiers == cold control" mismatch — sending the reader
# hunting a CoW-divergence bug that does not exist. Worse: if BOTH sides fail to
# build, both emit the identical `passed=0 failed=0` string and the identity
# assert reports a false GREEN on a workspace that never compiled (arm C4
# below reproduces this directly).
#
# _passset_classify_rc(runner, rc, nresults) is the pure classifier this
# block exists to pin. Its rc table is EMPIRICALLY PROBED on this host, not
# guessed:
#   cargo-nextest 0.9.136:
#     rc=0   → all tests ran, none failed                    → ok
#     rc=4   → no tests were run at all                       → no-tests-run
#     rc=100 → an HONEST test failure (PASS/FAIL lines present) → test-failures,
#              UNLESS nresults==0 too — rc=100 with ZERO parsed result lines
#              means the normalizer parsed nothing (output-format drift, the
#              #5878 shape), not an honest failure, so THAT combination is
#              runner-error instead (amendment; arm A pins both rows).
#     rc=101 → a BUILD failure (zero PASS/FAIL/SKIP lines)      → build-failure
#   cargo test (libtest): rc=101 on BOTH a compile failure AND an honest
#     test failure — the exit code ALONE cannot distinguish them, which is
#     why the classifier also takes nresults (the count of parsed
#     `test … ok/FAILED/ignored` lines): zero → build-failure, nonzero →
#     test-failures. Any OTHER nonzero rc (127 command-not-found, a signal
#     death, a bad manifest/argument, …) is runner-error, NOT build-failure —
#     101 is the only code libtest overloads this way, so routing every
#     nonzero rc through the same build-failure label would misdiagnose things
#     that have nothing to do with a compile error (amendment; arm A pins this).
#
# Discriminating power: the nextest 100→test-failures row is what stops this
# guard from firing on an honest test failure (the failure mode the task
# explicitly warns against); the 101→build-failure row is the misdiagnosis
# this task exists to fix; the nresults-gated 100 row and the cargo-test
# non-101→runner-error row (both added in the amendment pass) keep those two
# same guarantees from leaking into their respective ambiguous edges.
#
# Every table-row assertion below captures via `"$(_passset_classify_rc …
# 2>/dev/null || true)"`, so a missing or failing classifier is one clean
# per-row assertion FAIL instead of a set -euo pipefail abort of the whole
# script.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block PS-RC: run_passset() rc classification (#5885) ---"

# ── Arm A: _passset_classify_rc <runner> <rc> <nresults> truth table ────────
# nextest rows
_PSRC_A_NX_OK="$(_passset_classify_rc nextest 0 2 2>/dev/null || true)"
_PSRC_A_NX_NORESULT_RC0="$(_passset_classify_rc nextest 0 0 2>/dev/null || true)"
_PSRC_A_NX_NOTESTS="$(_passset_classify_rc nextest 4 0 2>/dev/null || true)"
_PSRC_A_NX_TESTFAIL="$(_passset_classify_rc nextest 100 2 2>/dev/null || true)"
_PSRC_A_NX_BUILDFAIL="$(_passset_classify_rc nextest 101 0 2>/dev/null || true)"
_PSRC_A_NX_RUNNERERR="$(_passset_classify_rc nextest 137 0 2>/dev/null || true)"
# amendment: rc=100 (nextest's "honest test failure" code) with ZERO parsed
# result lines is the exact false-green shape #5878 already showed us once —
# the normalizer parsed nothing, so this is NOT an honest test failure.
_PSRC_A_NX_TESTFAIL_ZERONRESULTS="$(_passset_classify_rc nextest 100 0 2>/dev/null || true)"

# cargo-test rows
_PSRC_A_CT_OK="$(_passset_classify_rc cargo-test 0 2 2>/dev/null || true)"
_PSRC_A_CT_NORESULT_RC0="$(_passset_classify_rc cargo-test 0 0 2>/dev/null || true)"
_PSRC_A_CT_TESTFAIL="$(_passset_classify_rc cargo-test 101 2 2>/dev/null || true)"
_PSRC_A_CT_BUILDFAIL="$(_passset_classify_rc cargo-test 101 0 2>/dev/null || true)"
# amendment: rc=127 (command-not-found) is NOT the ambiguous libtest
# compile-vs-test code (101) — must not be mislabeled build-failure.
_PSRC_A_CT_RUNNERERR="$(_passset_classify_rc cargo-test 127 0 2>/dev/null || true)"

# unknown-runner row
_PSRC_A_UNKNOWN="$(_passset_classify_rc bogus 0 2 2>/dev/null || true)"

assert "PS-RC A: nextest rc=0 nresults=2 → ok" \
    test "$_PSRC_A_NX_OK" = "ok"
assert "PS-RC A: nextest rc=0 nresults=0 → no-tests-run" \
    test "$_PSRC_A_NX_NORESULT_RC0" = "no-tests-run"
assert "PS-RC A: nextest rc=4 nresults=0 → no-tests-run" \
    test "$_PSRC_A_NX_NOTESTS" = "no-tests-run"
assert "PS-RC A: nextest rc=100 nresults=2 → test-failures (NOT a build failure — must not fire on honest test failures)" \
    test "$_PSRC_A_NX_TESTFAIL" = "test-failures"
assert "PS-RC A: nextest rc=101 nresults=0 → build-failure (the #5885 defect this task fixes)" \
    test "$_PSRC_A_NX_BUILDFAIL" = "build-failure"
assert "PS-RC A: nextest rc=137 nresults=0 → runner-error" \
    test "$_PSRC_A_NX_RUNNERERR" = "runner-error"
assert "PS-RC A: nextest rc=100 nresults=0 → runner-error, NOT test-failures (zero parsed results means the normalizer saw nothing — output-format drift/#5878, not an honest test failure)" \
    test "$_PSRC_A_NX_TESTFAIL_ZERONRESULTS" = "runner-error"

assert "PS-RC A: cargo-test rc=0 nresults=2 → ok" \
    test "$_PSRC_A_CT_OK" = "ok"
assert "PS-RC A: cargo-test rc=0 nresults=0 → no-tests-run" \
    test "$_PSRC_A_CT_NORESULT_RC0" = "no-tests-run"
assert "PS-RC A: cargo-test rc=101 nresults=2 → test-failures (libtest's rc=101 is ambiguous; nresults disambiguates)" \
    test "$_PSRC_A_CT_TESTFAIL" = "test-failures"
assert "PS-RC A: cargo-test rc=101 nresults=0 → build-failure" \
    test "$_PSRC_A_CT_BUILDFAIL" = "build-failure"
assert "PS-RC A: cargo-test rc=127 nresults=0 → runner-error, NOT build-failure (rc≠101 is not the ambiguous libtest code)" \
    test "$_PSRC_A_CT_RUNNERERR" = "runner-error"

assert "PS-RC A: unknown runner → runner-error (a typo can never silently read as ok)" \
    test "$_PSRC_A_UNKNOWN" = "runner-error"

# ── Arm B: _passset_report_failure <class> <manifest> <rc> <runner> diagnostic
# contract. Stderr/stdout captured SEPARATELY via the SG3 idiom:
# `2>&1 1>/dev/null` inside the `$( )` routes stderr into the capture and
# discards stdout; `2>/dev/null` does the inverse. This is the byte-stability
# guard for Block PS — a diagnostic that leaked onto stdout would corrupt the
# captured pass-set string run_passset's caller compares.
_PSRC_B_ERR="$(_passset_report_failure build-failure /nonexistent/Cargo.toml 101 nextest 2>&1 1>/dev/null || true)"
_PSRC_B_OUT="$(_passset_report_failure build-failure /nonexistent/Cargo.toml 101 nextest 2>/dev/null || true)"

assert "PS-RC B: stderr contains the PASSSET-RUN-FAILURE marker" \
    bash -c 'printf "%s\n" "$1" | grep -q "PASSSET-RUN-FAILURE"' _ "$_PSRC_B_ERR"
assert "PS-RC B: stderr names the class (class=build-failure)" \
    bash -c 'printf "%s\n" "$1" | grep -q "class=build-failure"' _ "$_PSRC_B_ERR"
assert "PS-RC B: stderr names the rc (rc=101)" \
    bash -c 'printf "%s\n" "$1" | grep -q "rc=101"' _ "$_PSRC_B_ERR"
assert "PS-RC B: stderr names the runner (runner=nextest)" \
    bash -c 'printf "%s\n" "$1" | grep -q "runner=nextest"' _ "$_PSRC_B_ERR"
assert "PS-RC B: stderr names the manifest path (manifest=/nonexistent/Cargo.toml)" \
    bash -c 'printf "%s\n" "$1" | grep -q "manifest=/nonexistent/Cargo.toml"' _ "$_PSRC_B_ERR"
assert "PS-RC B: stderr states this is a build/runner failure, NOT a warm-lane CoW divergence (anti-misdiagnosis)" \
    bash -c 'printf "%s\n" "$1" | grep -qi "not a warm-lane cow divergence"' _ "$_PSRC_B_ERR"
assert "PS-RC B: stdout is EMPTY (a diagnostic on stdout would corrupt Block PS's pass-set comparison)" \
    test -z "$_PSRC_B_OUT"

# Anti-tautology: a second invocation with DIFFERENT class/rc/runner must
# show those fields tracking the arguments, not a hardcoded string.
_PSRC_B2_ERR="$(_passset_report_failure runner-error /other/Cargo.toml 137 cargo-test 2>&1 1>/dev/null || true)"
assert "PS-RC B: second invocation's stderr tracks its OWN class (class=runner-error, not hardcoded)" \
    bash -c 'printf "%s\n" "$1" | grep -q "class=runner-error"' _ "$_PSRC_B2_ERR"
assert "PS-RC B: second invocation's stderr tracks its OWN rc (rc=137, not hardcoded)" \
    bash -c 'printf "%s\n" "$1" | grep -q "rc=137"' _ "$_PSRC_B2_ERR"

# ── Arm C: end-to-end wiring of run_passset()'s NEXTEST branch, driven by the
# _PSRC_STUB_DIR canned cargo (prereq above) — no real compilation, ms-scale.
# Each sub-case temp-env-prefixes a single `run_passset` call (bash exports
# prefix assignments into the environment for that call AND any subprocess
# it forks — verified: the stub `cargo` sees them), captures stdout via
# `$( )`, rc via `|| _RC=$?`, and stderr via a trailing `2>"$_PSRC_ERRF"` on
# the same call.
#
# C2/C3 are "must NOT fire" controls: honest-test-failure and all-pass are
# not build failures, so run_passset must not report them as one.
#
# C1 and C4 are build-failure scenarios: a run_passset that swallows cargo's
# rc returns 0 and never calls _passset_report_failure, so their rc==3 and
# marker-present assertions FAIL. C4's byte-equality assertion holds even
# then, which is the point: the double-build-failure symmetric case produces
# byte-identical pass-sets, so only the out-of-band rc (also asserted here)
# can see it.
echo ""
echo "--- Block PS-RC arm C: run_passset() nextest-branch wiring ---"

_PSRC_C1_MANIFEST="/nonexistent/psrc-c1/Cargo.toml"
_PSRC_C1_FIXTURE="$(mktemp /tmp/test-warm-pool-psrc-c1-XXXXXX)"
_TMPDIRS+=("$_PSRC_C1_FIXTURE")
cat > "$_PSRC_C1_FIXTURE" << 'PSRC_C1_EOF'
error[E0433]: failed to resolve: use of undeclared crate or module `foo`
 --> src/lib.rs:3:5
  |
3 |     foo::bar();
  |     ^^^ use of undeclared crate or module `foo`

error: could not compile `warm_leaf` (lib) due to 1 previous error
PSRC_C1_EOF

# (C1) canned BUILD FAILURE: zero PASS/FAIL/SKIP lines, rc=101.
_PSRC_C1_RC=0
> "$_PSRC_ERRF"
_PSRC_C1_OUT="$(
    PATH="$_PSRC_STUB_DIR:$_PSRC_STUB_DIR_NEXTEST:$PATH" \
    REIFY_TEST_PASSSET_CALLS="$_PSRC_CALLS_FILE" \
    REIFY_TEST_PASSSET_NEXTEST=1 \
    REIFY_TEST_PASSSET_OUT="$_PSRC_C1_FIXTURE" \
    REIFY_TEST_PASSSET_RC=101 \
        run_passset "$_PSRC_C1_MANIFEST" 2>"$_PSRC_ERRF"
)" || _PSRC_C1_RC=$?
_PSRC_C1_ERR="$(cat "$_PSRC_ERRF")"

assert "PS-RC C1: build failure (nextest, rc=101, zero result lines) → run_passset returns exactly 3" \
    test "$_PSRC_C1_RC" -eq 3
assert "PS-RC C1: stderr carries the PASSSET-RUN-FAILURE marker" \
    bash -c 'printf "%s\n" "$1" | grep -q "PASSSET-RUN-FAILURE"' _ "$_PSRC_C1_ERR"
assert "PS-RC C1: stderr names the manifest path passed in" \
    bash -c 'printf "%s\n" "$1" | grep -qF -- "$2"' _ "$_PSRC_C1_ERR" "$_PSRC_C1_MANIFEST"
assert "PS-RC C1: stdout keeps the unchanged passed=0 failed=0 shape" \
    bash -c 'test "$(printf "%s\n" "$1" | head -1)" = "passed=0 failed=0"' _ "$_PSRC_C1_OUT"

# (C2) canned HONEST TEST FAILURE: real-shaped nextest output, one PASS + one
# FAIL line, rc=100 — the guard must NOT fire on this.
_PSRC_C2_MANIFEST="/nonexistent/psrc-c2/Cargo.toml"
_PSRC_C2_FIXTURE="$(mktemp /tmp/test-warm-pool-psrc-c2-XXXXXX)"
_TMPDIRS+=("$_PSRC_C2_FIXTURE")
cat > "$_PSRC_C2_FIXTURE" << 'PSRC_C2_EOF'
  PASS [   0.012s] warm_dep tests::dep_smoke
  FAIL [   0.008s] warm_leaf tests::leaf_smoke
PSRC_C2_EOF

_PSRC_C2_RC=0
> "$_PSRC_ERRF"
_PSRC_C2_OUT="$(
    PATH="$_PSRC_STUB_DIR:$_PSRC_STUB_DIR_NEXTEST:$PATH" \
    REIFY_TEST_PASSSET_CALLS="$_PSRC_CALLS_FILE" \
    REIFY_TEST_PASSSET_NEXTEST=1 \
    REIFY_TEST_PASSSET_OUT="$_PSRC_C2_FIXTURE" \
    REIFY_TEST_PASSSET_RC=100 \
        run_passset "$_PSRC_C2_MANIFEST" 2>"$_PSRC_ERRF"
)" || _PSRC_C2_RC=$?
_PSRC_C2_ERR="$(cat "$_PSRC_ERRF")"

assert "PS-RC C2: honest test failure (nextest, rc=100) → run_passset returns 0 (guard must NOT fire)" \
    test "$_PSRC_C2_RC" -eq 0
assert "PS-RC C2: stderr carries NO PASSSET-RUN-FAILURE marker" \
    bash -c '! printf "%s\n" "$1" | grep -q "PASSSET-RUN-FAILURE"' _ "$_PSRC_C2_ERR"
assert "PS-RC C2: stdout's first line is exactly passed=1 failed=1" \
    bash -c 'test "$(printf "%s\n" "$1" | head -1)" = "passed=1 failed=1"' _ "$_PSRC_C2_OUT"

# (C3) canned ALL PASS: two PASS lines, rc=0.
_PSRC_C3_MANIFEST="/nonexistent/psrc-c3/Cargo.toml"
_PSRC_C3_FIXTURE="$(mktemp /tmp/test-warm-pool-psrc-c3-XXXXXX)"
_TMPDIRS+=("$_PSRC_C3_FIXTURE")
cat > "$_PSRC_C3_FIXTURE" << 'PSRC_C3_EOF'
  PASS [   0.012s] warm_dep tests::dep_smoke
  PASS [   0.008s] warm_leaf tests::leaf_smoke
PSRC_C3_EOF

_PSRC_C3_RC=0
> "$_PSRC_ERRF"
_PSRC_C3_OUT="$(
    PATH="$_PSRC_STUB_DIR:$_PSRC_STUB_DIR_NEXTEST:$PATH" \
    REIFY_TEST_PASSSET_CALLS="$_PSRC_CALLS_FILE" \
    REIFY_TEST_PASSSET_NEXTEST=1 \
    REIFY_TEST_PASSSET_OUT="$_PSRC_C3_FIXTURE" \
    REIFY_TEST_PASSSET_RC=0 \
        run_passset "$_PSRC_C3_MANIFEST" 2>"$_PSRC_ERRF"
)" || _PSRC_C3_RC=$?
_PSRC_C3_ERR="$(cat "$_PSRC_ERRF")"

# Expected byte-exact output — empirically verified against the REAL
# _passset_normalize_nextest run against this exact fixture (not hand-
# guessed): strips the [ ] timing column, squeezes whitespace, sorts.
# "PASS warm_dep…" sorts before "PASS warm_leaf…" (d < l).
_PSRC_C3_EXPECTED="$(printf 'passed=2 failed=0\nPASS warm_dep tests::dep_smoke\nPASS warm_leaf tests::leaf_smoke')"

assert "PS-RC C3: all pass (nextest, rc=0) → run_passset returns 0" \
    test "$_PSRC_C3_RC" -eq 0
assert "PS-RC C3: stderr carries NO PASSSET-RUN-FAILURE marker" \
    bash -c '! printf "%s\n" "$1" | grep -q "PASSSET-RUN-FAILURE"' _ "$_PSRC_C3_ERR"
assert "PS-RC C3: stdout is byte-equal to the expected passed=2 failed=0 + sorted pass-set" \
    test "$_PSRC_C3_OUT" = "$_PSRC_C3_EXPECTED"

# (C4) SYMMETRIC FALSE-GREEN NEGATIVE CONTROL: the C1 build-failure fixture,
# invoked TWICE under different manifest paths standing in for cold/warm.
_PSRC_C4_COLD_MANIFEST="/nonexistent/psrc-c4-cold/Cargo.toml"
_PSRC_C4_WARM_MANIFEST="/nonexistent/psrc-c4-warm/Cargo.toml"

_PSRC_C4_COLD_RC=0
> "$_PSRC_ERRF"
_PSRC_C4_COLD_OUT="$(
    PATH="$_PSRC_STUB_DIR:$_PSRC_STUB_DIR_NEXTEST:$PATH" \
    REIFY_TEST_PASSSET_NEXTEST=1 \
    REIFY_TEST_PASSSET_OUT="$_PSRC_C1_FIXTURE" \
    REIFY_TEST_PASSSET_RC=101 \
        run_passset "$_PSRC_C4_COLD_MANIFEST" 2>"$_PSRC_ERRF"
)" || _PSRC_C4_COLD_RC=$?

_PSRC_C4_WARM_RC=0
> "$_PSRC_ERRF"
_PSRC_C4_WARM_OUT="$(
    PATH="$_PSRC_STUB_DIR:$_PSRC_STUB_DIR_NEXTEST:$PATH" \
    REIFY_TEST_PASSSET_NEXTEST=1 \
    REIFY_TEST_PASSSET_OUT="$_PSRC_C1_FIXTURE" \
    REIFY_TEST_PASSSET_RC=101 \
        run_passset "$_PSRC_C4_WARM_MANIFEST" 2>"$_PSRC_ERRF"
)" || _PSRC_C4_WARM_RC=$?

assert "PS-RC C4: symmetric false-green — cold/warm build-failure pass-sets are BYTE-EQUAL (Block PS's identity assert alone cannot see this)" \
    test "$_PSRC_C4_COLD_OUT" = "$_PSRC_C4_WARM_OUT"
assert "PS-RC C4: cold-side rc is 3 (the out-of-band signal that IS able to see it)" \
    test "$_PSRC_C4_COLD_RC" -eq 3
assert "PS-RC C4: warm-side rc is 3 (the out-of-band signal that IS able to see it)" \
    test "$_PSRC_C4_WARM_RC" -eq 3

# ── Arm D: end-to-end wiring of run_passset()'s CARGO-TEST FALLBACK branch.
# Forced by PATH="$_PSRC_STUB_DIR:/usr/bin:/bin" — a full REPLACEMENT of
# PATH (not a prepend), so ~/.cargo/bin (and any other real cargo-nextest
# location) is excluded outright, PLUS REIFY_TEST_PASSSET_NEXTEST=0 so the
# stub cargo's `nextest --version` probe also fails. Deliberately NO
# $_PSRC_STUB_DIR_NEXTEST on this PATH (see the prereq header) — that is
# what makes `command -v cargo-nextest` genuinely fail rather than finding
# either stub.
#
# NON-VACUITY GUARD FIRST: without proving the fallback branch actually ran,
# a host that happens to ship cargo-nextest under /usr/bin (this one does
# not — checked) would silently take the NEXTEST branch instead, and every
# assertion below would test nothing.
#
# D1 reds if the cargo-test branch passes the nextest-only
# `-- --test-output immediate-fail` flag. D2's rc/marker checks red if it
# swallows the rc. D3 (an honest test failure) is a "must NOT fire" control:
# the canned stub does not simulate the real libtest flag-rejection, so D3
# guards against over-firing.
echo ""
echo "--- Block PS-RC arm D: run_passset() cargo-test fallback-branch wiring ---"

_PSRC_D2_MANIFEST="/nonexistent/psrc-d2/Cargo.toml"
_PSRC_D2_FIXTURE="$(mktemp /tmp/test-warm-pool-psrc-d2-XXXXXX)"
_TMPDIRS+=("$_PSRC_D2_FIXTURE")
cat > "$_PSRC_D2_FIXTURE" << 'PSRC_D2_EOF'
error[E0433]: failed to resolve: use of undeclared crate or module `bar`
 --> src/lib.rs:5:5
  |
5 |     bar::baz();
  |     ^^^ use of undeclared crate or module `bar`

error: could not compile `warm_dep` (lib) due to 1 previous error
PSRC_D2_EOF

> "$_PSRC_CALLS_FILE"
_PSRC_D2_RC=0
> "$_PSRC_ERRF"
_PSRC_D2_OUT="$(
    PATH="$_PSRC_STUB_DIR:/usr/bin:/bin" \
    REIFY_TEST_PASSSET_CALLS="$_PSRC_CALLS_FILE" \
    REIFY_TEST_PASSSET_NEXTEST=0 \
    REIFY_TEST_PASSSET_OUT="$_PSRC_D2_FIXTURE" \
    REIFY_TEST_PASSSET_RC=101 \
        run_passset "$_PSRC_D2_MANIFEST" 2>"$_PSRC_ERRF"
)" || _PSRC_D2_RC=$?
_PSRC_D2_ERR="$(cat "$_PSRC_ERRF")"
_PSRC_D2_CALLS="$(cat "$_PSRC_CALLS_FILE")"

assert "PS-RC D: non-vacuity — the fallback branch actually ran (stub invoked as \`cargo test …\`)" \
    bash -c 'printf "%s\n" "$1" | grep -q "^cargo test "' _ "$_PSRC_D2_CALLS"
assert "PS-RC D: non-vacuity — the NEXTEST branch did NOT run (no \`cargo nextest run\` recorded)" \
    bash -c '! printf "%s\n" "$1" | grep -q "cargo nextest run"' _ "$_PSRC_D2_CALLS"

# (D1) --test-output is a NEXTEST-only flag; libtest rejects it with
# `error: Unrecognized option: 'test-output'` (verified empirically on this
# host), making the fallback branch emit zero result lines UNCONDITIONALLY.
assert "PS-RC D1: recorded argv carries NO --test-output token (nextest-only flag; libtest rejects it)" \
    bash -c '! printf "%s\n" "$1" | grep -q -- "--test-output"' _ "$_PSRC_D2_CALLS"

# (D2) canned COMPILE FAILURE: zero `test … ok` lines, rc=101.
assert "PS-RC D2: compile failure (cargo-test, rc=101, zero result lines) → run_passset returns exactly 3" \
    test "$_PSRC_D2_RC" -eq 3
assert "PS-RC D2: stderr carries the PASSSET-RUN-FAILURE marker" \
    bash -c 'printf "%s\n" "$1" | grep -q "PASSSET-RUN-FAILURE"' _ "$_PSRC_D2_ERR"
assert "PS-RC D2: stderr names class=build-failure" \
    bash -c 'printf "%s\n" "$1" | grep -q "class=build-failure"' _ "$_PSRC_D2_ERR"
assert "PS-RC D2: stderr names runner=cargo-test" \
    bash -c 'printf "%s\n" "$1" | grep -q "runner=cargo-test"' _ "$_PSRC_D2_ERR"
# amendment: the cargo-test branch's counterpart to C1's stdout-shape check —
# run_passset()'s docblock claims the pass-set is printed to stdout BEFORE
# the fatal return on BOTH branches; only C1 pinned that for nextest. Without
# this, a regression that swapped the printf/return order (or dropped the
# printf) in the cargo-test branch ONLY would go undetected.
assert "PS-RC D2: stdout keeps the unchanged passed=0 failed=0 ignored=0 shape" \
    bash -c 'test "$(printf "%s\n" "$1" | head -1)" = "passed=0 failed=0 ignored=0"' _ "$_PSRC_D2_OUT"

# (D3) canned TEST FAILURE: rc=101 — the SAME rc a compile failure produces
# under libtest — so only the result-line count (not rc alone) can tell
# them apart. The guard must NOT fire on this.
_PSRC_D3_MANIFEST="/nonexistent/psrc-d3/Cargo.toml"
_PSRC_D3_FIXTURE="$(mktemp /tmp/test-warm-pool-psrc-d3-XXXXXX)"
_TMPDIRS+=("$_PSRC_D3_FIXTURE")
cat > "$_PSRC_D3_FIXTURE" << 'PSRC_D3_EOF'
running 2 tests
test a::smoke ... ok
test b::smoke ... FAILED

failures:
    b::smoke

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
PSRC_D3_EOF

_PSRC_D3_RC=0
> "$_PSRC_ERRF"
_PSRC_D3_OUT="$(
    PATH="$_PSRC_STUB_DIR:/usr/bin:/bin" \
    REIFY_TEST_PASSSET_NEXTEST=0 \
    REIFY_TEST_PASSSET_OUT="$_PSRC_D3_FIXTURE" \
    REIFY_TEST_PASSSET_RC=101 \
        run_passset "$_PSRC_D3_MANIFEST" 2>"$_PSRC_ERRF"
)" || _PSRC_D3_RC=$?
_PSRC_D3_ERR="$(cat "$_PSRC_ERRF")"

assert "PS-RC D3: honest test failure (cargo-test, rc=101 — SAME rc as a compile failure) → run_passset returns 0 (guard must NOT fire)" \
    test "$_PSRC_D3_RC" -eq 0
assert "PS-RC D3: stderr carries NO PASSSET-RUN-FAILURE marker" \
    bash -c '! printf "%s\n" "$1" | grep -q "PASSSET-RUN-FAILURE"' _ "$_PSRC_D3_ERR"
assert "PS-RC D3: stdout's first line is exactly passed=1 failed=1 ignored=0" \
    bash -c 'test "$(printf "%s\n" "$1" | head -1)" = "passed=1 failed=1 ignored=0"' _ "$_PSRC_D3_OUT"

# ─────────────────────────────────────────────────────────────────────────────
# Substrate teardown (stdlib unittest)
# ─────────────────────────────────────────────────────────────────────────────
echo ""
assert "python3 is available" command -v python3
assert "tests/infra/test_warm_lane_pool_harness_lib.py exits 0" \
    python3 "$SCRIPT_DIR/test_warm_lane_pool_harness_lib.py"

test_summary
