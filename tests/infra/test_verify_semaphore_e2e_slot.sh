#!/usr/bin/env bash
# run-all-bucket: pool
# pool: it writes nothing in the lane outside its mktemp dirs (a read-only
# preflight-output gate, and apply_hermetic_env's per-run knobs).
# Execute-mode e2e of the composed test-run semaphore through the REAL
# scripts/verify.sh (PRD task ε, task 4505; split out of
# test_verify_semaphore_e2e.sh by task 9114). Every section runs a real
# `verify.sh test --scope all` that holds, contends for or bypasses the
# test-run slot, with only cargo/npm/tree-sitter stubbed
# (verify_semaphore_e2e_lib.sh's make_stub_bin + apply_hermetic_env):
#   A — held-slot serialization (two concurrent task runs hold-serialize at N=1)
#   B — merge exemption (DF_VERIFY_ROLE=merge bypasses the held slot)
#   C — exit-75 propagation (acquisition deadline propagates out of verify.sh)
#   F — clock-stop markers on an unlimited wait (F1) + the print-plan ACQUIRE
#       annotation (F2)
#   H — background non-exemption (DF_VERIFY_ROLE=background acquires the slot;
#       the contrast case to B)
# A, B, C, F1 and H run only when the suite-start readiness gate below read the
# lane's preflight outputs as ready (_LANE_READY=1). The task-5144 failure-mode
# map and the load-acceptance notes for these sections live in
# test_verify_semaphore_e2e.sh's header.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
[ -f "$SCRIPT_DIR/verify_semaphore_e2e_lib.sh" ] || { echo "ERROR: verify_semaphore_e2e_lib.sh not found at $SCRIPT_DIR/verify_semaphore_e2e_lib.sh"; exit 1; }
source "$SCRIPT_DIR/verify_semaphore_e2e_lib.sh"

echo "=== verify.sh semaphore e2e: execute-mode slot sections (task 4505, PRD task ε) ==="

trap cleanup EXIT
# Keepalive fd 3 for the polls' heartbeat (rationale at the lib's open_keepalive_fd).
open_keepalive_fd

# ===========================================================================
# Suite-start lane readiness gate
# ===========================================================================
# Checked ONCE, read-only, before ANY execute-mode section runs a nested
# verify.sh: those runs read the lane's generated tree-sitter-reify/src/ (and
# must hit tree-sitter-generate.sh's up-to-date fast path, which needs no
# CLI) and the GUI sidecar placeholder the gui-feature pass builds against.
# Inside the verify gate both already exist: every verify plan that runs an
# infra member makes them first, in scripts/reify_verify/build.py
# STATIC_GATES. Sections A/B/C/F1/H gate on _LANE_READY; on a lane
# that is not ready each FAILs loudly through its SKIPPED assert instead of
# cascading. Grep this suite's log for "lane-ready" or "SKIPPED: the lane's
# preflight" before suspecting the semaphore mechanism itself.
echo ""
echo "--- Lane preflight outputs (suite start) ---"
_LANE_READY=0
require_lane_preflight_outputs "$REPO_ROOT" || true
if [ "$_LANE_READY" = "1" ]; then
    echo "  [lane-ready] lane preflight outputs ready — execute-mode sections will run" >&2
else
    echo "  [lane-ready] WARNING: lane preflight outputs NOT ready — run scripts/tree-sitter-generate.sh and scripts/ensure-gui-sidecar-placeholder.sh in this lane, then re-run; execute-mode sections (A/B/C/F1/H) will FAIL loudly instead of cascading (not a semaphore regression)" >&2
fi

# ===========================================================================
# Section A: held-slot serialization (execute mode)
# ===========================================================================
# Two concurrent DF_VERIFY_ROLE=task runs must HOLD-serialize at N=1 — the slot
# wraps the entire build+exec block (task 4862 revert: no separate compile pass
# outside the slot). The stub cargo sleeps REIFY_E2E_CARGO_SLEEP=2s inside the
# held slot, so the timing is:
#   serialized  ≈ preamble + 2×2s ≈ 4.2–4.8s  (the second run waits behind the first)
#   non-held    ≈ preamble + 2s   ≈ 2.2–2.8s  (both overlapping)
# The 3000ms lower bound sits clearly in the gap between the two regimes with
# load-tolerant margin.  Serialization is ALSO proven by the causal event-log
# assertions below (R-technique, load-independent).
echo ""
echo "--- Section A: held-slot serialization (execute mode) ---"

