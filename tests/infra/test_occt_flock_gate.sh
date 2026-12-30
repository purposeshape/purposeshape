#!/usr/bin/env bash
# run-all-bucket: pool
# Tests scripts/cargo-test-occt-gated.sh, the standalone OCCT N-slot flock runner
# (task 1992): its structure, serialization, lock-wait and post-lock timeouts,
# fd-9 non-inheritance, and slot-count knobs.
#
# verify does not invoke the wrapper: OCCT crates run in the nextest pool's `occt`
# test group (.config/nextest.toml; task 4451).
#
# verify's own wall rendering is tested in tests/infra/test_verify_timeout_knobs.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/occt_flock_gate_lib.sh" ] || { echo "ERROR: occt_flock_gate_lib.sh not found at $SCRIPT_DIR/occt_flock_gate_lib.sh"; exit 1; }
source "$SCRIPT_DIR/occt_flock_gate_lib.sh"

WRAPPER="$REPO_ROOT/scripts/cargo-test-occt-gated.sh"

echo "=== OCCT flock gate tests ==="

# -- Test 1: wrapper script exists ---------------------------------------------
echo ""
echo "--- Test 1: wrapper script exists ---"

assert "scripts/cargo-test-occt-gated.sh exists" \
    test -f "$WRAPPER"

# -- Test 2: wrapper script is executable --------------------------------------
echo ""
echo "--- Test 2: wrapper script is executable ---"

assert "scripts/cargo-test-occt-gated.sh is executable (mode +x)" \
    test -x "$WRAPPER"

# -- Test 3: shebang line ------------------------------------------------------
echo ""
echo "--- Test 3: wrapper has #!/usr/bin/env bash shebang ---"

assert "first line is '#!/usr/bin/env bash'" \
    bash -c "head -1 '$WRAPPER' | grep -qxF '#!/usr/bin/env bash'"

# -- Test 4: set -euo pipefail -------------------------------------------------
echo ""
echo "--- Test 4: wrapper sets strict error handling ---"

assert "wrapper contains 'set -euo pipefail'" \
    grep -q 'set -euo pipefail' "$WRAPPER"

# -- Test 6: default lock path -------------------------------------------------
echo ""
echo "--- Test 6: default lock path is user-scoped ---"

assert "default lock path is user-scoped via 'id -u'" \
    grep -q 'reify-occt-$(id -u)' "$WRAPPER"

# -- Test 7: argument forwarding -----------------------------------------------
echo ""
echo "--- Test 7: wrapper forwards arguments with \"\$@\" ---"

assert 'wrapper contains "$@" for argument forwarding' \
    grep -qF '"$@"' "$WRAPPER"


# -- Test 8: serialization (REIFY_OCCT_LOCK override) --------------------------
echo ""
echo "--- Test 8: wrapper serializes two concurrent invocations ---"

_LOCK_FILE="$(mktemp)"
_START_NS="$(date +%s%N)"

# Spawn two concurrent invocations each sleeping 0.4s.
# REIFY_OCCT_CONCURRENCY=1 pins N=1 (exclusive mode) so this test remains
# valid after step-7 flips the default from N=1 to auto-detect.
REIFY_OCCT_LOCK="$_LOCK_FILE" REIFY_OCCT_CONCURRENCY=1 "$WRAPPER" bash -c 'sleep 0.4' &
_PID1=$!
REIFY_OCCT_LOCK="$_LOCK_FILE" REIFY_OCCT_CONCURRENCY=1 "$WRAPPER" bash -c 'sleep 0.4' &
_PID2=$!
wait "$_PID1" "$_PID2"

_END_NS="$(date +%s%N)"
_ELAPSED_MS=$(( (_END_NS - _START_NS) / 1000000 ))

rm -f "$_LOCK_FILE" "${_LOCK_FILE}.slot-1"

# Parallel would finish in ~400ms; serialized takes >=700ms.
assert "two 0.4s sleep invocations run serially (elapsed >= 700ms, got ${_ELAPSED_MS}ms)" \
    test "$_ELAPSED_MS" -ge 700

# -- Test 9: exit-code propagation ----------------------------------------------
echo ""
echo "--- Test 9: wrapper propagates exit code of wrapped command ---"

_TMP_LOCK="$(mktemp)"
_EC=0
REIFY_OCCT_LOCK="$_TMP_LOCK" "$WRAPPER" bash -c 'exit 42' || _EC=$?
rm -f "$_TMP_LOCK"

assert "wrapper exit code is 42 (got $_EC)" \
    test "$_EC" -eq 42

