#!/usr/bin/env bash
# run-all-bucket: pool
# pool: SIGTERM reaches only the suite's own fixture run_all.sh processes; private pool locks, no real CPU burn, no cgroups.
#
# Tests for tests/infra/run_all.sh's interruption markers (split out of
# test_run_all.sh by task 8696): the live clock-stop reason marker on a pool
# slot wait; the partial FAILED/INTERRUPTED markers when SIGTERM lands on the
# pool, a capture-mode serial member, the legacy serial branch or a worker
# still queued for its slot; and the INTERRUPTED-worktree marker. Every
# sub-case drives run_all.sh on a temp fixture dir, never the real
# tests/infra/, which would recurse (this file is itself discovered there).
# It shares run_all_test_preamble_lib.sh with test_run_all.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# The shared preamble (see run_all_test_preamble_lib.sh's header for what it provides).
[ -f "$SCRIPT_DIR/run_all_test_preamble_lib.sh" ] || { echo "ERROR: run_all_test_preamble_lib.sh not found at $SCRIPT_DIR/run_all_test_preamble_lib.sh"; exit 1; }
source "$SCRIPT_DIR/run_all_test_preamble_lib.sh"
run_all_test_require_inputs

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

# slot_holder_handshake_lib.sh (task 6247) — causal holder-handshake primitives.
# A fixed pause after backgrounding a holder can be OUTRUN under load: the
# holder is not yet holding, so the code under test finds the resource FREE and
# silently stops testing contention at all. T24 waits on holder_wait_until_held,
# and T25's hold mock sources the lib by its "$SCRIPT_DIR" path.
[ -f "$SCRIPT_DIR/slot_holder_handshake_lib.sh" ] || { echo "ERROR: slot_holder_handshake_lib.sh not found at $SCRIPT_DIR/slot_holder_handshake_lib.sh"; exit 1; }
source "$SCRIPT_DIR/slot_holder_handshake_lib.sh"

echo "=== run_all.sh interruption marker tests ==="

# -- Test 24: pool slot_acquire wait emits a live clock-stop reason marker (task #5147) --
# On a REAL host-global pool-lock wait (forced here via an externally held
# slot-1, test_run_all_host_infra.sh's T16b/T17c external-holder pattern), the pool worker's
# slot_acquire call must emit a LIVE @@REIFY_CLOCK_STOP@@ reason=<token>
# marker to stderr -- the exact span dark_factory:1916 reads to pause/resume
# its wall-clock verify-timeout budget (scripts/lib_clock_stop.sh). Today the
# pool worker's slot_acquire call (run_all.sh) passes only 3 args (no REASON),
# so no marker is emitted on a real wait -- this is the RED case. Intra-
# invocation the pool never self-contends (worker-shell throttle == slot
# count N), so this can only be forced via cross-invocation contention on a
# shared lock: REIFY_RUN_ALL_POOL_CONCURRENCY=1 makes the lock have exactly
# one slot (.slot-1), which is pre-held externally before invoking run_all.sh.
echo ""
echo "--- Test 24: pool slot_acquire wait emits a live clock-stop reason marker ---"

TMPDIR_T24="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T24")

MANIFEST_T24="$TMPDIR_T24/classification.manifest"
printf 'test_pool_1.sh pool\n' > "$MANIFEST_T24"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T24/test_pool_1.sh"
chmod +x "$TMPDIR_T24/test_pool_1.sh"

LOCK_T24="$TMPDIR_T24/pool-t24.lock"

# Background holder: acquire the sole slot (.slot-1) and hold it for 30s
# (well past the REIFY_RUN_ALL_POOL_WAIT=2 deadline below), forcing the
# pool worker's own slot_acquire call to actually wait.
( flock -x 9; sleep 30 ) 9>>"${LOCK_T24}.slot-1" &
_HOLDER_T24=$!

# Bounded poll (not a fixed sleep) confirming the holder actually owns
# slot-1 before invoking run_all.sh: under host load the holder's own
# `flock -x` might not land within a fixed 0.2s window, letting the pool
# worker acquire the uncontended slot with no wait and emit no marker --
# a false T24a.
# A non-blocking acquire attempt on the same slot file that FAILS is proof
# the holder holds it. That barrier is now stated once, in
# tests/infra/slot_holder_handshake_lib.sh, together with its self-healing
# `9>>` open and the BROKEN-INFRA BACKSTOP rationale for the poll budget;
# this was the third divergent copy of it (task 6247).
holder_wait_until_held "${LOCK_T24}.slot-1" || true

# Separate stdout/stderr capture files (test_run_all_pool.sh's T22 pattern) -- the assertions
# below need to distinguish which stream the marker lands on.
T24_STDOUT="$TMPDIR_T24/stdout.txt"
T24_STDERR="$TMPDIR_T24/stderr.txt"
t24_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T24" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T24" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_WAIT=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T24" >"$T24_STDOUT" 2>"$T24_STDERR" || t24_rc=$?

kill "$_HOLDER_T24" 2>/dev/null || true
wait "$_HOLDER_T24" 2>/dev/null || true
rm -f "$LOCK_T24" "${LOCK_T24}.slot-1"

if grep -Fq '@@REIFY_CLOCK_STOP@@ reason=test_slot_starvation' "$T24_STDERR"; then
    assert "T24a: stderr contains a live @@REIFY_CLOCK_STOP@@ reason=test_slot_starvation marker" true
else
    assert "T24a: stderr contains a live @@REIFY_CLOCK_STOP@@ reason=test_slot_starvation marker (got stderr: $(sed 's/^/  | /' "$T24_STDERR"))" false
fi

if grep -Fq '@@REIFY_QUOTED_CLOCK_STOP@@' "$T24_STDERR"; then
    assert "T24b: stderr does NOT contain the sanitized @@REIFY_QUOTED_CLOCK_STOP@@ form (marker rode the unsanitized parent stream) (got stderr: $(sed 's/^/  | /' "$T24_STDERR"))" false