RC1=0
RC2=0
MS=0
A_EVENTLOG=""
if [ "$_LANE_READY" = "1" ]; then
    drive_two_concurrent_task_runs
    # Both runs must have exited 0: a run that errors mid-slot-hold could still
    # consume ~2s and satisfy the timing lower bound, producing a false green.
    assert "both concurrent task runs exited 0 (rc1=${RC1}, rc2=${RC2})" \
        test "$RC1" -eq 0 -a "$RC2" -eq 0
    # Mode-4 observability (task 5144): surface each nested run's captured
    # stderr when the exit-code assertion above fails, so a Section A failure
    # has a diagnosable reason instead of just the bare rc.
    if [ "$RC1" -ne 0 ] || [ "$RC2" -ne 0 ]; then
        _dump_captured_stderr "Section A run 1 (rc=${RC1})" "$A_ERR1"
        _dump_captured_stderr "Section A run 2 (rc=${RC2})" "$A_ERR2"
    fi
    assert "two concurrent task verify.sh test runs hold-serialize (elapsed >= 3000ms, got ${MS}ms)" \
        test "$MS" -ge 3000
    # --- Section A causal assertions (R-technique): parse REIFY_SLOT_EVENT_LOG ---
    # Single guarded assertion (task 5144 F2): exactly 2 ACQUIRE + 2 RELEASE
    # events — both runs traversed the gated region; guards against a vacuous
    # empty-log green (e.g. DISABLE=1) — AND max(ACQUIRE_ts) >= min(RELEASE_ts)
    # — the second critical section began only after the first ended; proves
    # true hold-serialization at N=1. _assert_serialized_events guards all
    # four operands as non-empty integers BEFORE any -eq/-ge comparison, so an
    # empty REIFY_SLOT_EVENT_LOG (task 5144 cause 1: both nested verify runs
    # exiting before ever acquiring the slot) FAILs with a clear diagnostic
    # instead of "test: : integer expression expected".
    # RED with CONCURRENCY=2 (both acquire concurrently → max(ACQ) < min(REL)).
    # RED with DISABLE=1 (no slot events → count 0 ≠ 2).
    A_ACQ_COUNT=$(awk '$3 == "ACQUIRE"' "$A_EVENTLOG" | wc -l | tr -d ' ')
    A_REL_COUNT=$(awk '$3 == "RELEASE"' "$A_EVENTLOG" | wc -l | tr -d ' ')
    A_MAX_ACQ=$(awk '$3 == "ACQUIRE" { print $1 }' "$A_EVENTLOG" | sort -n | tail -1)
    A_MIN_REL=$(awk '$3 == "RELEASE" { print $1 }' "$A_EVENTLOG" | sort -n | head -1)
    echo "  [A-causal] acq=${A_ACQ_COUNT} rel=${A_REL_COUNT} max_acq=${A_MAX_ACQ} min_rel=${A_MIN_REL}" >&2
    assert "Section A causal: events serialized (2 ACQUIRE + 2 RELEASE, max(ACQUIRE_ts) >= min(RELEASE_ts); acq=${A_ACQ_COUNT} rel=${A_REL_COUNT} max_acq=${A_MAX_ACQ} min_rel=${A_MIN_REL})" \
        _assert_serialized_events "$A_ACQ_COUNT" "$A_REL_COUNT" "$A_MAX_ACQ" "$A_MIN_REL"
else
    assert "Section A SKIPPED: the lane's preflight outputs are not ready — cannot run execute-mode e2e sections (see the [lane-ready] diagnostic above)" \
        false
fi