# -- Test 14: bounded lock-wait exits non-zero with clear message ---------------
echo ""
echo "--- Test 14: REIFY_OCCT_LOCK_WAIT=1 fires within budget, exits non-zero with message ---"

_LOCK14="$(mktemp)"
_ERR14="$(mktemp)"

# Spawn a background holder that acquires slot-1 and holds it until THIS TEST
# releases it (task 6247).  The wrapper uses ${LOCK}.slot-1 (not $LOCK
# directly), so the holder must target the slot file to actually block it.
#
# The hold used to be a fixed `sleep 10`, which is a race in the OVERRUN
# direction: on a saturated host the wrapper's preamble plus retry cycle can
# outlast the hold, so the wrapper acquires the slot it was supposed to be
# blocked on and the test's premise silently disappears.  A test-released hold
# strictly CONTAINS the wrapper invocation however long it takes.
_HOLD14="$(mktemp -d)"
_HOLDER14="$(holder_spawn_gated "${_LOCK14}.slot-1" "$_HOLD14/ready" "$_HOLD14/release")"
# Causal flock-probe barrier (task 5258, PRD merge-gate-health W4b): block until
# the holder actually holds slot-1, instead of a fixed `sleep 0.2` grace that a
# saturated host can outrun (holder unscheduled ⇒ wrapper finds slot FREE ⇒
# acquires instantly ⇒ got 0 instead of the expected exit 75).  Wrapped in
# `assert` so a transient confirm-failure yields a clear FAIL naming the root
# cause instead of tripping `set -e` and aborting the whole suite.
assert "Test 14: background holder confirmed holding slot-1 (causal flock-probe barrier)" \
    holder_wait_until_held "${_LOCK14}.slot-1"

_START14="$(date +%s)"
_EXIT14=0
# REIFY_OCCT_CONCURRENCY=1 pins N=1 so the single holder on slot-1 blocks the wrapper.
# Backstop raised 5→15s: under load the legitimate exit-75 path can take >5s
# (loaded preamble + retry cycle); the old 5s backstop would trip → exit 124 →
# false RED on the exit==75 assert below.  The new 15s backstop gives headroom
# while still acting as a true anti-hang (a genuine hang produces exit≠75).
# (PRD docs/prds/infra-test-wallclock-deflake.md §2/T3 decision D4)
REIFY_OCCT_LOCK="$_LOCK14" REIFY_OCCT_CONCURRENCY=1 REIFY_OCCT_LOCK_WAIT=1 timeout 15 "$WRAPPER" true 2>"$_ERR14" || _EXIT14=$?
_END14="$(date +%s)"
_ELAPSED14=$(( _END14 - _START14 ))

holder_release "$_HOLD14/release" "$_HOLDER14" || true
rm -rf "$_HOLD14"

# Discriminators: exit==75 (EX_TEMPFAIL) and stderr pattern are the NON-VACUOUS
# proof that the deadline logic fired correctly.  The elapsed guard is a generous
# anti-hang only (outer 15s > guard 10s > normal ~1.5s; a true hang still trips
# exit≠75 via the 15s backstop).
assert "Test 14: wrapper exits 75 (EX_TEMPFAIL) when lock-wait limit exceeded (got $_EXIT14)" \
    test "$_EXIT14" -eq 75

assert "Test 14: wrapper exits within 10s (generous anti-hang guard; outer 15s backstop catches true hang) (elapsed=${_ELAPSED14}s)" \
    test "$_ELAPSED14" -le 10 # wallclock:allow — generous anti-hang: discriminated by exit==75 and stderr pattern, not elapsed magnitude

assert "Test 14: stderr mentions 'acquire' and lock-wait duration (1s)" \
    grep -qE 'acquire.*1s|1s.*acquire' "$_ERR14"

rm -f "$_LOCK14" "${_LOCK14}.slot-1" "$_ERR14"

# -- Test 15: post-lock timer fires N seconds AFTER lock acquisition, not after start ---
echo ""
echo "--- Test 15: REIFY_OCCT_TEST_TIMEOUT measured post-lock, not from wrapper start ---"

_LOCK15="$(mktemp)"