else
    assert "T24b: stderr does NOT contain the sanitized @@REIFY_QUOTED_CLOCK_STOP@@ form (marker rode the unsanitized parent stream)" true
fi

if grep -Fq '@@REIFY_CLOCK_STOP@@' "$T24_STDOUT"; then
    assert "T24c: STOP marker is on stderr, NOT stdout (got stdout: $(sed 's/^/  | /' "$T24_STDOUT"))" false
else
    assert "T24c: STOP marker is on stderr, NOT stdout" true
fi

if [[ "$(cat "$T24_STDOUT")" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T24d: byte-exact Summary line intact (1 discovered, 0 failed)" true
else
    assert "T24d: byte-exact Summary line intact (1 discovered, 0 failed) (got: $(sed 's/^/  | /' "$T24_STDOUT"))" false
fi

assert "T24e: run_all.sh exits 0 (soft-admit past the wait deadline, member passes)" \
    test "$t24_rc" -eq 0

# -- Test 25: partial FAILED/INTERRUPTED marker on outer-timeout SIGTERM (task #5147) --
# The merge-tier outer envelope (verify.sh's run_all.sh add_tool line) wraps
# run_all.sh in `timeout --kill-after=...`. timeout sends SIGTERM first (SIGKILL only after the kill-after
# grace period), so a TERM trap gets a real window to emit a reclassification
# marker before death. Without one, a mid-run SIGTERM leaves no Summary/FAILED
# line and dark-factory's classifier falls through to a tree_sitter_generate_error
# mislabel instead of test_failure. RED sub-case: a fast-failing pool member
# ("boom") plus a pool member ("hang") that is held until the test releases it,
# under REIFY_RUN_ALL_POOL_CONCURRENCY=1 (one member admitted at a time on a
# private lock, so no lock contention -- keeps this test's markers independent
# of Test 24's). The harness waits (bounded, not a fixed sleep) on the run's
# verify event channel for the second member_start: under a bound of 1 that
# means boom's attempt is over, and its failure is on record. It then waits for
# hang's READY announcement, confirming the run is still mid-flight, before
# firing SIGTERM itself -- decoupling the signal's timing from absolute
# wall-clock guesswork under host load -- while the parent is blocked in the
# Phase-1 `wait` for hang, into the new trap. Output is captured to a FILE, not
# `$(...)`: the orphaned hang-worker subshell (reparented on run_all.sh's
# death, still holding an inherited copy of the original pipe's write end until
# the test releases it) would otherwise hold a command-substitution pipe open
# long past run_all.sh's own death. GREEN regression sub-case: an all-pass run
# with NO timeout must stay byte-identical (no INTERRUPTED/(partial), byte-exact
# Summary) -- proves the trap is signal-only and never fires on the normal path.
echo ""
echo "--- Test 25: partial FAILED/INTERRUPTED marker on outer-timeout SIGTERM ---"

# _t25_write_hold_member <script-path> <hold-dir> -- writes an executable member
# that announces READY with its PID (tmp+mv, so READY is never seen empty), then
# stays until the test releases it. <hold-dir>/{ready,release,outcome} are its
# READY/RELEASE/OUTCOME paths. Its 600-iteration wait is only a broken-infra
# backstop and is recorded as `backstop` if it ever ends the hold.
_t25_write_hold_member() {
    local _script="$1" _hold_dir="$2"
    {
        printf '#!/usr/bin/env bash\nset -euo pipefail\n'
        printf 'source %q\n' "$SCRIPT_DIR/slot_holder_handshake_lib.sh"
        printf 'READY=%q\nRELEASE=%q\nOUTCOME=%q\n' \
            "$_hold_dir/ready" "$_hold_dir/release" "$_hold_dir/outcome"
        cat <<'HANGBODY'
echo "$$" > "$READY.tmp" && mv "$READY.tmp" "$READY"
if holder_wait_for_marker "$RELEASE" 600; then echo released > "$OUTCOME"; else echo backstop > "$OUTCOME"; fi
exit 0
HANGBODY
    } > "$_script"
    chmod +x "$_script"
}

# -- RED sub-case: mid-run SIGTERM ---------------------------------------
TMPDIR_T25="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25")

# Paths the hang member owns: ready (its PID), release (created by this
# test) and outcome (how its hold ended).
T25_HANG_DIR="$TMPDIR_T25/hang"
mkdir -p "$T25_HANG_DIR"

MANIFEST_T25="$TMPDIR_T25/classification.manifest"
cat > "$MANIFEST_T25" <<'EOF'
test_pool_boom.sh pool
test_pool_hang.sh pool
EOF
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T25/test_pool_boom.sh"
chmod +x "$TMPDIR_T25/test_pool_boom.sh"
_t25_write_hold_member "$TMPDIR_T25/test_pool_hang.sh" "$T25_HANG_DIR"

LOCK_T25="$TMPDIR_T25/pool-t25.lock"
T25_OUT="$TMPDIR_T25/out.txt"
T25_CHANNEL="$TMPDIR_T25/events.jsonl"
t25_rc=0

# Launch run_all.sh directly (rather than under a fixed `timeout N`) so
# the SIGTERM can be fired once the run's event channel shows boom's
# attempt is over and hang has announced READY. The bounded wait below
# reacts as soon as the record lands rather than always waiting the full
# window. A background SIGKILL fallback mirrors `timeout`'s -k grace
# period, in case the TERM trap somehow doesn't reap it.
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T25" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$T25_CHANNEL" \
    bash "$RUN_ALL" "$TMPDIR_T25" >"$T25_OUT" 2>&1 &
t25_pid=$!

# Under the pool bound of 1, the second member_start means the first
# member's attempt has closed. hang is held until released, so the closed
# one is boom, and its failure is recorded before SIGTERM. The timeout is a
# broken-infra backstop only: 10s x the load factor (at most 80s), under
# hang's own backstop, 600 x 0.2s = 120s.
source "$LOAD_TOLERANCE_LIB"
t25_wait_secs="$(load_tolerant_attempts 10)"
if python3 -I "$VERIFY_EVENTS" wait "$T25_CHANNEL" --event member_start --where attempt=1 --count 2 --timeout "$t25_wait_secs"; then t25_both_started=1; else t25_both_started=0; fi

# SIGTERM must land on a run still mid-flight: wait for hang's READY
# rather than assuming it from timing.
if holder_wait_for_marker "$T25_HANG_DIR/ready"; then t25_hang_started=1; else t25_hang_started=0; fi
kill -TERM "$t25_pid" 2>/dev/null || true
# Same main-shell kill -0 backstop as T25s below, and for the same reason: a
# `( sleep; kill ) &` helper TERMed straight after its fork still runs this
# script's EXIT trap and wipes the fixtures before the assertions read them.
t25_budget="$(load_tolerant_attempts 25)"
t25_polls=0
while kill -0 "$t25_pid" 2>/dev/null && [ "$t25_polls" -lt "$t25_budget" ]; do
    sleep 0.2
    t25_polls=$((t25_polls + 1))
done
if kill -0 "$t25_pid" 2>/dev/null; then kill -KILL "$t25_pid" 2>/dev/null || true; fi
wait "$t25_pid" 2>/dev/null || t25_rc=$?

# End the orphaned hang member now rather than leaving it to its backstop.
t25_hang_pid="$(cat "$T25_HANG_DIR/ready" 2>/dev/null || true)"
if [ -n "$t25_hang_pid" ]; then
    holder_release "$T25_HANG_DIR/release" "$t25_hang_pid" || true
else
    touch "$T25_HANG_DIR/release"
fi

if grep -q 'INTERRUPTED' "$T25_OUT"; then
    assert "T25a: mid-run SIGTERM output contains an INTERRUPTED summary line" true
else
    assert "T25a: mid-run SIGTERM output contains an INTERRUPTED summary line (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

if grep -Eq '^FAILED .*\(partial\)' "$T25_OUT"; then
    assert "T25b: mid-run SIGTERM output has a '^FAILED ... (partial)' classifier line" true
else
    assert "T25b: mid-run SIGTERM output has a '^FAILED ... (partial)' classifier line (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

if grep -Eq '^FAILED .*test_pool_boom\.sh.*\(partial\)' "$T25_OUT"; then
    assert "T25c: the partial FAILED line names test_pool_boom.sh" true
else
    assert "T25c: the partial FAILED line names test_pool_boom.sh (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

# 25p: the member still running when TERM lands is named, and ONLY it: the exact
# whole line proves it is hang, whose attempt was in flight, and not boom, whose
# attempt had ended (boom is already on the FAILED lines above).
if grep -qxF '=== IN-FLIGHT/HUNG: test_pool_hang.sh ===' "$T25_OUT"; then
    assert "T25p: the mid-run SIGTERM output names the member still running: '=== IN-FLIGHT/HUNG: test_pool_hang.sh ==='" true
else
    assert "T25p: the mid-run SIGTERM output names the member still running: '=== IN-FLIGHT/HUNG: test_pool_hang.sh ===' (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

# 25q: the in-flight line comes before both classifier lines, so it never shifts
# a line dark-factory's `^FAILED\s` attribution reads. A missing line is a failure.
t25q_inflight_line="$(grep -n -m1 -F '=== IN-FLIGHT/HUNG:' "$T25_OUT" | cut -d: -f1)" || t25q_inflight_line=""
t25q_banner_line="$(grep -n -m1 -E '^=== FAILED: .*\(partial\) ===$' "$T25_OUT" | cut -d: -f1)" || t25q_banner_line=""
t25q_failed_line="$(grep -n -m1 -E '^FAILED .*\(partial\)$' "$T25_OUT" | cut -d: -f1)" || t25q_failed_line=""
if [ -n "$t25q_inflight_line" ] && [ -n "$t25q_banner_line" ] && [ -n "$t25q_failed_line" ] \
    && [ "$t25q_inflight_line" -lt "$t25q_banner_line" ] && [ "$t25q_inflight_line" -lt "$t25q_failed_line" ]; then
    assert "T25q: the IN-FLIGHT/HUNG line precedes both '(partial)' FAILED lines" true
else
    assert "T25q: the IN-FLIGHT/HUNG line precedes both '(partial)' FAILED lines (IN-FLIGHT/HUNG at line '${t25q_inflight_line}', FAILED banner at '${t25q_banner_line}', FAILED at '${t25q_failed_line}'; got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

# 25i: the channel closes the interrupted run with the same names T25c reads
# off the text line. A list field matches by its JSON spelling.
t25i_closes="$(events_count "$T25_CHANNEL" run_finish interrupted=true 'failed=["test_pool_boom.sh"]')" || t25i_closes=reader-failed
assert "T25i: the event channel closes the interrupted run with failed=[test_pool_boom.sh] (got $t25i_closes matching run_finish records)" \
    test "$t25i_closes" = 1

assert "T25d: run_all.sh did NOT exit 0 (interrupted mid-run)" \
    test "$t25_rc" -ne 0

assert "T25 control: both pool members had started under a pool bound of 1 before SIGTERM fired (two member_start records) -- boom's attempt was over" \
    test "$t25_both_started" -eq 1

assert "T25 control: the hang member had started before SIGTERM fired (READY observed) -- the signal landed on a run still mid-flight" \
    test "$t25_hang_started" -eq 1

t25_hang_outcome="$(cat "$T25_HANG_DIR/outcome" 2>/dev/null || true)"
if [ "$t25_hang_outcome" = released ]; then
    assert "T25 control: the hang member held until the test released it (outcome: released), not until its own backstop" true
else
    assert "T25 control: the hang member held until the test released it (outcome: ${t25_hang_outcome:-none}), not until its own backstop" false
fi

# -- GREEN regression sub-case: normal (untouched) path stays byte-identical --
TMPDIR_T25B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25B")

MANIFEST_T25B="$TMPDIR_T25B/classification.manifest"
printf 'test_pool_1.sh pool\n' > "$MANIFEST_T25B"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T25B/test_pool_1.sh"
chmod +x "$TMPDIR_T25B/test_pool_1.sh"

t25b_rc=0
t25b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25B" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T25B/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$TMPDIR_T25B/events.jsonl" \
    bash "$RUN_ALL" "$TMPDIR_T25B" 2>&1)" || t25b_rc=$?