# _count_attempt_stamps <root> <want>
# 0 iff exactly <want> files under <root> have a name containing
# `verify-attempt`, and each is non-empty and carries "tree_oid".
_count_attempt_stamps() {
    local _root="$1" _want="$2" _f _n=0
    while IFS= read -r -d '' _f; do
        _n=$((_n + 1))
        if [ ! -s "$_f" ] || ! grep -qF '"tree_oid"' "$_f"; then
            echo "attempt stamp '$_f' is empty or carries no \"tree_oid\"" >&2
            return 1
        fi
    done < <(find "$_root" -type f -name '*verify-attempt*' -print0)
    if [ "$_n" -ne "$_want" ]; then
        echo "expected $_want attempt stamp(s) under '$_root', found $_n" >&2
        return 1
    fi
}

# ===========================================================================
# Section B: merge exemption (execute mode)
# ===========================================================================
# DF_VERIFY_ROLE=merge bypasses test_semaphore_acquire entirely (lib_test_semaphore.sh
# test_semaphore_acquire's role=merge check).
# With a background holder pinning the SINGLE slot and MERGE_WAIT > HOLD_S
# (so a non-exempt task run would block, not exit-75 quickly), the bypass is
# proven by the structural marker in stderr — NOT by wall-clock timing.
echo ""
echo "--- Section B: merge exemption (execute mode) ---"

MERGE_RC=0
MERGE_S=0
MERGE_ERR=""
HOLD_S=6         # fixed: long enough that a non-exempt run would block
MERGE_WAIT=30    # fixed: WAIT > HOLD_S so a blocked run stays blocked, not exit-75
if [ "$_LANE_READY" = "1" ]; then
    run_merge_while_task_slot_held "$HOLD_S" "$MERGE_WAIT"
    assert "merge-role verify.sh test proceeds while task slot is held (exit 0, got ${MERGE_RC})" \
        test "$MERGE_RC" -eq 0
    # Mode-4 observability (task 5144): surface the nested run's captured
    # stderr when the exit-code assertion above fails.
    if [ "$MERGE_RC" -ne 0 ]; then
        _dump_captured_stderr "Section B merge-role run (rc=${MERGE_RC})" "$MERGE_ERR"
    fi
    # --- Section B structural assertion (S-technique): bypass marker in stderr ---
    # Proves the merge-exemption CODE PATH executed specifically (not just exit 0).
    # Fixed-string grep stops before the em-dash (U+2014) in the full message to avoid
    # locale/encoding fragility; the substring is unique to the bypass path.
    # RED when DF_VERIFY_ROLE=task (bypass marker absent → grep fails).
    assert "Section B structural: stderr contains merge-bypass marker (lib_test_semaphore.sh: bypass (role=merge))" \
        grep -qF 'lib_test_semaphore.sh: bypass (role=merge)' "$MERGE_ERR"
    # --- Section B lane isolation: the merge-role attempt stamp stays in the run ---
    # The planner writes the stamp only when the cwd has a target/ directory,
    # so with no lane target/ none may exist at all.
    if [ -d "$REPO_ROOT/target" ]; then
        assert "Section B lane isolation: the merge-role run's attempt stamp landed under its own temp root" \
            _count_attempt_stamps "$B_RUN_ROOT" 1
    else
        assert "Section B lane isolation: no lane target/, so the merge-role run wrote no attempt stamp" \
            _count_attempt_stamps "$B_RUN_ROOT" 0
    fi
else
    assert "Section B SKIPPED: the lane's preflight outputs are not ready — cannot run execute-mode e2e sections (see the [lane-ready] diagnostic above)" \
        false
fi

# ===========================================================================
# Section C: exit-75 propagation (execute mode)
# ===========================================================================
# With the single slot pinned by an external holder and REIFY_TEST_SEMAPHORE_WAIT=1,
# test_semaphore_acquire times out after 1s and returns 75.  verify.sh's executor
# catches this and runs `exit $_rc` — propagating 75 OUT of the verify.sh process.
# Asserting the verify.sh-level stderr message proves the 75 came from verify.sh's
# own acquire branch, not from a stubbed sub-step — the exact contract the
# orchestrator's exit-75→requeue path depends on.
echo ""
echo "--- Section C: exit-75 propagation (execute mode) ---"