# Spawn a holder that holds slot-1 for 6 seconds.
# The wrapper uses ${LOCK}.slot-1 (not $LOCK directly), so the holder must
# target the slot file to actually block the wrapper.
# The causal flock-probe barrier below records _START15 at HOLDER-CONFIRMED
# time, so the `elapsed >= 4` assert measures (remaining_hold − confirm_latency
# + 1s command).  Hold bumped 4s→6s for margin: with a bounded confirm latency
# (≤~2s under load) remaining_hold is ≥4s ⇒ elapsed ≥5s ⇒ truncates to ≥4 with
# ≥1s margin; 6s < LOCK_WAIT(10s) leaves headroom so no spurious exit-75.
# NOT migrated to holder_spawn_gated (task 6247), unlike the Test 14 and Test 22
# holders: those must OUTLIVE the wrapper, whereas here the wrapper must outlive
# the HOLDER.  This test proves the internal timer starts after the lock is
# acquired, so the holder has to release itself mid-wait while the wrapper is
# still blocked.  The 6s is a test INPUT, not a synchronization grace, and a
# test-released hold cannot express it: the wrapper would block until LOCK_WAIT
# expired and exit 75 instead of 124.
( flock -x 9; sleep 6 ) 9>>"${_LOCK15}.slot-1" &
_HOLDER15=$!
# Causal flock-probe barrier (task 5258): block until the holder holds slot-1.
# Wrapped in `assert` so a transient confirm-failure cannot trip `set -e`.
assert "Test 15: background holder confirmed holding slot-1 (causal flock-probe barrier)" \
    holder_wait_until_held "${_LOCK15}.slot-1"

_START15="$(date +%s)"
_EXIT15=0
# Stderr captured (name distinct from test_lane_x_flock.sh's $_ERR15), mirroring
# Test 14's own $_ERR14 redirect just above. DEFENCE IN DEPTH: WAIT=10 vs a 6s
# holder normally acquires, but the note below records that under load the holder
# can extend past the deadline -- and on that path slot_acquire emits a column-0
# @@REIFY_SLOT_TIMEOUT@@ sentinel which, unredirected, would ride this file's
# output into the merge-gate verify log and make dark-factory classify the WHOLE
# verify as SEMAPHORE_TIMEOUT (task 6024 Section D). Nothing asserts on the
# captured bytes -- the redirect IS the fix.
_ERR15O="$(mktemp)"
# REIFY_OCCT_CONCURRENCY=1 pins N=1 so the single holder on slot-1 blocks the wrapper.
REIFY_OCCT_LOCK="$_LOCK15" REIFY_OCCT_CONCURRENCY=1 REIFY_OCCT_LOCK_WAIT=10 REIFY_OCCT_TEST_TIMEOUT=1 \
    "$WRAPPER" sleep 5 2>"$_ERR15O" || _EXIT15=$?
_END15="$(date +%s)"
_ELAPSED15=$(( _END15 - _START15 ))

kill "$_HOLDER15" 2>/dev/null || true
wait "$_HOLDER15" 2>/dev/null || true
rm -f "$_LOCK15" "${_LOCK15}.slot-1"

# Expected: lock acquired after ~4s, then `timeout 1 sleep 5` kills after 1s → rc=124
# elapsed ≈ 5s total.  Without internal timeout: sleep 5 runs fully → rc=0, elapsed ≈ 9s.
# Lower bound ≥ 4 proves the timer could not have started at wrapper launch (~1s).
# Upper bound ≤ 8 DROPPED: under load the 4s holder can extend beyond 8s before the
# wrapper acquires, making the upper bound a RED-flake.  exit==124 already
# discriminates a broken internal timeout (exit 0 or exit≠124 would be the RED).
# (PRD docs/prds/infra-test-wallclock-deflake.md §2/T3 decision D4)
assert "Test 15: wrapper exits 124 (internal timeout killed the command, got $_EXIT15)" \
    test "$_EXIT15" -eq 124

rm -f "$_ERR15O"

assert "Test 15: elapsed ≥ 4s — timer started post-lock, not at wrapper launch (elapsed=${_ELAPSED15}s)" \
    test "$_ELAPSED15" -ge 4

# -- Test 16: wrapper logs wait duration on lock acquisition -------------------
echo ""
echo "--- Test 16: wrapper emits INFO log line with 'acquired' and numeric duration on stderr ---"

_LOCK16="$(mktemp)"
_ERR16="$(mktemp)"

_EXIT16=0
REIFY_OCCT_LOCK="$_LOCK16" "$WRAPPER" true 2>"$_ERR16" >/dev/null || _EXIT16=$?

assert "Test 16: wrapper exits 0 (sanity check, got $_EXIT16)" \
    test "$_EXIT16" -eq 0

assert "Test 16: stderr contains log line with 'acquired', 'OCCT lock', and numeric duration (Ns)" \
    grep -qiE 'acquired.*OCCT.*lock.*[0-9]+s' "$_ERR16"

rm -f "$_LOCK16" "$_ERR16"