if [[ "$t25b_out" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T25e: GREEN regression -- byte-exact Summary line on the normal (untouched) path" true
else
    assert "T25e: GREEN regression -- byte-exact Summary line on the normal (untouched) path (got: $t25b_out)" false
fi

if [[ "$t25b_out" != *"INTERRUPTED"* ]]; then
    assert "T25f: GREEN regression -- normal path emits no INTERRUPTED marker" true
else
    assert "T25f: GREEN regression -- normal path emits no INTERRUPTED marker (got: $t25b_out)" false
fi

if [[ "$t25b_out" != *"(partial)"* ]]; then
    assert "T25g: GREEN regression -- normal path emits no (partial) marker" true
else
    assert "T25g: GREEN regression -- normal path emits no (partial) marker (got: $t25b_out)" false
fi

if [[ "$t25b_out" != *"IN-FLIGHT/HUNG"* ]]; then
    assert "T25r: GREEN regression -- normal path emits no IN-FLIGHT/HUNG line" true
else
    assert "T25r: GREEN regression -- normal path emits no IN-FLIGHT/HUNG line (got: $t25b_out)" false
fi

assert "T25h: GREEN regression -- normal path exits 0" \
    test "$t25b_rc" -eq 0

# 25j/25k: the same normal run, read from its own channel. 25j shows the member
# really ran and passed; 25k is the channel twin of 25f -- the trap never fired.
t25j_passes="$(events_count "$TMPDIR_T25B/events.jsonl" member_finish member=test_pool_1.sh verdict=PASS)" || t25j_passes=reader-failed
assert "T25j: GREEN regression -- the event channel records exactly one PASS member_finish for test_pool_1.sh (got $t25j_passes)" \
    test "$t25j_passes" = 1

t25k_clean_ends="$(events_count "$TMPDIR_T25B/events.jsonl" run_finish interrupted=false)" || t25k_clean_ends=reader-failed
assert "T25k: GREEN regression -- the event channel records exactly one run_finish, not interrupted (got $t25k_clean_ends)" \
    test "$t25k_clean_ends" = 1

# -- Test 25 (continued): the same markers when SIGTERM lands during a
# CAPTURE-mode serial member (task 9412) -----------------------------------
# The TERM trap runs in the main shell, and so does a Phase-2 serial member:
# `_ra_run_member` capture mode redirects fd 1/2 to the member's out file for
# the whole spawn. Bash defers the trap until the foreground member exits and
# then runs it INSIDE that still-active redirect, so a handler that writes to
# plain fd 1 puts its markers in the member's capture file and the verify
# stream shows no Summary/FAILED line at all. The pool-phase sub-case above
# cannot see this: there the parent is blocked in the `wait` builtin with fd 1
# untouched. stdout and stderr go to SEPARATE files, so "on run_all's own
# stdout" is asserted literally.
echo ""
echo "--- Test 25 (continued): partial FAILED/INTERRUPTED marker reaches run_all's own stdout when SIGTERM lands during a capture-mode serial member ---"

TMPDIR_T25S="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25S")

T25S_HANG_DIR="$TMPDIR_T25S/hang"
mkdir -p "$T25S_HANG_DIR"
# TMPDIR points at a test-owned dir: T25t reads it, to confirm run_all.sh leaves
# nothing behind in it when the deferred TERM trap ends the run.
mkdir "$TMPDIR_T25S/tmp"

MANIFEST_T25S="$TMPDIR_T25S/classification.manifest"
cat > "$MANIFEST_T25S" <<'EOF'
test_pool_boom.sh pool
test_serial_hang.sh intra-run-serial
EOF
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T25S/test_pool_boom.sh"
chmod +x "$TMPDIR_T25S/test_pool_boom.sh"
_t25_write_hold_member "$TMPDIR_T25S/test_serial_hang.sh" "$T25S_HANG_DIR"

T25S_OUT="$TMPDIR_T25S/stdout.txt"
T25S_ERR="$TMPDIR_T25S/stderr.txt"
T25S_CHANNEL="$TMPDIR_T25S/events.jsonl"
t25s_rc=0

env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY \
    -u REIFY_RUN_ALL_CONTENT_SKIP -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25S" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T25S/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$T25S_CHANNEL" \
    TMPDIR="$TMPDIR_T25S/tmp" \
    bash "$RUN_ALL" "$TMPDIR_T25S" >"$T25S_OUT" 2>"$T25S_ERR" &
t25s_pid=$!

# Phase 2 starts only after the Phase-1 join, so the capture-mode member_start
# means boom's rc=1 is already on record. The timeout is a broken-infra
# backstop only: 10s x the load factor, under the hold member's own backstop.
t25s_wait_secs="$(load_tolerant_attempts 10)"
if python3 -I "$VERIFY_EVENTS" wait "$T25S_CHANNEL" --event member_start --where member=test_serial_hang.sh --where mode=capture --where attempt=1 --timeout "$t25s_wait_secs"; then t25s_serial_started=1; else t25s_serial_started=0; fi
if holder_wait_for_marker "$T25S_HANG_DIR/ready"; then t25s_hang_started=1; else t25s_hang_started=0; fi

# The member is the foreground child, so this TERM stays pending until the
# release below ends the member; the deferred trap then fires inside the
# capture redirect.
kill -TERM "$t25s_pid" 2>/dev/null || true
t25s_hang_pid="$(cat "$T25S_HANG_DIR/ready" 2>/dev/null || true)"
if [ -n "$t25s_hang_pid" ]; then
    holder_release "$T25S_HANG_DIR/release" "$t25s_hang_pid" || true
else
    touch "$T25S_HANG_DIR/release"
fi
# run_all must now die of its re-raised SIGTERM: wait for that, and SIGKILL it
# only if a broken run_all outlives the load-scaled backstop. No `( sleep; kill )
# &` helper here: killed straight after its fork (run_all is usually dead by
# now), such a subshell still runs this script's EXIT trap and wipes the
# fixtures before the assertions read them.
t25s_budget="$(load_tolerant_attempts 25)"
t25s_polls=0
while kill -0 "$t25s_pid" 2>/dev/null && [ "$t25s_polls" -lt "$t25s_budget" ]; do
    sleep 0.2
    t25s_polls=$((t25s_polls + 1))
done
if kill -0 "$t25s_pid" 2>/dev/null; then kill -KILL "$t25s_pid" 2>/dev/null || true; fi
wait "$t25s_pid" 2>/dev/null || t25s_rc=$?

t25s_dump="stdout: $(sed 's/^/  | /' "$T25S_OUT" 2>&1) stderr: $(sed 's/^/  | /' "$T25S_ERR" 2>&1)" || true

if grep -qxF '=== Summary: INTERRUPTED (outer timeout; partial results) ===' "$T25S_OUT"; then
    assert "T25l: SIGTERM during a capture-mode serial member puts the INTERRUPTED summary line on run_all's own stdout" true
else
    assert "T25l: SIGTERM during a capture-mode serial member puts the INTERRUPTED summary line on run_all's own stdout (got: $t25s_dump)" false
fi

if grep -Eq '^FAILED .*test_pool_boom\.sh.*\(partial\)$' "$T25S_OUT"; then
    assert "T25m: SIGTERM during a capture-mode serial member puts the '^FAILED ... test_pool_boom.sh ... (partial)' classifier line on run_all's own stdout" true
else
    assert "T25m: SIGTERM during a capture-mode serial member puts the '^FAILED ... test_pool_boom.sh ... (partial)' classifier line on run_all's own stdout (got: $t25s_dump)" false
fi

if grep -Eq '^=== FAILED: .*test_pool_boom\.sh.* \(partial\) ===$' "$T25S_OUT"; then
    assert "T25n: SIGTERM during a capture-mode serial member puts the '=== FAILED: ... test_pool_boom.sh ... (partial) ===' line on run_all's own stdout" true
else
    assert "T25n: SIGTERM during a capture-mode serial member puts the '=== FAILED: ... test_pool_boom.sh ... (partial) ===' line on run_all's own stdout (got: $t25s_dump)" false
fi

assert "T25o: run_all.sh exits 143 (the handler re-raises SIGTERM) after a SIGTERM during a capture-mode serial member (got rc $t25s_rc)" \
    test "$t25s_rc" -eq 143

# 25s: the capture-mode member the deferred trap cut short is named, on
# run_all's own stdout (not in the member's capture file).
if grep -qxF '=== IN-FLIGHT/HUNG: test_serial_hang.sh ===' "$T25S_OUT"; then
    assert "T25s: SIGTERM during a capture-mode serial member names it on run_all's own stdout: '=== IN-FLIGHT/HUNG: test_serial_hang.sh ==='" true
else
    assert "T25s: SIGTERM during a capture-mode serial member names it on run_all's own stdout: '=== IN-FLIGHT/HUNG: test_serial_hang.sh ===' (got: $t25s_dump)" false
fi

# 25t: run_all.sh removes its own scratch before it dies of the re-raised TERM.
# The deferred trap runs only after the member, and the removal of that member's
# private TMPDIR, has finished, so the test-owned TMPDIR must hold no entry.
if [ -z "$(find "$TMPDIR_T25S/tmp" -mindepth 1 -print -quit 2>/dev/null)" ]; then
    assert "T25t: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM during a capture-mode serial member" true
else
    assert "T25t: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM during a capture-mode serial member (left: $(ls -A "$TMPDIR_T25S/tmp" 2>&1 | tr '\n' ' '))" false
fi

assert "T25 (continued) control: the capture-mode member_start record for test_serial_hang.sh was observed before SIGTERM fired -- boom's Phase-1 failure was already on record" \
    test "$t25s_serial_started" -eq 1

assert "T25 (continued) control: the serial hang member had started (READY observed) before SIGTERM fired -- the signal landed on a run still mid-member" \
    test "$t25s_hang_started" -eq 1

t25s_hang_outcome="$(cat "$T25S_HANG_DIR/outcome" 2>/dev/null || true)"
if [ "$t25s_hang_outcome" = released ]; then
    assert "T25 (continued) control: the serial hang member held until the test released it (outcome: released), not until its own backstop" true
else
    assert "T25 (continued) control: the serial hang member held until the test released it (outcome: ${t25s_hang_outcome:-none}), not until its own backstop" false
fi

# -- Test 25 (continued): the legacy serial branch names its in-flight member
# and leaves TMPDIR empty on SIGTERM (task 9414) ------------------------------
# The legacy branch (REIFY_RUN_ALL_POOL_DISABLE=1) keeps its out and rc files
# in a name-keyed serial workdir, not the pool's index-keyed one, and the member
# is the foreground stream pipeline. As in the capture-mode sub-case above, the
# TERM stays pending until the member exits; the deferred trap then runs inside
# _ra_run_member, before the rc file is written, so the member is still in
# flight and must be named. The trap removes the serial workdir before it
# re-raises, so the test-owned TMPDIR must hold nothing afterwards.
echo ""
echo "--- Test 25 (continued): the legacy serial branch names its in-flight member and leaves TMPDIR empty on SIGTERM ---"

TMPDIR_T25L="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25L")