C_RC=0
C_S=0
C_ERR=""
if [ "$_LANE_READY" = "1" ]; then
    run_task_with_slot_held
    assert "verify.sh exits 75 (EX_TEMPFAIL) on acquisition deadline (got ${C_RC})" \
        test "$C_RC" -eq 75
    # Mode-4 observability (task 5144): surface the nested run's captured
    # stderr when the exit-code assertion above fails.
    if [ "$C_RC" -ne 75 ]; then
        _dump_captured_stderr "Section C task run with held slot (rc=${C_RC})" "$C_ERR"
    fi
    assert "stderr shows exit-75 propagated THROUGH verify.sh (verify.sh: FAILED (exit 75): ...)" \
        grep -qE 'verify\.sh: FAILED \(exit 75\): test-run semaphore acquire' "$C_ERR"
else
    assert "Section C SKIPPED: the lane's preflight outputs are not ready — cannot run execute-mode e2e sections (see the [lane-ready] diagnostic above)" \
        false
fi

# ===========================================================================
# Section F: clock-stop marker emit + print-plan clock-stop annotation
# ===========================================================================
# F1: With REIFY_TEST_SEMAPHORE_WAIT=unlimited and a hold-until-killed flock
#     holder pinning the single slot, verify.sh test --scope all exits 0
#     (continuous wait, never exit-75), and stderr contains all three
#     @@REIFY_CLOCK_{STOP,HEARTBEAT,START}@@ markers with reason=test_slot_starvation.
#     The holder is killed after STOP+HEARTBEAT are observed (causal R-technique
#     handshake — load-independent proof of a real wait, task 4881).
#     (Proves reify-side emit + block-then-run; DF clock-exclusion is
#      dark_factory:1916's scope, tested separately.)
# F2: verify.sh test --scope all --print-plan: the @@SEMAPHORE_ACQUIRE@@ # comment
#     annotation references the clock-stop region (contains "REIFY_CLOCK",
#     "clock-stop", or "dark_factory:1916"), and the ACQUIRE line is a # comment
#     NOT a bare command.  RED today — annotation does not yet mention clock-stop.
echo ""
echo "--- Section F: clock-stop markers + print-plan clock-stop annotation ---"