# -- Test 18: wrapper does not leak the lock fd into background daemons --------
# Regression test for the 2026-04-20 merge-queue wedge: sccache (spawned as a
# detached daemon by cargo via RUSTC_WRAPPER) inherited FD 9 and outlived
# cargo, pinning the flock forever.  The wrapper must run its child with FD 9
# closed so no descendant can leak the open file description.
echo ""
echo "--- Test 18: wrapper closes fd 9 on the child; daemons do not leak the lock ---"

_LOCK18="$(mktemp)"
_DAEMON_PID_FILE="$(mktemp)"
_EXIT18=0

# Run the wrapper on a command that forks a detached daemon that survives the
# wrapper's exit.  setsid + & + disown produces exactly the sccache-style
# inheritance pattern: the daemon's only link to the lock fd is inheritance
# from its parent, so a correctly-patched wrapper closes fd 9 before the
# child exec and the daemon starts life without fd 9.
# REIFY_OCCT_CONCURRENCY=1 pins N=1 so the slot file is ${_LOCK18}.slot-1.
REIFY_OCCT_LOCK="$_LOCK18" REIFY_OCCT_CONCURRENCY=1 "$WRAPPER" bash -c '
    setsid bash -c "sleep 30" </dev/null >/dev/null 2>&1 &
    echo $! > "'"$_DAEMON_PID_FILE"'"
    disown
    exit 0
' || _EXIT18=$?

_DAEMON_PID="$(cat "$_DAEMON_PID_FILE" 2>/dev/null || echo "")"

# The daemon must still be alive (otherwise the test is vacuous — we'd be
# verifying the lock is free because nothing inherited it at all).
assert "Test 18: daemon spawned inside wrapper is still alive after wrapper exits (pid=$_DAEMON_PID)" \
    bash -c "[ -n '$_DAEMON_PID' ] && kill -0 '$_DAEMON_PID' 2>/dev/null"

# After the wrapper returns, the slot file flock must be free: a non-blocking
# flock attempt on ${_LOCK18}.slot-1 must succeed immediately.  If fd 9 had
# leaked into the surviving daemon, this would fail (slot lock still held).
_LOCK_FREE18=1
( flock -n -x 9 || exit 1 ) 9>>"${_LOCK18}.slot-1" || _LOCK_FREE18=0

assert "Test 18: slot-1 lock released after wrapper exit despite surviving daemon (fd 9 not inherited)" \
    test "$_LOCK_FREE18" -eq 1

# Cleanup the surviving daemon.
if [ -n "$_DAEMON_PID" ]; then
    kill "$_DAEMON_PID" 2>/dev/null || true
fi
rm -f "$_LOCK18" "${_LOCK18}.slot-1" "$_DAEMON_PID_FILE"

assert "Test 18: wrapper exited 0 on successful spawn (got $_EXIT18)" \
    test "$_EXIT18" -eq 0

# -- Test 19: REIFY_OCCT_CONCURRENCY=2 runs two invocations in parallel ----------
# R-technique (PRD docs/prds/infra-test-wallclock-deflake.md §2/T3): causal
# event-log proof that ≥2 slots were held simultaneously.  Replaces the vacuous
# <2000ms wall-clock ceiling (fully-serial N=1 also finishes <2000ms, so it
# could not distinguish parallel from serial — the assertion's own comment
# admitted this; see occt_flock_gate_lib.sh COVERAGE GAP note).
#
# Spawn-skew mitigation: touch-file barrier (each wrapper touches ready-$$ after
# ACQUIRE; test waits for BOTH ready files before touching go).  This guarantees
# concurrent holding regardless of spawn timing.  Under an N→1 regression only
# 1 ready file appears; bounded wait elapses; go is touched; both run serially →
# event log A/R/A/R → max=1 → clean RED (no infinite hang).
echo ""
echo "--- Test 19: REIFY_OCCT_CONCURRENCY=2 allows two concurrent invocations to run in parallel ---"

_LOCK19="$(mktemp)"
_LOG19="$(mktemp)"
_BARRIER19="$(mktemp -d)"

# Each wrapper: acquire slot → emit ACQUIRE to log → run occt_hold_until_go
# (touch ready-$$, hold until the test touches `go`) → exit → emit RELEASE to
# log.  The payload is THE shared one in occt_flock_gate_lib.sh, reached through
# OCCT_BARRIER_DIR, so its budget and this test's barrier budget scale together.
REIFY_OCCT_LOCK="$_LOCK19" REIFY_OCCT_CONCURRENCY=2 \
    REIFY_SLOT_EVENT_LOG="$_LOG19" \
    OCCT_BARRIER_DIR="$_BARRIER19" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID19A=$!
REIFY_OCCT_LOCK="$_LOCK19" REIFY_OCCT_CONCURRENCY=2 \
    REIFY_SLOT_EVENT_LOG="$_LOG19" \
    OCCT_BARRIER_DIR="$_BARRIER19" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID19B=$!