T25L_HANG_DIR="$TMPDIR_T25L/hang"
mkdir -p "$T25L_HANG_DIR"
mkdir "$TMPDIR_T25L/tmp"

MANIFEST_T25L="$TMPDIR_T25L/classification.manifest"
printf 'test_legacy_hang.sh pool\n' > "$MANIFEST_T25L"
_t25_write_hold_member "$TMPDIR_T25L/test_legacy_hang.sh" "$T25L_HANG_DIR"

T25L_OUT="$TMPDIR_T25L/stdout.txt"
T25L_ERR="$TMPDIR_T25L/stderr.txt"
t25l_rc=0

env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY \
    -u REIFY_RUN_ALL_CONTENT_SKIP -u REIFY_RUN_ALL_SKIP_STATE \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25L" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T25L/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$TMPDIR_T25L/events.jsonl" \
    TMPDIR="$TMPDIR_T25L/tmp" \
    bash "$RUN_ALL" "$TMPDIR_T25L" >"$T25L_OUT" 2>"$T25L_ERR" &
t25l_pid=$!

if holder_wait_for_marker "$T25L_HANG_DIR/ready"; then t25l_hang_started=1; else t25l_hang_started=0; fi

# The member is the foreground child, so this TERM stays pending until the
# release below ends the member.
kill -TERM "$t25l_pid" 2>/dev/null || true
t25l_hang_pid="$(cat "$T25L_HANG_DIR/ready" 2>/dev/null || true)"
if [ -n "$t25l_hang_pid" ]; then
    holder_release "$T25L_HANG_DIR/release" "$t25l_hang_pid" || true