run_unlimited_wait_with_slot_held() {
    local _tmpdir _stubdir _lock
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")
    _stubdir="$_tmpdir/stubs"
    _lock="$_tmpdir/sem.lock"
    mkdir -p "$_stubdir"
    make_stub_bin "$_stubdir"

    F_ERR="$_tmpdir/f_err.txt"
    touch "$F_ERR"

    # Hold-until-killed holder: sleeps 300s so it NEVER self-releases before
    # the REIFY_CLOCK_STOP marker is observed.  Explicitly killed after both
    # STOP and HEARTBEAT markers are seen in F_ERR, decoupling correctness from
    # preamble/wall-clock duration (causal R-technique, task 4881; mirrors
    # run_task_with_slot_held's C_HOLD_S=300 pattern from task 4864).
    local _holder_pid _ready
    _ready="$_tmpdir/holder-ready"
    ( flock -x 9; touch "$_ready"; sleep 300 ) 9>>"${_lock}.slot-1" &
    _holder_pid=$!
    _wait_for_holder_ready "$_ready" "$(_load_scaled_deadline 30 180)"  # R-technique: causally guarantees holder holds flock -x

    # Launch verify.sh in the BACKGROUND so we can poll its stderr for clock
    # markers while the holder still holds the slot.  Anti-hang guard: load-scaled
    # (generous; never the discriminator — holder is killed on marker arrival).
    F_RC=0
    local _run_pid
    # set -m enables job control so the subshell below gets its own process group
    # (PGID == _run_pid).  This allows the abort paths to send SIGTERM to the
    # entire group (including timeout + verify.sh + any nextest children) via
    # `kill -- -$_run_pid`, preventing orphaned slot-holders from cascading into
    # later test sections.  set +m restores the default state immediately after.
    set -m
    (
        apply_hermetic_env "$_stubdir" "$_lock" unlimited
        export REIFY_CLOCK_HEARTBEAT_SECS=1
        DF_VERIFY_ROLE=task timeout "$(_load_scaled_deadline 180 900)" bash "$REPO_ROOT/scripts/verify.sh" test --scope all
    ) 2>"$F_ERR" & _run_pid=$!
    set +m  # restore default job control state

    # Causal handshake (R-technique): poll F_ERR for CLOCK_STOP then
    # CLOCK_HEARTBEAT.  CLOCK_STOP is emitted when the acquire first blocks
    # (proves verify.sh entered the contended wait while the holder holds);
    # CLOCK_HEARTBEAT proves >=1 heartbeat interval elapsed inside the wait.
    # Both must appear while the holder still holds the slot.  These marker
    # assertions are the strictly stronger, load-independent proof of a real wait
    # (no wall-clock discriminator needed).
    _wait_for_marker "$F_ERR" '@@REIFY_CLOCK_STOP@@' "$(_load_scaled_deadline 120 600)" \
        || { echo "  [F] ERROR: CLOCK_STOP not observed within the load-scaled marker-wait deadline; aborting" >&2
             kill -- -"$_run_pid" 2>/dev/null || kill "$_run_pid" 2>/dev/null || true
             kill "$_holder_pid" 2>/dev/null || true
             wait "$_run_pid" "$_holder_pid" 2>/dev/null || true
             rm -f "${_lock}.slot-1"; F_RC=99; return 1; }
    _wait_for_marker "$F_ERR" '@@REIFY_CLOCK_HEARTBEAT@@' "$(_load_scaled_deadline 120 600)" \
        || { echo "  [F] ERROR: CLOCK_HEARTBEAT not observed within the load-scaled marker-wait deadline; aborting" >&2
             kill -- -"$_run_pid" 2>/dev/null || kill "$_run_pid" 2>/dev/null || true
             kill "$_holder_pid" 2>/dev/null || true
             wait "$_run_pid" "$_holder_pid" 2>/dev/null || true
             rm -f "${_lock}.slot-1"; F_RC=99; return 1; }

    # Markers observed: kill the holder so the slot frees.  verify.sh will then
    # acquire, run the stub nextest pass, emit CLOCK_START, and exit 0.
    kill "$_holder_pid" 2>/dev/null || true
    wait "$_holder_pid" 2>/dev/null || true

    # Wait for verify.sh to complete and capture its exit code.
    wait "$_run_pid" || F_RC=$?
    echo "  [F] unlimited-wait queued-then-ran: rc=$F_RC (holder killed after STOP+HEARTBEAT observed)" >&2

    rm -f "${_lock}.slot-1"
}

F_RC=0
F_ERR=""
if [ "$_LANE_READY" = "1" ]; then
    run_unlimited_wait_with_slot_held
    assert "F1: unlimited-wait verify.sh exits 0 when slot eventually freed (got ${F_RC})" \
        test "$F_RC" -eq 0
    # Mode-4 observability (task 5144): surface the nested run's captured
    # stderr when the exit-code assertion above fails.
    if [ "$F_RC" -ne 0 ]; then
        _dump_captured_stderr "Section F1 unlimited-wait run (rc=${F_RC})" "$F_ERR"
    fi
    assert_marker "F1: F_ERR captured the CLOCK_STOP marker (reason=test_slot_starvation)" \
        "$F_ERR" '@@REIFY_CLOCK_STOP@@ reason=test_slot_starvation'
    assert_marker "F1: F_ERR captured the CLOCK_HEARTBEAT marker" \
        "$F_ERR" '@@REIFY_CLOCK_HEARTBEAT@@'
    assert_marker "F1: F_ERR captured the CLOCK_START marker (reason=test_slot_starvation)" \
        "$F_ERR" '@@REIFY_CLOCK_START@@ reason=test_slot_starvation'
else
    assert "Section F1 SKIPPED: the lane's preflight outputs are not ready — cannot run execute-mode e2e sections (see the [lane-ready] diagnostic above)" \
        false
fi