# Wait for BOTH ready files — proves both ACQUIREd concurrently.  Under an N→1
# regression only 1 ready file appears; the bounded wait elapses, `go` is
# touched, and the two run serially → max=1 → clean RED, never a hang.
# This was a fourth hand-rolled copy of occt_wait_for_ready_count, and the only
# one whose budget was NOT load-scaled.
occt_wait_for_ready_count "$_BARRIER19" 2 || true
touch "$_BARRIER19/go"
wait "$_PID19A" "$_PID19B"

_MAX19="$(holder_max_concurrent "$_LOG19")"
rm -rf "$_BARRIER19"
rm -f "$_LOCK19" "${_LOCK19}.slot-1" "${_LOCK19}.slot-2" "$_LOG19"

assert "Test 19: ≥2 slots held simultaneously with N=2 (causal R-proof; max_concurrent=${_MAX19})" \
    test "$_MAX19" -ge 2

# -- Test 20: N=2, three concurrent invocations serializes the third ----------
# With only 2 slots, a third concurrent wrapper invocation must wait until one
# slot is released.  This validates that the acquire-loop bounds N strictly
# (not ">=N" slots).
#
# HOW IT IS PROVED (task 6247, PRD infra-test-wallclock-deflake.md D1): by
# reading the slot event log, not the clock.  The retired form asserted total
# wall-clock inside [700,5000]ms, a ceiling ratcheted 1200->2000->5000 and still
# observed at 5791ms, which also could not see the very regression it was aimed
# at — three FULLY SERIAL invocations land ~1200ms, inside the band.
#
# BARRIER SHAPE — deliberately TWO ready files, not three.  Each payload touches
# ready-$$ once it holds a slot, then waits for `go`.  With 2 slots the third
# invocation cannot enter its critical section until one of the first two exits,
# so waiting for all three would deadlock.  Waiting for exactly two, then
# touching `go`, MAKES the two-way contention happen rather than hoping for it:
# the first two are pinned holding until the test says otherwise, the third then
# acquires, finds `go` already present and exits.  Max concurrency is therefore
# exactly 2, with 3 ACQUIRE and 3 RELEASE events.
#
# Under an N->1 regression only one ready file ever appears; the bounded wait
# elapses, `go` is touched, all three run serially, max concurrency is 1 and the
# assertion goes cleanly RED — a clean RED, never a hang.
echo ""
echo "--- Test 20: REIFY_OCCT_CONCURRENCY=2 serializes the 3rd invocation when both slots are busy ---"

_LOCK20="$(mktemp)"
_LOG20="$(mktemp)"
_BARRIER20="$(mktemp -d)"

# Three concurrent invocations, each pinned holding its slot until `go` appears.
REIFY_OCCT_LOCK="$_LOCK20" REIFY_OCCT_CONCURRENCY=2 REIFY_SLOT_EVENT_LOG="$_LOG20" \
    OCCT_BARRIER_DIR="$_BARRIER20" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID20A=$!
REIFY_OCCT_LOCK="$_LOCK20" REIFY_OCCT_CONCURRENCY=2 REIFY_SLOT_EVENT_LOG="$_LOG20" \
    OCCT_BARRIER_DIR="$_BARRIER20" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID20B=$!
REIFY_OCCT_LOCK="$_LOCK20" REIFY_OCCT_CONCURRENCY=2 REIFY_SLOT_EVENT_LOG="$_LOG20" \
    OCCT_BARRIER_DIR="$_BARRIER20" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID20C=$!

occt_wait_for_ready_count "$_BARRIER20" 2 || true
touch "$_BARRIER20/go"
wait "$_PID20A" "$_PID20B" "$_PID20C"

rm -rf "$_BARRIER20"
rm -f "$_LOCK20" "${_LOCK20}.slot-1" "${_LOCK20}.slot-2"

# CAUSAL serialization proof (task 6247, PRD infra-test-wallclock-deflake.md
# D1/T3), read off the slot event log instead of the clock: exactly 2 of the
# three invocations may hold a slot at any instant. An N->1 over-serialization
# regression gives 1 and a lost cap gives 3, both of which the retired
# millisecond band accepted.
_ACQ20="$(grep -c ' ACQUIRE ' "$_LOG20" 2>/dev/null || true)"
_REL20="$(grep -c ' RELEASE' "$_LOG20" 2>/dev/null || true)"
assert "Test 20: exactly 2 slots held at once across the three N=2 invocations (causal proof)" \
    occt_serial3_n2_serialized "$_LOG20"