else
    touch "$T25L_HANG_DIR/release"
fi
# Same wait as above: run_all must die of its re-raised SIGTERM, with a
# load-scaled SIGKILL backstop and no `( sleep; kill ) &` helper.
t25l_budget="$(load_tolerant_attempts 25)"
t25l_polls=0
while kill -0 "$t25l_pid" 2>/dev/null && [ "$t25l_polls" -lt "$t25l_budget" ]; do
    sleep 0.2
    t25l_polls=$((t25l_polls + 1))
done
if kill -0 "$t25l_pid" 2>/dev/null; then kill -KILL "$t25l_pid" 2>/dev/null || true; fi
wait "$t25l_pid" 2>/dev/null || t25l_rc=$?

t25l_dump="stdout: $(sed 's/^/  | /' "$T25L_OUT" 2>&1) stderr: $(sed 's/^/  | /' "$T25L_ERR" 2>&1)" || true

if grep -qxF '=== IN-FLIGHT/HUNG: test_legacy_hang.sh ===' "$T25L_OUT"; then
    assert "T25u: SIGTERM in the legacy serial branch names the member still running: '=== IN-FLIGHT/HUNG: test_legacy_hang.sh ==='" true
else
    assert "T25u: SIGTERM in the legacy serial branch names the member still running: '=== IN-FLIGHT/HUNG: test_legacy_hang.sh ===' (got: $t25l_dump)" false