# F2: print-plan ACQUIRE annotation must reference the clock-stop region.
# Captures the ACQUIRE # comment line from --print-plan and asserts it contains
# "REIFY_CLOCK", "clock-stop", or "dark_factory:1916".
#
# Mode-4 fix (task 5144, 5111 "silent FAIL"): the original bare
# `F2_PLAN="$(bash ... --print-plan 2>/dev/null)"` assignment had no `|| ...`
# fallback — unlike every other nested-run capture in this file (RC1/RC2,
# MERGE_RC, C_RC, F_RC all use the `|| _rc=$?` idiom). Under concurrent load a
# nested print-plan can transiently return non-zero; with no `||` to
# neutralize it, `set -e` aborted the WHOLE suite right there, and
# `2>/dev/null` erased the reason — a FAIL with no assert line and no
# evidence. _run_capturing (the same helper backing the step-7
# _dump_captured_stderr unit tests) makes the capture set-e-safe; on
# non-zero rc or an empty plan this now FAILs loudly via a single guarded
# assert and dumps the captured output via _dump_captured_stderr instead of
# dying silently.
#
# Stream split (amendment, reviewer finding): _run_capturing folds its
# wrapped command's stdout+stderr together (`>outfile 2>&1`), so piping
# verify.sh straight through it would fold any stderr noise into F2_PLAN too
# — a behavioral change from the original capture, which was stdout-only
# (`2>/dev/null` dropped stderr entirely). _f2_capture_print_plan below
# diverts verify.sh's OWN stderr to its own file (F2_ERR) via an inner
# redirect that takes effect BEFORE _run_capturing's outer `2>&1` ever sees
# it, so only the plan text reaches F2_OUT/F2_PLAN — matching the original
# stdout-only capture exactly — while F2_ERR (genuinely stderr-only, unlike
# the old merged file of the same name) is still there to dump on failure.
_f2_capture_print_plan() {
    bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan 2>"$1"
}

_F2_TMPDIR="$(mktemp -d)"
_TMPDIRS+=("$_F2_TMPDIR")
F2_OUT="$_F2_TMPDIR/f2_stdout.txt"
F2_ERR="$_F2_TMPDIR/f2_stderr.txt"
_F2_RC=0
_run_capturing "$F2_OUT" _f2_capture_print_plan "$F2_ERR" || _F2_RC=$?
F2_PLAN="$(cat "$F2_OUT" 2>/dev/null || true)"

if [ "$_F2_RC" -eq 0 ] && [ -n "$F2_PLAN" ]; then
    F2_ACQ_LINE="$(printf '%s\n' "$F2_PLAN" | grep 'test-run semaphore.*ACQUIRE' | head -1)"
    echo "  [F2] ACQUIRE annotation: ${F2_ACQ_LINE}" >&2
    assert "F2: ACQUIRE annotation is a # comment (not a bare timeout/exec command)" \
        bash -c 'printf "%s\n" "$1" | grep -q "^#"' _ "$F2_ACQ_LINE"
    assert "F2: ACQUIRE annotation references clock-stop region (REIFY_CLOCK / clock-stop / dark_factory:1916)" \
        bash -c 'printf "%s\n" "$1" | grep -qE "REIFY_CLOCK|clock-stop|dark_factory:1916"' _ "$F2_ACQ_LINE"
else
    assert "F2: print-plan capture succeeded (rc 0, non-empty plan) — got rc=${_F2_RC} (5111 silent-FAIL guard; see dumped output below)" \
        false
    _dump_captured_stderr "F2 print-plan stdout" "$F2_OUT"
    _dump_captured_stderr "F2 print-plan stderr" "$F2_ERR"
fi