# NON-VACUITY CONTROL: a bypassed or DISABLEd wrapper records no events at all,
# and an empty log must not read as success. Counted facts, not magnitudes.
assert "Test 20: the event log records 3 ACQUIRE events (got ${_ACQ20}) — no invocation was bypassed" \
    test "$_ACQ20" -eq 3
assert "Test 20: the event log records 3 RELEASE events (got ${_REL20}) — every slot was given back" \
    test "$_REL20" -eq 3
rm -f "$_LOG20"

# -- Test 21: REIFY_OCCT_MAX_CONCURRENCY sets N when CONCURRENCY is unset ------
# With REIFY_OCCT_CONCURRENCY unset, N falls back to REIFY_OCCT_MAX_CONCURRENCY.
# Sub-test A: two concurrent wrappers → R-proof ≥2 slots simultaneously held
#   (causal event-log, same technique as Test 19; replaces vacuous <2000ms ceiling).
# Sub-test B: three concurrent wrappers → third serialized (causal event-log
#   proof, max concurrency exactly 2; shared with Test 20 via
#   occt_flock_gate_lib.sh, task 6247).
#
# Historical note: a prior implementation auto-detected N as
# clamp(nproc - load_1m_int, 1, MAX_CAP) and was retired (esc-4000-39, 2026-05-28)
# because the load-based reduction created positive-feedback collapse to N=1
# under concurrent worktree load.  The MAX_CONCURRENCY env var is now N itself
# when CONCURRENCY is unset.
echo ""
echo "--- Test 21: REIFY_OCCT_MAX_CONCURRENCY=2 sets N=2 — 2 parallel, 3rd serialized ---"

_LOCK21A="$(mktemp)"
_LOG21A="$(mktemp)"
_BARRIER21A="$(mktemp -d)"
_LOCK21B="$(mktemp)"
_LOG21B="$(mktemp)"

# Sub-test A: 2 invocations with MAX_CONCURRENCY=2 → R-proof ≥2 slots simultaneously.
# Barrier: each wrapper touches ready-$$ after ACQUIRE, waits bounded for go signal.
# Test waits for both ready files (proves concurrent holding) then touches go.
REIFY_OCCT_MAX_CONCURRENCY=2 REIFY_OCCT_LOCK="$_LOCK21A" \
    REIFY_SLOT_EVENT_LOG="$_LOG21A" \
    OCCT_BARRIER_DIR="$_BARRIER21A" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID21A1=$!
REIFY_OCCT_MAX_CONCURRENCY=2 REIFY_OCCT_LOCK="$_LOCK21A" \
    REIFY_SLOT_EVENT_LOG="$_LOG21A" \
    OCCT_BARRIER_DIR="$_BARRIER21A" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID21A2=$!
occt_wait_for_ready_count "$_BARRIER21A" 2 || true
touch "$_BARRIER21A/go"
wait "$_PID21A1" "$_PID21A2"
_MAX21A="$(holder_max_concurrent "$_LOG21A")"
rm -rf "$_BARRIER21A"
rm -f "$_LOCK21A" "${_LOCK21A}.slot-1" "${_LOCK21A}.slot-2" "$_LOG21A"

# Sub-test B: 3 invocations with MAX_CONCURRENCY=2 → the third must wait.
# Same causal proof and same two-ready-file barrier as Test 20 (see the note
# there for why exactly two, and why the millisecond band was retired).
_BARRIER21B="$(mktemp -d)"
REIFY_OCCT_MAX_CONCURRENCY=2 REIFY_OCCT_LOCK="$_LOCK21B" \
    REIFY_SLOT_EVENT_LOG="$_LOG21B" \
    OCCT_BARRIER_DIR="$_BARRIER21B" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID21B1=$!
REIFY_OCCT_MAX_CONCURRENCY=2 REIFY_OCCT_LOCK="$_LOCK21B" \
    REIFY_SLOT_EVENT_LOG="$_LOG21B" \
    OCCT_BARRIER_DIR="$_BARRIER21B" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID21B2=$!
REIFY_OCCT_MAX_CONCURRENCY=2 REIFY_OCCT_LOCK="$_LOCK21B" \
    REIFY_SLOT_EVENT_LOG="$_LOG21B" \
    OCCT_BARRIER_DIR="$_BARRIER21B" "$WRAPPER" bash -c 'occt_hold_until_go' &
_PID21B3=$!

occt_wait_for_ready_count "$_BARRIER21B" 2 || true
touch "$_BARRIER21B/go"
wait "$_PID21B1" "$_PID21B2" "$_PID21B3"
rm -rf "$_BARRIER21B"
rm -f "$_LOCK21B" "${_LOCK21B}.slot-1" "${_LOCK21B}.slot-2"