fi

if [ -z "$(find "$TMPDIR_T25L/tmp" -mindepth 1 -print -quit 2>/dev/null)" ]; then
    assert "T25v: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM in the legacy serial branch" true
else
    assert "T25v: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM in the legacy serial branch (left: $(ls -A "$TMPDIR_T25L/tmp" 2>&1 | tr '\n' ' '))" false
fi

assert "T25w: run_all.sh exits 143 (the handler re-raises SIGTERM) after a SIGTERM in the legacy serial branch (got rc $t25l_rc)" \
    test "$t25l_rc" -eq 143

assert "T25 (legacy serial) control: the hang member had started (READY observed) before SIGTERM fired -- the signal landed on a run still mid-member" \
    test "$t25l_hang_started" -eq 1

t25l_hang_outcome="$(cat "$T25L_HANG_DIR/outcome" 2>/dev/null || true)"
if [ "$t25l_hang_outcome" = released ]; then
    assert "T25 (legacy serial) control: the hang member held until the test released it (outcome: released), not until its own backstop" true
else
    assert "T25 (legacy serial) control: the hang member held until the test released it (outcome: ${t25l_hang_outcome:-none}), not until its own backstop" false
fi

# -- Test 25 (continued): a pool worker still queued for its slot is not in
# flight (task 9414) ---------------------------------------------------------
# Two claims about the IN-FLIGHT/HUNG line that every sub-case above leaves
# open, because each of them has a member running when the TERM lands:
#   - the line is printed only when some member is in flight (an empty one
#     would read `=== IN-FLIGHT/HUNG:  ===`, a line naming nothing);
#   - a pool worker still waiting in slot_acquire has not started, so it is
#     not named.
# The pool bound is 1 and the test itself holds the only slot, so the sole
# worker is queued behind it. Its first failed acquire emits the live
# clock-stop marker on run_all's stderr, which is the observable fact that the
# worker is queued; the TERM is sent only after that. The holder is released
# only after run_all is dead and its stdout has been read, so the worker can
# never be admitted ahead of the TERM.
echo ""
echo "--- Test 25 (continued): SIGTERM while the only pool worker is queued for its slot names no member ---"

# _t25_wait_for_text <file> <text> -- returns 0 once <file> contains the fixed
# string <text>. The load-scaled budget is a broken-infra backstop, not a timing
# assertion: reaching it means the text never came.
_t25_wait_for_text() {
    local _file="$1" _text="$2" _polls=0 _budget
    _budget="$(load_tolerant_attempts 100)"
    while [ "$_polls" -lt "$_budget" ]; do
        if grep -qF -- "$_text" "$_file" 2>/dev/null; then
            return 0
        fi
        sleep 0.2
        _polls=$((_polls + 1))
    done
    return 1
}

TMPDIR_T25Q="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25Q")

MANIFEST_T25Q="$TMPDIR_T25Q/classification.manifest"
printf 'test_queued.sh pool\n' > "$MANIFEST_T25Q"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T25Q/test_queued.sh"
chmod +x "$TMPDIR_T25Q/test_queued.sh"

LOCK_T25Q="$TMPDIR_T25Q/pool.lock"
T25Q_OUT="$TMPDIR_T25Q/stdout.txt"
T25Q_ERR="$TMPDIR_T25Q/stderr.txt"
t25q_rc=0