# run_background_verify_check_no_bypass
# Runs a single DF_VERIFY_ROLE=background verify.sh test with the slot FREE
# (no external holder — proving the gated path ran needs no contention, just
# an event-log record) and REIFY_SLOT_EVENT_LOG set. Sets H_RC/H_ERR/H_EVENTLOG.
# Mirrors run_merge_while_task_slot_held's hermetic-harness idiom (stub dir,
# apply_hermetic_env inside a subshell so exports don't leak to the outer
# shell), but asserts the OPPOSITE outcome: background must actually acquire
# the slot, not bypass it.
# REIFY_INFRA_SUITE_ACTIVE=1 (task 5210, mirroring task 5125's Section-B
# idiom): step-8 of this task makes background run the wholesale run_all.sh
# infra pool (like merge), so a nested background verify inside THIS infra
# suite would otherwise recurse (run_all -> this test -> background verify ->
# run_all -> ...). Scoped narrowly to this one spawn, not broadcast, for the
# same ambient-isolation reason documented at the run_all.sh pool guard.
run_background_verify_check_no_bypass() {
    local _tmpdir _stubdir _lock
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")
    _stubdir="$_tmpdir/stubs"
    _lock="$_tmpdir/sem.lock"
    mkdir -p "$_stubdir"
    # Stub cargo with SLEEP=0: free-slot run should be fast (instant nextest pass).
    REIFY_E2E_CARGO_SLEEP=0 make_stub_bin "$_stubdir"

    local _eventlog
    _eventlog="$_tmpdir/events.log"
    : > "$_eventlog"
    H_EVENTLOG="$_eventlog"

    H_ERR="$_tmpdir/background_err.txt"
    touch "$H_ERR"

    H_LEDGER="$_tmpdir/sweep-ledger.jsonl"

    H_RC=0
    (
        apply_hermetic_env "$_stubdir" "$_lock" 30
        export REIFY_SLOT_EVENT_LOG="$_eventlog"
        export REIFY_BACKGROUND_SWEEP_LEDGER="$H_LEDGER"
        REIFY_INFRA_SUITE_ACTIVE=1 DF_VERIFY_ROLE=background bash "$REPO_ROOT/scripts/verify.sh" test --scope all
    ) 2>"$H_ERR" || H_RC=$?
}

# ===========================================================================
# Section H: background non-exemption (execute mode; task 5210)
# ===========================================================================
# Contrasts Section B's merge exemption: DF_VERIFY_ROLE=background must NOT
# bypass test_semaphore_acquire — the merge check in lib_test_semaphore.sh test_semaphore_acquire is a strict
# `= "merge"` check, so background falls through to the real acquire path
# unchanged. Proven two ways: the event log (R-technique, load-independent)
# records a real ACQUIRE, and stderr (S-technique) LACKS the merge-bypass
# marker. Unlike Section B, no external holder is needed — a free-slot
# acquire is sufficient proof the gated code path executed.
echo ""
echo "--- Section H: background non-exemption (execute mode, task 5210) ---"

H_RC=0
H_ERR=""
H_EVENTLOG=""
H_LEDGER=""
if [ "$_LANE_READY" = "1" ]; then
    run_background_verify_check_no_bypass
    assert "background-role verify.sh test succeeds with a free slot (exit 0, got ${H_RC})" \
        test "$H_RC" -eq 0
    # Mode-4 observability (task 5144 idiom): surface captured stderr when the
    # exit-code assertion above fails.
    if [ "$H_RC" -ne 0 ]; then
        _dump_captured_stderr "Section H background-role run (rc=${H_RC})" "$H_ERR"
    fi
    # --- Section H causal assertion (R-technique): background actually ACQUIRES the slot ---
    H_ACQ_COUNT=$(awk '$3 == "ACQUIRE"' "$H_EVENTLOG" | wc -l | tr -d ' ')
    assert "Section H causal: background recorded an ACQUIRE event (slot actually taken, count=${H_ACQ_COUNT})" \
        test "$H_ACQ_COUNT" -ge 1
    # --- Section H structural assertion (S-technique): merge-bypass marker ABSENT ---
    assert "Section H structural: stderr LACKS the merge-bypass marker (background is non-exempt, contrast Section B)" \
        bash -c '! grep -qF "lib_test_semaphore.sh: bypass (role=merge)" "$1"' _ "$H_ERR"
    # --- Section H ledger isolation (task 7423): the completed background run's
    # verdict record lands in the scratch ledger, never the main checkout's.
    H_LEDGER_COUNT=$(wc -l < "$H_LEDGER" 2>/dev/null | tr -d ' ')
    assert "Section H ledger isolation: background verdict went to the scratch ledger (records=${H_LEDGER_COUNT:-0}, want 1)" \
        test "${H_LEDGER_COUNT:-0}" -eq 1
else
    assert "Section H SKIPPED: the lane's preflight outputs are not ready — cannot run execute-mode e2e sections (see the [lane-ready] diagnostic above)" \
        false
fi

test_summary