assert "Test 21A: ≥2 slots held simultaneously with MAX_CONCURRENCY=2 (causal R-proof; max_concurrent=${_MAX21A})" \
    test "$_MAX21A" -ge 2

# CAUSAL serialization proof — the exact twin of Test 20's, on the
# MAX_CONCURRENCY path.
_ACQ21B="$(grep -c ' ACQUIRE ' "$_LOG21B" 2>/dev/null || true)"
_REL21B="$(grep -c ' RELEASE' "$_LOG21B" 2>/dev/null || true)"
assert "Test 21B: exactly 2 slots held at once across the three MAX_CONCURRENCY=2 invocations (causal proof)" \
    occt_serial3_n2_serialized "$_LOG21B"
assert "Test 21B: the event log records 3 ACQUIRE events (got ${_ACQ21B}) — no invocation was bypassed" \
    test "$_ACQ21B" -eq 3
assert "Test 21B: the event log records 3 RELEASE events (got ${_REL21B}) — every slot was given back" \
    test "$_REL21B" -eq 3
rm -f "$_LOG21B"

# -- Test 22: LOCK_WAIT bound fires when ALL N slots are externally held ------
# Mirrors Test 14's pattern but with N=2 (full contention across all slots).
# Spawn two background flock holders each pinning one slot file for 10s;
# invoke wrapper with REIFY_OCCT_CONCURRENCY=2 and REIFY_OCCT_LOCK_WAIT=1.
# The wrapper must exit 75 (EX_TEMPFAIL) within <= 5s (1s wait + one 0.5s
# retry cycle, plus slack for integer-second `date +%s` truncation and
# verify-pipeline load), confirming the deadline is checked after ALL N
# slots fail on a given pass — not only after a single slot fails.
echo ""
echo "--- Test 22: LOCK_WAIT fires within budget when ALL N=2 slots are externally held ---"

_LOCK22="$(mktemp)"
_ERR22="$(mktemp)"

# Spawn two background holders, one per slot, each holding until THIS TEST
# releases it (task 6247 — see the Test 14 note for why a fixed hold is a race
# the wrapper can win on a saturated host).
_HOLD22="$(mktemp -d)"
_HOLDER22A="$(holder_spawn_gated "${_LOCK22}.slot-1" "$_HOLD22/ready-a" "$_HOLD22/release")"
_HOLDER22B="$(holder_spawn_gated "${_LOCK22}.slot-2" "$_HOLD22/ready-b" "$_HOLD22/release")"
# Causal flock-probe barrier (task 5258, PRD merge-gate-health W4b): block until
# BOTH holders hold their slots, instead of a fixed `sleep 0.2` grace a saturated
# host can outrun.  Two calls reuse the single-slot helper (one per slot); each
# is wrapped in `assert` so a transient confirm-failure cannot trip `set -e`.
assert "Test 22: background holder confirmed holding slot-1 (causal flock-probe barrier)" \
    holder_wait_until_held "${_LOCK22}.slot-1"
assert "Test 22: background holder confirmed holding slot-2 (causal flock-probe barrier)" \
    holder_wait_until_held "${_LOCK22}.slot-2"

_START22="$(date +%s)"
_EXIT22=0
# Backstop raised 5→15s (same rationale as Test 14 twin): under load the preamble
# + retry cycle can push the legitimate exit-75 past the old 5s backstop → false RED.
# Discriminators remain exit==75 and stderr pattern; the elapsed guard is generous
# anti-hang only (outer 15s > guard 10s > normal ~1.5s).
# (PRD docs/prds/infra-test-wallclock-deflake.md §2/T3 decision D4)
REIFY_OCCT_LOCK="$_LOCK22" REIFY_OCCT_CONCURRENCY=2 REIFY_OCCT_LOCK_WAIT=1 \
    timeout 15 "$WRAPPER" true 2>"$_ERR22" || _EXIT22=$?
_END22="$(date +%s)"
_ELAPSED22=$(( _END22 - _START22 ))

holder_release "$_HOLD22/release" "$_HOLDER22A" || true
holder_release "$_HOLD22/release" "$_HOLDER22B" || true
rm -rf "$_HOLD22"

assert "Test 22: wrapper exits 75 when all N=2 slots held and LOCK_WAIT=1 (got $_EXIT22)" \
    test "$_EXIT22" -eq 75

assert "Test 22: wrapper exits within 10s (generous anti-hang; outer 15s backstop catches true hang) (elapsed=${_ELAPSED22}s)" \
    test "$_ELAPSED22" -le 10 # wallclock:allow — generous anti-hang: discriminated by exit==75 and stderr pattern, not elapsed magnitude