t25q_holder_pid="$(holder_spawn_gated "${LOCK_T25Q}.slot-1" "$TMPDIR_T25Q/holder.ready" "$TMPDIR_T25Q/holder.release")"
if holder_wait_until_held "${LOCK_T25Q}.slot-1"; then t25q_slot_held=1; else t25q_slot_held=0; fi

env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY \
    -u REIFY_RUN_ALL_CONTENT_SKIP -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25Q" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T25Q" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T25Q" >"$T25Q_OUT" 2>"$T25Q_ERR" &
t25q_pid=$!

if _t25_wait_for_text "$T25Q_ERR" '@@REIFY_CLOCK_STOP@@ reason=test_slot_starvation'; then t25q_queued=1; else t25q_queued=0; fi

# run_all's main shell is blocked in the Phase-1 `wait`, so the trap runs at once.
kill -TERM "$t25q_pid" 2>/dev/null || true
t25q_budget="$(load_tolerant_attempts 25)"
t25q_polls=0
while kill -0 "$t25q_pid" 2>/dev/null && [ "$t25q_polls" -lt "$t25q_budget" ]; do
    sleep 0.2
    t25q_polls=$((t25q_polls + 1))
done
if kill -0 "$t25q_pid" 2>/dev/null; then kill -KILL "$t25q_pid" 2>/dev/null || true; fi
wait "$t25q_pid" 2>/dev/null || t25q_rc=$?

# Read run_all's stdout before the holder lets the orphaned worker through.
t25q_stdout="$(cat "$T25Q_OUT" 2>&1)" || true
t25q_dump="stdout: $(sed 's/^/  | /' <<<"$t25q_stdout") stderr: $(sed 's/^/  | /' "$T25Q_ERR" 2>&1)" || true
holder_release "$TMPDIR_T25Q/holder.release" "$t25q_holder_pid" || true

if [[ "$t25q_stdout" == *'IN-FLIGHT/HUNG'* ]]; then
    assert "T25x: SIGTERM while the only pool worker is queued for its slot prints no IN-FLIGHT/HUNG line (got: $t25q_dump)" false
else
    assert "T25x: SIGTERM while the only pool worker is queued for its slot prints no IN-FLIGHT/HUNG line" true
fi

if grep -qxF 'FAILED (partial)' <<<"$t25q_stdout"; then
    assert "T25y: SIGTERM while the only pool worker is queued for its slot still prints the 'FAILED (partial)' classifier line" true
else
    assert "T25y: SIGTERM while the only pool worker is queued for its slot still prints the 'FAILED (partial)' classifier line (got: $t25q_dump)" false
fi

assert "T25z: run_all.sh exits 143 (the handler re-raises SIGTERM) after a SIGTERM while the only pool worker is queued for its slot (got rc $t25q_rc)" \
    test "$t25q_rc" -eq 143

assert "T25 (queued worker) control: the test held the only pool slot before run_all.sh started" \
    test "$t25q_slot_held" -eq 1

assert "T25 (queued worker) control: the worker's live clock-stop marker was observed before SIGTERM fired -- the signal landed on a worker queued in slot_acquire" \
    test "$t25q_queued" -eq 1

# -- Test 26: INTERRUPTED-worktree marker (task #5261, PRD merge-gate-health.md W4e) --
# Proves run_all.sh detects its OWN worktree (INFRA_DIR) being removed out
# from under it mid-run -- e.g. the _merge-verify worktree gutted by a
# restart -- and reclassifies that as ONE line-anchored
# `=== INTERRUPTED (worktree removed) ===` marker + a distinct exit code
# (99), instead of letting Phase 2/2.5/3 emit N per-member
# "No such file or directory" (rc 127) failures that dark-factory would
# otherwise misclassify as N genuine test_failure results. The self-check is
# only "armed" when INFRA_DIR held a `run_all.sh` sentinel at startup --
# every fixture below deliberately plants a dummy `run_all.sh` file in its
# temp INFRA_DIR to arm it (a real merge-tier invocation runs `bash
# run_all.sh` with no arg, so INFRA_DIR == SCRIPT_DIR naturally satisfies
# this). `run_all.sh` never matches the `test_*.sh` discovery glob, so
# planting the sentinel is inert to discovery/partition/Summary counts.
echo ""
echo "--- Test 26: INTERRUPTED-worktree marker ---"

# -- 26a: POOL path -- the sole pool member nukes its own INFRA_DIR ------
# Deterministic (no wall-clock/race): with exactly one pool member, the
# Phase-1 `wait` join always completes only after this member (and its
# rm -rf) has finished, so the post-join self-check fires reliably.
TMPDIR_T26A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26A")
touch "$TMPDIR_T26A/run_all.sh"

MANIFEST_T26A="$TMPDIR_T26A/classification.manifest"
printf 'test_nuke_pool.sh pool\n' > "$MANIFEST_T26A"
cat > "$TMPDIR_T26A/test_nuke_pool.sh" <<'MOCKBODY'
#!/usr/bin/env bash
rm -rf "$NUKE_DIR"
exit 0
MOCKBODY
chmod +x "$TMPDIR_T26A/test_nuke_pool.sh"

t26a_rc=0
t26a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T26A" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T26A/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    NUKE_DIR="$TMPDIR_T26A" \
    bash "$RUN_ALL" "$TMPDIR_T26A" 2>&1)" || t26a_rc=$?

if grep -qE '^=== INTERRUPTED \(worktree removed\) ===$' <<<"$t26a_out"; then
    assert "T26a: POOL path -- worktree removal emits the line-anchored INTERRUPTED marker" true
else
    assert "T26a: POOL path -- worktree removal emits the line-anchored INTERRUPTED marker (got: $t26a_out)" false
fi

assert "T26a: POOL path -- worktree removal exits 99" \
    test "$t26a_rc" -eq 99

# -- 26b: LEGACY path (REIFY_RUN_ALL_POOL_DISABLE=1) -- first of two
# members nukes INFRA_DIR; the between-members top-of-loop check must
# catch it before the second member's `[ -f ]` discovery guard would
# otherwise silently `continue` right past it (a silent false success,
# not even a 127) ---------------------------------------------------
TMPDIR_T26B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26B")
touch "$TMPDIR_T26B/run_all.sh"

cat > "$TMPDIR_T26B/test_a_nuke.sh" <<'MOCKBODY'
#!/usr/bin/env bash
rm -rf "$NUKE_DIR"
exit 0
MOCKBODY
chmod +x "$TMPDIR_T26B/test_a_nuke.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T26B/test_b_second.sh"
chmod +x "$TMPDIR_T26B/test_b_second.sh"

t26b_rc=0
t26b_out="$(REIFY_RUN_ALL_POOL_DISABLE=1 \
    NUKE_DIR="$TMPDIR_T26B" \
    bash "$RUN_ALL" "$TMPDIR_T26B" 2>&1)" || t26b_rc=$?

if grep -qE '^=== INTERRUPTED \(worktree removed\) ===$' <<<"$t26b_out"; then
    assert "T26b: LEGACY path -- worktree removal between members emits the INTERRUPTED marker" true
else
    assert "T26b: LEGACY path -- worktree removal between members emits the INTERRUPTED marker (got: $t26b_out)" false
fi

assert "T26b: LEGACY path -- worktree removal exits 99" \
    test "$t26b_rc" -eq 99

# -- 26c: GREEN regression -- armed sentinel present but NEVER nuked must
# never false-fire: no INTERRUPTED marker, exit 0, byte-exact Summary --
TMPDIR_T26C="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26C")
touch "$TMPDIR_T26C/run_all.sh"

MANIFEST_T26C="$TMPDIR_T26C/classification.manifest"
printf 'test_pool_ok.sh pool\n' > "$MANIFEST_T26C"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T26C/test_pool_ok.sh"
chmod +x "$TMPDIR_T26C/test_pool_ok.sh"

t26c_rc=0
t26c_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T26C" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T26C/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T26C" 2>&1)" || t26c_rc=$?

if [[ "$t26c_out" != *"INTERRUPTED"* ]]; then
    assert "T26c: GREEN regression -- armed-but-intact run emits no INTERRUPTED marker" true
else
    assert "T26c: GREEN regression -- armed-but-intact run emits no INTERRUPTED marker (got: $t26c_out)" false
fi

if [[ "$t26c_out" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T26c: GREEN regression -- byte-exact Summary line when armed but intact" true
else
    assert "T26c: GREEN regression -- byte-exact Summary line when armed but intact (got: $t26c_out)" false
fi

assert "T26c: GREEN regression -- armed-but-intact run exits 0" \
    test "$t26c_rc" -eq 0

# -- 26d/26e: --scope host-infra and member-subset -- the same two-member nuke
# as 26b. The per-member check must fire BEFORE the second member is spawned:
# no header for it, no rc-127 FAIL, just the marker. 26d keeps its manifest and
# Lane-X lock OUTSIDE the nuked dir, so only the members' dir disappears.
_mk_t26_nuke_fixture() {  # <dir>
    touch "$1/run_all.sh"
    cat > "$1/test_a_nuke.sh" <<'MOCKBODY'
#!/usr/bin/env bash
rm -rf "$NUKE_DIR"
exit 0
MOCKBODY
    chmod +x "$1/test_a_nuke.sh"
    printf '#!/usr/bin/env bash\nexit 0\n' > "$1/test_b_second.sh"
    chmod +x "$1/test_b_second.sh"
}

TMPDIR_T26D="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26D")
T26D_INFRA="$TMPDIR_T26D/infra"
mkdir "$T26D_INFRA"
_mk_t26_nuke_fixture "$T26D_INFRA"
MANIFEST_T26D="$TMPDIR_T26D/classification.manifest"
printf 'test_a_nuke.sh host-exclusive\ntest_b_second.sh host-exclusive\n' > "$MANIFEST_T26D"
LOCK_T26D="$TMPDIR_T26D/lane-x.lock"

t26d_rc=0
t26d_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T26D" \
    REIFY_LANE_X_FLOCK_LOCK="$LOCK_T26D" \
    NUKE_DIR="$T26D_INFRA" \
    bash "$RUN_ALL" --scope host-infra "$T26D_INFRA" 2>&1)" || t26d_rc=$?
rm -f "$LOCK_T26D" "${LOCK_T26D}.slot-1"

TMPDIR_T26E="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26E")
_mk_t26_nuke_fixture "$TMPDIR_T26E"

t26e_rc=0
t26e_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_a_nuke.sh test_b_second.sh" \
    NUKE_DIR="$TMPDIR_T26E" \
    bash "$RUN_ALL" "$TMPDIR_T26E" 2>&1)" || t26e_rc=$?

for _t26_leg in d e; do
    case "$_t26_leg" in
        d) _t26_out="$t26d_out"; _t26_rc="$t26d_rc"; _t26_branch="HOST-INFRA" ;;
        e) _t26_out="$t26e_out"; _t26_rc="$t26e_rc"; _t26_branch="SUBSET" ;;
    esac
    _t26_markers="$(grep -cE '^=== INTERRUPTED \(worktree removed\) ===$' <<<"$_t26_out")" || true
    assert "T26$_t26_leg: $_t26_branch path -- worktree removal between members emits the INTERRUPTED marker once (got $_t26_markers)" \
        test "$_t26_markers" -eq 1
    assert "T26$_t26_leg: $_t26_branch path -- worktree removal exits 99 (got $_t26_rc)" \
        test "$_t26_rc" -eq 99
    _t26_second="$(grep -cF -- '--- Running: test_b_second.sh ---' <<<"$_t26_out")" || true
    assert "T26$_t26_leg: $_t26_branch path -- the per-member check fires before the second member is spawned (second-member headers: $_t26_second)" \
        test "$_t26_second" -eq 0
done

# -- Summary --------------------------------------------------------------------
test_summary