assert "Test 22: stderr mentions acquire and lock-wait duration (1s)" \
    grep -qE 'acquire.*1s|1s.*acquire' "$_ERR22"

rm -f "$_LOCK22" "${_LOCK22}.slot-1" "${_LOCK22}.slot-2" "$_ERR22"

# -- Test 23: FD-non-leak invariant with N>1 -----------------------------------
# Multi-slot generalization of Test 18 (which tests N=1 / slot-1 only after
# step-6's migration).  Run two concurrent wrapper invocations under
# REIFY_OCCT_CONCURRENCY=2 so they each acquire a different slot file
# (slot-1 and slot-2).  Each wrapper spawns a detached daemon.
# After both wrappers exit, BOTH slot-1 AND slot-2 must be flock-acquirable,
# confirming that neither surviving daemon inherited the slot FD from its
# respective wrapper invocation.  The 9<&- redirection closes FD 9 before
# the child exec, so no descendant process can hold the slot open.
echo ""
echo "--- Test 23: N=2 wrappers close fd 9 on child; daemons do not leak either slot ---"

_LOCK23="$(mktemp)"
_DAEMON_PID_FILE23A="$(mktemp)"
_DAEMON_PID_FILE23B="$(mktemp)"
_EXIT23A=0
_EXIT23B=0

# Spawn both wrappers concurrently so they acquire different slots
# (slot-1 and slot-2 respectively).
REIFY_OCCT_LOCK="$_LOCK23" REIFY_OCCT_CONCURRENCY=2 "$WRAPPER" bash -c '
    setsid bash -c "sleep 30" </dev/null >/dev/null 2>&1 &
    echo $! > "'"$_DAEMON_PID_FILE23A"'"
    disown
    exit 0
' &
_W23A=$!
REIFY_OCCT_LOCK="$_LOCK23" REIFY_OCCT_CONCURRENCY=2 "$WRAPPER" bash -c '
    setsid bash -c "sleep 30" </dev/null >/dev/null 2>&1 &
    echo $! > "'"$_DAEMON_PID_FILE23B"'"
    disown
    exit 0
' &
_W23B=$!
wait "$_W23A" || _EXIT23A=$?
wait "$_W23B" || _EXIT23B=$?

_DAEMON23A="$(cat "$_DAEMON_PID_FILE23A" 2>/dev/null || echo "")"
_DAEMON23B="$(cat "$_DAEMON_PID_FILE23B" 2>/dev/null || echo "")"

# Both daemons must still be alive (otherwise the test is vacuous — no
# inherited FD to worry about).
assert "Test 23: daemon A spawned inside wrapper A is still alive (pid=$_DAEMON23A)" \
    bash -c "[ -n '$_DAEMON23A' ] && kill -0 '$_DAEMON23A' 2>/dev/null"

assert "Test 23: daemon B spawned inside wrapper B is still alive (pid=$_DAEMON23B)" \
    bash -c "[ -n '$_DAEMON23B' ] && kill -0 '$_DAEMON23B' 2>/dev/null"

# Both slot files must be flock-acquirable: surviving daemons must not have
# inherited FD 9 from either wrapper invocation.
_LOCK_FREE23A=1
( flock -n -x 9 || exit 1 ) 9>>"${_LOCK23}.slot-1" || _LOCK_FREE23A=0

_LOCK_FREE23B=1
( flock -n -x 9 || exit 1 ) 9>>"${_LOCK23}.slot-2" || _LOCK_FREE23B=0

assert "Test 23: slot-1 lock released after wrapper A exit (fd 9 not inherited by daemon A)" \
    test "$_LOCK_FREE23A" -eq 1

assert "Test 23: slot-2 lock released after wrapper B exit (fd 9 not inherited by daemon B)" \
    test "$_LOCK_FREE23B" -eq 1

# Both wrappers must have exited 0.
assert "Test 23: wrapper A exited 0 (got $_EXIT23A)" \
    test "$_EXIT23A" -eq 0

assert "Test 23: wrapper B exited 0 (got $_EXIT23B)" \
    test "$_EXIT23B" -eq 0

# Cleanup surviving daemons.
[ -n "$_DAEMON23A" ] && kill "$_DAEMON23A" 2>/dev/null || true
[ -n "$_DAEMON23B" ] && kill "$_DAEMON23B" 2>/dev/null || true
rm -f "$_LOCK23" "${_LOCK23}.slot-1" "${_LOCK23}.slot-2" \
    "$_DAEMON_PID_FILE23A" "$_DAEMON_PID_FILE23B"

test_summary
