#!/usr/bin/env bash
# run-all-bucket: pool
# Tests for scripts/jobserver-balancer.py — the dual-FIFO custodian daemon
# introduced in task 4515 (jobserver balancer α).
#
# Behavioural tests run HERMETICALLY: mktemp FIFOs + env overrides + a
# backgrounded daemon process this file starts and kills on EXIT.  The live
# /tmp/reify-jobserver-{merge,task} paths and systemctl are NEVER touched.
#
# Unit oracle: test_jobserver_balancer_units.py; setup-dev.sh checks: test_setup_dev_jobserver_units.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

BALANCER="$REPO_ROOT/scripts/jobserver-balancer.py"

# ──────────────────────────────────────────────────────────────────────────────
# Shared fixture state (populated by start_balancer, cleared by cleanup trap)
# ──────────────────────────────────────────────────────────────────────────────
_BALANCER_PID=""
_MERGE_FIFO=""
_TASK_FIFO=""
_FIXTURE_TOKENS=""
_PSI_FIXTURE=""
_HELD_BACK_FIXTURE=""
_BALANCER_HELD_BACK_FILE=""
_BALANCER_STDERR=""
_OWN_SLICE_WORKDIR=""

# ──────────────────────────────────────────────────────────────────────────────
# fionread <fifo>
#   Non-destructive FIONREAD token count for a FIFO path.
#   Prints the number of bytes readable (buffered tokens).
#   Prints -1 if the path does not exist or cannot be opened.
#   Reuses the python3 fcntl/termios.FIONREAD idiom from jobserver-canary.sh:22-31.
# ──────────────────────────────────────────────────────────────────────────────
fionread() {
    local path="$1"
    python3 - "$path" <<'PY'
import fcntl, termios, os, struct, sys
try:
    fd = os.open(sys.argv[1], os.O_RDONLY | os.O_NONBLOCK)
except OSError:
    print(-1); raise SystemExit
try:
    print(struct.unpack('i', fcntl.ioctl(fd, termios.FIONREAD, struct.pack('i', 0)))[0])
finally:
    os.close(fd)
PY
}

# ──────────────────────────────────────────────────────────────────────────────
# fionread_pair <fifo1> <fifo2>
#   Read FIONREAD for TWO FIFOs in a SINGLE python3 process.
#   Both reads happen within microseconds of each other, preventing the race
#   where a daemon transfer fires between two separate fionread() shell calls
#   (each of which spawns a ~30ms python3 subprocess).
#   Prints two space-separated integers: "merge_count task_count".
#   Prints "-1 -1" if either path is unavailable.
# ──────────────────────────────────────────────────────────────────────────────
fionread_pair() {
    local merge_path="$1"
    local task_path="$2"
    python3 - "$merge_path" "$task_path" <<'PY'
import fcntl, termios, os, struct, sys

def fr(path):
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        n = struct.unpack('i', fcntl.ioctl(fd, termios.FIONREAD, struct.pack('i', 0)))[0]
        os.close(fd)
        return n
    except OSError:
        return -1

m = fr(sys.argv[1])
t = fr(sys.argv[2])
print(m, t)
PY
}

# ──────────────────────────────────────────────────────────────────────────────
# write_psi_fixture <path> <avg10>
#   Write a kernel-format /proc/pressure/cpu fixture file so the daemon reads
#   a deterministic pressure value during tests.
#   Format (matches kernel layout):
#     some avg10=<avg10> avg60=0.00 avg300=0.00 total=0
#     full avg10=0.00 avg60=0.00 avg300=0.00 total=0
# ──────────────────────────────────────────────────────────────────────────────
write_psi_fixture() {
    local path="$1"
    local avg10="$2"
    printf 'some avg10=%s avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' \
        "$avg10" > "$path"
}

# ──────────────────────────────────────────────────────────────────────────────
# read_held_back_file <path>
#   Read the held-back state file (cat → int, default 0 on error/absence).
#   Handles: absent file → 0; garbage content → 0; valid integer → value.
# ──────────────────────────────────────────────────────────────────────────────
read_held_back_file() {
    local path="$1"
    local val
    val="$(cat "$path" 2>/dev/null || true)"
    case "$val" in
        ''|*[!0-9]*) echo 0 ;;
        *) echo "$val" ;;
    esac
}

# poll_until <seconds> <cmd...>
#   Re-run <cmd> every 50 ms until it succeeds (return 0) or <seconds> pass
#   (return 1).
poll_until() {
    local secs="$1"
    shift
    local t0
    t0=$(date +%s)
    until "$@"; do
        [ $(( $(date +%s) - t0 )) -ge "$secs" ] && return 1
        sleep 0.05
    done
}

# ε for every daemon start_balancer launches; Blocks 11 and 16 settle against it.
_JB_EPSILON=1

# Read size in bytes of start_batch_consumer: the most tokens it takes.
_JB_CONSUMER_BATCH=64

# ──────────────────────────────────────────────────────────────────────────────
# start_balancer <tokens> <poll_interval_seconds> [psi_fixture_path]
#   Launch the balancer daemon in the background against mktemp FIFOs.
#   Populates _BALANCER_PID, _MERGE_FIFO, _TASK_FIFO, _FIXTURE_TOKENS,
#   _BALANCER_HELD_BACK_FILE and _BALANCER_STDERR (the daemon's stderr).
#   NEVER uses the live /tmp/reify-jobserver-* paths or systemctl.
#
#   The held-back file (and the daemon's <held-back>.psi-path beside it) is
#   the caller's exported REIFY_JOBSERVER_HELD_BACK_FILE when set (Block 16),
#   else a mktemp path this harness owns and cleans up.
#
#   psi_fixture_path (optional): path to a PSI fixture file to inject via
#     REIFY_JOBSERVER_PSI_PROC_PATH.  When ABSENT, a low-pressure fixture
#     (avg10=0.00) is created automatically and stored in _PSI_FIXTURE so
#     existing Blocks 4/11 stay pure-C4 regardless of real host CPU pressure
#     (prevents flake once step-8 wires PSI-reading into the daemon).
#     When PRESENT, the caller owns the fixture file lifecycle.
# ──────────────────────────────────────────────────────────────────────────────
start_balancer() {
    local tokens="${1:-4}"
    local poll="${2:-0.05}"
    local psi_fixture_arg="${3:-}"

    _MERGE_FIFO="$(mktemp -u /tmp/test-balancer-merge-XXXXXX)"
    _TASK_FIFO="$(mktemp -u /tmp/test-balancer-task-XXXXXX)"
    _FIXTURE_TOKENS="$tokens"

    # PSI fixture: auto-create low-pressure fixture if caller didn't supply one.
    # The env var is ignored by the current daemon (before step-2 implements
    # read_pressure), so Blocks 4/11 pass unchanged; once step-8 wires real PSI
    # reading, the fixture keeps them deterministically at avg10=0.00 → no hold.
    local psi_proc_path
    if [ -n "$psi_fixture_arg" ]; then
        psi_proc_path="$psi_fixture_arg"
        # Caller owns this file; do NOT track in _PSI_FIXTURE for cleanup.
    else
        _PSI_FIXTURE="$(mktemp /tmp/test-balancer-psi-XXXXXX)"
        write_psi_fixture "$_PSI_FIXTURE" "0.00"
        psi_proc_path="$_PSI_FIXTURE"
    fi

    _BALANCER_HELD_BACK_FILE="${REIFY_JOBSERVER_HELD_BACK_FILE:-}"
    if [ -z "$_BALANCER_HELD_BACK_FILE" ]; then
        _HELD_BACK_FIXTURE="$(mktemp /tmp/test-balancer-held-back-XXXXXX)"
        _BALANCER_HELD_BACK_FILE="$_HELD_BACK_FIXTURE"
    fi
    _BALANCER_STDERR="$(mktemp /tmp/test-balancer-stderr-XXXXXX)"

    REIFY_JOBSERVER_MERGE_FIFO="$_MERGE_FIFO" \
    REIFY_JOBSERVER_TASK_FIFO="$_TASK_FIFO" \
    REIFY_JOBSERVER_TOKENS="$tokens" \
    REIFY_JOBSERVER_POLL_INTERVAL="$poll" \
    REIFY_JOBSERVER_EPSILON="$_JB_EPSILON" \
    REIFY_JOBSERVER_PSI_PROC_PATH="$psi_proc_path" \
    REIFY_JOBSERVER_HELD_BACK_FILE="$_BALANCER_HELD_BACK_FILE" \
        python3 "$BALANCER" 2>"$_BALANCER_STDERR" &
    _BALANCER_PID=$!
}

# ──────────────────────────────────────────────────────────────────────────────
# wait_for_seed [timeout_seconds]
#   Poll until FIONREAD(merge) + FIONREAD(task) == _FIXTURE_TOKENS or timeout.
#   Returns 0 on success, 1 on timeout.
# ──────────────────────────────────────────────────────────────────────────────
wait_for_seed() {
    local timeout="${1:-5}"
    local deadline=$(( $(date +%s) + timeout ))
    while true; do
        local m t
        m="$(fionread "$_MERGE_FIFO" 2>/dev/null || echo -1)"
        t="$(fionread "$_TASK_FIFO"  2>/dev/null || echo -1)"
        if [ "$m" -ge 0 ] && [ "$t" -ge 0 ]; then
            local total=$(( m + t ))
            if [ "$total" -eq "$_FIXTURE_TOKENS" ]; then
                return 0
            fi
        fi
        if [ "$(date +%s)" -ge "$deadline" ]; then
            return 1
        fi
        sleep 0.05
    done
}

# ──────────────────────────────────────────────────────────────────────────────
# start_batch_consumer <fifo> <held_file> <wait_seconds>
#   Launch a backgrounded consumer that takes tokens from <fifo> and keeps them
#   (never writes back), simulating rustc holding jobserver tokens.  Makes one
#   non-blocking read of up to _JB_CONSUMER_BATCH bytes, retrying only while it
#   has read nothing, for at most <wait_seconds>; a donation the daemon makes in
#   response stays in the FIFO.  Writes the held byte count to <held_file>, then
#   holds for 30 s.  The caller collects the pid with $! straight after.
# ──────────────────────────────────────────────────────────────────────────────
start_batch_consumer() {
    python3 - "$1" "$2" "$3" "$_JB_CONSUMER_BATCH" <<'PY' &
import os, time, sys
path, count_file = sys.argv[1], sys.argv[2]
wait_seconds, batch = float(sys.argv[3]), int(sys.argv[4])
held = 0
fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
deadline = time.monotonic() + wait_seconds
while time.monotonic() < deadline:
    try:
        data = os.read(fd, batch)
    except BlockingIOError:
        data = b''
    if data:
        held = len(data)
        break
    time.sleep(0.01)
os.close(fd)
with open(count_file, 'w') as f:
    f.write(str(held))
time.sleep(30)
PY
}

# ──────────────────────────────────────────────────────────────────────────────
# _cleanup_balancer
#   Kill the background daemon (if running) and remove temp FIFOs.
#   Called by the EXIT trap so every test path is leak-free.
# ──────────────────────────────────────────────────────────────────────────────
_cleanup_balancer() {
    if [ -n "$_BALANCER_PID" ] && kill -0 "$_BALANCER_PID" 2>/dev/null; then
        kill "$_BALANCER_PID" 2>/dev/null || true
        wait "$_BALANCER_PID" 2>/dev/null || true
    fi
    _BALANCER_PID=""
    [ -n "$_MERGE_FIFO"  ] && rm -f "$_MERGE_FIFO" "${_MERGE_FIFO}.owner" || true
    [ -n "$_TASK_FIFO"   ] && rm -f "$_TASK_FIFO" "${_TASK_FIFO}.owner"   || true
    [ -n "$_PSI_FIXTURE" ] && rm -f "$_PSI_FIXTURE" || true
    [ -n "$_BALANCER_HELD_BACK_FILE" ] \
        && rm -f "${_BALANCER_HELD_BACK_FILE}.psi-path" "${_BALANCER_HELD_BACK_FILE}.psi-path.tmp" \
        || true
    [ -n "$_HELD_BACK_FIXTURE" ] && rm -f "$_HELD_BACK_FIXTURE" "${_HELD_BACK_FIXTURE}.tmp" || true
    [ -n "$_BALANCER_STDERR" ] && rm -f "$_BALANCER_STDERR" || true
    _MERGE_FIFO=""
    _TASK_FIFO=""
    _PSI_FIXTURE=""
    _HELD_BACK_FIXTURE=""
    _BALANCER_HELD_BACK_FILE=""
    _BALANCER_STDERR=""
}

_on_exit() {
    _cleanup_balancer
    [ -n "$_OWN_SLICE_WORKDIR" ] && rm -rf "$_OWN_SLICE_WORKDIR" || true
}

trap _on_exit EXIT

echo "=== jobserver-balancer.py tests ==="

# ──────────────────────────────────────────────────────────────────────────────
# Block 1: script contract (test-1)
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 1: script contract ---"

assert "scripts/jobserver-balancer.py exists" \
    test -f "$BALANCER"

assert "scripts/jobserver-balancer.py is executable" \
    test -x "$BALANCER"

assert "first line is '#!/usr/bin/env python3'" \
    bash -c "head -1 '$BALANCER' | grep -qxF '#!/usr/bin/env python3'"

# ──────────────────────────────────────────────────────────────────────────────
# Block 2: dual-FIFO seeding + conservation (C1) + custodian (C5) (test-2)
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 2: dual-FIFO seeding + C1 conservation + C5 custodian ---"

_cleanup_balancer   # ensure clean state from any prior run

start_balancer 4 0.05
_B2_SEEDED=0

if wait_for_seed 10; then
    _B2_SEEDED=1
fi

assert "merge FIFO exists as a named pipe" \
    test -p "$_MERGE_FIFO"

assert "task FIFO exists as a named pipe" \
    test -p "$_TASK_FIFO"

assert "daemon seeded both FIFOs within timeout" \
    test "$_B2_SEEDED" -eq 1

# Read token counts from the two pools
_b2_m=$(fionread "$_MERGE_FIFO")
_b2_t=$(fionread "$_TASK_FIFO")

assert "FIONREAD(merge) + FIONREAD(task) == TOKENS immediately after seed" \
    test $(( _b2_m + _b2_t )) -eq "$_FIXTURE_TOKENS"

assert "daemon process is still alive (C5 custodian holds FDs)" \
    kill -0 "$_BALANCER_PID"

# Brief pause (a few poll intervals) then check token conservation again
sleep 0.3

_b2_m2=$(fionread "$_MERGE_FIFO")
_b2_t2=$(fionread "$_TASK_FIFO")

assert "sum still == TOKENS after a few poll intervals (buffered tokens persist)" \
    test $(( _b2_m2 + _b2_t2 )) -eq "$_FIXTURE_TOKENS"

_cleanup_balancer

# ──────────────────────────────────────────────────────────────────────────────
# Block 3: baseline split merge-favored + non-starving (test-3)
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 3: merge-favored baseline split (merge > task, task >= 1) ---"

_cleanup_balancer   # ensure clean state

# Use TOKENS=4 so a strict merge>task inequality is well-defined (3 vs 1)
start_balancer 4 0.05
wait_for_seed 10 || true

_b3_m=$(fionread "$_MERGE_FIFO")
_b3_t=$(fionread "$_TASK_FIFO")

assert "merge pool > task pool (merge-favored baseline)" \
    test "$_b3_m" -gt "$_b3_t"

assert "task pool >= 1 (non-starving — prevents donate-idle thrash)" \
    test "$_b3_t" -ge 1

assert "merge + task == TOKENS (C1 still conserved)" \
    test $(( _b3_m + _b3_t )) -eq "$_FIXTURE_TOKENS"

_cleanup_balancer

# ──────────────────────────────────────────────────────────────────────────────
# Block 4a: consumer fixture takes one batch (no daemon)
#   Offers the consumer twice its read size and asserts it takes one batch and
#   leaves the rest in the FIFO.  A consumer that reads on after its first
#   batch would soak a donation the daemon makes in response to it.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 4a: consumer fixture takes one batch (no daemon) ---"

_b4a_fifo="$(mktemp -u /tmp/test-balancer-batch-XXXXXX)"
mkfifo "$_b4a_fifo"
# Held O_RDWR so the buffered bytes persist and a non-blocking read of the
# drained FIFO gives EAGAIN rather than EOF.
exec {_b4a_holder}<>"$_b4a_fifo"
_b4a_seeded=$(( 2 * _JB_CONSUMER_BATCH ))
head -c "$_b4a_seeded" /dev/zero | tr '\0' '+' >&"$_b4a_holder"

_b4a_held_file=$(mktemp)
start_batch_consumer "$_b4a_fifo" "$_b4a_held_file" 3.0
_b4a_pid=$!

_b4a_t0=$(date +%s)
while [ ! -s "$_b4a_held_file" ]; do
    [ $(( $(date +%s) - _b4a_t0 )) -ge 10 ] && break
    sleep 0.05
done

_b4a_held=$(cat "$_b4a_held_file" 2>/dev/null || echo 0)
_b4a_left=$(fionread "$_b4a_fifo")

assert "consumer fixture took exactly one batch (held == _JB_CONSUMER_BATCH)" \
    test "${_b4a_held:-0}" -eq "$_JB_CONSUMER_BATCH"

assert "tokens beyond the batch stay in the FIFO (fionread == seeded - batch)" \
    test "$_b4a_left" -eq $(( _b4a_seeded - _JB_CONSUMER_BATCH ))

kill "$_b4a_pid" 2>/dev/null || true
wait "$_b4a_pid" 2>/dev/null || true
exec {_b4a_holder}>&-
rm -f "$_b4a_fifo" "$_b4a_held_file"

# ──────────────────────────────────────────────────────────────────────────────
# Block 4: donate-idle migration via the transfer primitive (test-4)
#   Direction 1 (just-task): task is fully drained by a consumer → merge should
#     migrate its idle tokens to the task pool until task is no longer 0-free.
#     Wait for FIONREAD(task) > 0 within a bounded timeout.
#   Direction 2 (just-merge): merge is fully drained → task migrates to merge.
#     Wait for FIONREAD(merge) > 0 within a bounded timeout.
#
#   Each direction uses fresh daemon + mktemp FIFOs to keep them independent.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 4: donate-idle migration — direction 1 (consumer drains task) ---"

_cleanup_balancer

# Use TOKENS=4, fast poll (0.02 s) for a short migration timeout
start_balancer 4 0.02
wait_for_seed 10 || true

# Take the task FIFO's tokens in one read and hold them (never writing back),
# simulating rustc holding tokens.
_b4_consumer_held_file=$(mktemp)
start_batch_consumer "$_TASK_FIFO" "$_b4_consumer_held_file" 3.0
_b4_consumer_pid=$!

# Wait for the consumer to finish draining the task pool.
# We do NOT poll FIONREAD(task)==0 from outside: the daemon's donate-idle tick
# refills the drained pool back to 1 within one POLL_INTERVAL (0.02s), so the
# transient 0-free window is far shorter than the bash detector's ~80ms
# effective sample period and would be missed on most runs (flaky).  Instead we
# gate on the consumer's held-count file becoming non-empty: the consumer writes
# its held count AFTER its read and BEFORE its 30s hold, so a non-empty
# file (held > 0) proves it actually grabbed tokens — the demand signal.
_b4_task_drained=0
_b4_t0=$(date +%s)
while true; do
    if [ -s "$_b4_consumer_held_file" ]; then
        _b4_held_now=$(cat "$_b4_consumer_held_file" 2>/dev/null || echo 0)
        if [ "$_b4_held_now" -gt 0 ]; then
            _b4_task_drained=1; break
        fi
    fi
    [ $(( $(date +%s) - _b4_t0 )) -ge 5 ] && break
    sleep 0.05
done

assert "consumer drained task pool (held > 0, demand signal established)" \
    test "$_b4_task_drained" -eq 1

# Now wait for the balancer to migrate tokens from merge → task
# (donate-idle: merge has free tokens + task has 0 free = live demand)
_b4_migrated_to_task=0
_b4_t0=$(date +%s)
while true; do
    _b4_task_now=$(fionread "$_TASK_FIFO" 2>/dev/null || echo -1)
    if [ "$_b4_task_now" -gt 0 ]; then
        _b4_migrated_to_task=1; break
    fi
    [ $(( $(date +%s) - _b4_t0 )) -ge 10 ] && break
    sleep 0.05
done

assert "balancer migrated tokens from merge → task pool (donate-idle dir-1)" \
    test "$_b4_migrated_to_task" -eq 1

# Conservation: consumer_held + fionread(merge) + fionread(task) == TOKENS
# Use fionread_pair to read BOTH FIFOs in one python3 process, minimising the
# race where a daemon transfer fires between two sequential fionread() calls.
# Additionally retry up to 3 times with a 10 ms gap: C1 is only guaranteed at
# tick boundaries, not mid-transfer (token is in-hand between donor read and
# recipient write), so a single sample in the narrow in-flight window can read
# TOKENS-1.  In steady state (both pools > 0) no transfers fire, so retrying
# quickly eliminates the transient without weakening the invariant.
_b4_conserved=0
for _b4_retry in 1 2 3; do
    _b4_pair=$(fionread_pair "$_MERGE_FIFO" "$_TASK_FIFO")
    _b4_merge_now=$(echo "$_b4_pair" | awk '{print $1}')
    _b4_task_now=$(echo  "$_b4_pair" | awk '{print $2}')
    _b4_held=$(cat "$_b4_consumer_held_file" 2>/dev/null || echo 0)
    if [ $(( _b4_held + _b4_merge_now + _b4_task_now )) -eq "$_FIXTURE_TOKENS" ]; then
        _b4_conserved=1; break
    fi
    sleep 0.01
done

assert "C1: consumer_held + fionread(merge) + fionread(task) == TOKENS (dir-1)" \
    test "$_b4_conserved" -eq 1

# Clean up direction-1
kill "$_b4_consumer_pid" 2>/dev/null || true
wait "$_b4_consumer_pid" 2>/dev/null || true
rm -f "$_b4_consumer_held_file"
_cleanup_balancer

# ── Direction 2: consumer drains MERGE → task should donate to merge ──────────
echo ""
echo "--- Block 4: donate-idle migration — direction 2 (consumer drains merge) ---"

# Use TOKENS=8 (merge_baseline=6, task_baseline=2) so the consumer can drain all
# 6 merge tokens while leaving 2 free task tokens.  After one donation the daemon
# reaches stable state (merge=1, task=1): both pools > 0, no further transfers,
# and fionread(merge) > 0 is a stable post-condition rather than an oscillating
# 0/1 value.  With TOKENS=4 the consumer leaves only 1 free token after drain and
# the daemon bounces it merge↔task every tick (acknowledged α oscillation; C4
# hysteresis is β's scope), making the "migrated to merge" assertion racy.
start_balancer 8 0.02
wait_for_seed 10 || true
_b4_merge_seeded=$(fionread "$_MERGE_FIFO")

_b4_consumer_held_file2=$(mktemp)
start_batch_consumer "$_MERGE_FIFO" "$_b4_consumer_held_file2" 3.0
_b4_consumer_pid2=$!

# Wait for consumer to finish draining the merge pool — gate on the held-count
# file (same race fix as dir-1: the transient FIONREAD(merge)==0 state is
# refilled by donate-idle within one poll tick and is not reliably observable).
_b4_merge_drained=0
_b4_t0=$(date +%s)
while true; do
    if [ -s "$_b4_consumer_held_file2" ]; then
        _b4_held_now2=$(cat "$_b4_consumer_held_file2" 2>/dev/null || echo 0)
        if [ "$_b4_held_now2" -gt 0 ]; then
            _b4_merge_drained=1; break
        fi
    fi
    [ $(( $(date +%s) - _b4_t0 )) -ge 5 ] && break
    sleep 0.05
done

assert "consumer drained merge pool (held > 0, demand signal established)" \
    test "$_b4_merge_drained" -eq 1

# One read empties the pool only when _JB_CONSUMER_BATCH >= the seeded pool; a
# smaller batch leaves merge/task both > 0, so no donation fires and the
# migration assertion below would pass vacuously.
assert "consumer's one batch emptied the merge pool (held == seeded merge pool)" \
    test "$(cat "$_b4_consumer_held_file2" 2>/dev/null || echo 0)" -eq "$_b4_merge_seeded"

# Wait for balancer to migrate tokens from task → merge
_b4_migrated_to_merge=0
_b4_t0=$(date +%s)
while true; do
    _b4_merge_now=$(fionread "$_MERGE_FIFO" 2>/dev/null || echo -1)
    if [ "$_b4_merge_now" -gt 0 ]; then
        _b4_migrated_to_merge=1; break
    fi
    [ $(( $(date +%s) - _b4_t0 )) -ge 10 ] && break
    sleep 0.05
done

assert "balancer migrated tokens from task → merge pool (donate-idle dir-2)" \
    test "$_b4_migrated_to_merge" -eq 1

# Conservation — atomic pair read + retry (same race guard as dir-1).
# With TOKENS=8 the steady state is merge=1, task=1, consumer_held=6 and no
# active transfers, so the retry is effectively a no-op; it is kept for
# consistency with dir-1 and as a cheap safety net.
_b4_conserved2=0
for _b4d2_retry in 1 2 3; do
    _b4_pair2=$(fionread_pair "$_MERGE_FIFO" "$_TASK_FIFO")
    _b4_merge_now2=$(echo "$_b4_pair2" | awk '{print $1}')
    _b4_task_now2=$(echo  "$_b4_pair2" | awk '{print $2}')
    _b4_held2=$(cat "$_b4_consumer_held_file2" 2>/dev/null || echo 0)
    if [ $(( _b4_held2 + _b4_merge_now2 + _b4_task_now2 )) -eq "$_FIXTURE_TOKENS" ]; then
        _b4_conserved2=1; break
    fi
    sleep 0.01
done

assert "C1: consumer_held + fionread(merge) + fionread(task) == TOKENS (dir-2)" \
    test "$_b4_conserved2" -eq 1

kill "$_b4_consumer_pid2" 2>/dev/null || true
wait "$_b4_consumer_pid2" 2>/dev/null || true
rm -f "$_b4_consumer_held_file2"
_cleanup_balancer

# ──────────────────────────────────────────────────────────────────────────────
# Block 11: behavioral tests — β-distinguishing live-daemon scenarios (test-11)
#   Reuses start_balancer/wait_for_seed/fionread/fionread_pair/_cleanup_balancer.
#
#   Scenario A — just-task ε-buffer:
#     Consumer drains+holds task pool (0-free demand).  Under C4 give-back,
#     merge settles at EPSILON (not 0).  Under α, merge transfers ONE token
#     then stops at merge=5 (single-shot donate-idle), leaving merge >> EPSILON.
#     → RED under α (merge ≠ EPSILON), GREEN under C4.
#
#   Scenario B — idle baseline-reset:
#     Pools skewed to merge=2, task=6 (task-heavy, sum==TOKENS → idle).
#     Under C4 (small IDLE_RESET_TICKS override) the idle branch resets back
#     to merge-favored baseline (merge=6).  Under α both pools > 0 so neither
#     branch fires — skew persists forever.
#     → RED under α (merge stays 2), GREEN under C4.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 11: behavioral — just-task ε-buffer + idle baseline-reset ---"

_b11_EPSILON="$_JB_EPSILON"

# ── Scenario A: just-task ε-buffer ───────────────────────────────────────
echo ""
echo "  Scenario A: just-task ε-buffer settle"

_cleanup_balancer
start_balancer 8 0.05
wait_for_seed 10 || true

# Consumer drains+holds the task pool (simulates rustc holding all task tokens).
# The consumer takes one batch, writes held count to a file, then sleeps 30s.
_b11a_held_file=$(mktemp)
start_batch_consumer "$_TASK_FIFO" "$_b11a_held_file" 5.0
_b11a_consumer_pid=$!

# Wait for consumer to establish demand (held > 0, task pool drained).
_b11a_drained=0
_b11a_t0=$(date +%s)
while true; do
    if [ -s "$_b11a_held_file" ]; then
        _b11a_held_now=$(cat "$_b11a_held_file" 2>/dev/null || echo 0)
        if [ "$_b11a_held_now" -gt 0 ]; then
            _b11a_drained=1; break
        fi
    fi
    [ $(( $(date +%s) - _b11a_t0 )) -ge 5 ] && break
    sleep 0.05
done

assert "Scenario A: consumer drained task pool (demand established)" \
    test "$_b11a_drained" -eq 1

# Poll until FIONREAD(merge) == EPSILON (C4 give-back settles the pool).
# Under C4: free_task=0, free_merge>EPSILON → ("m2t", free_merge-EPSILON) burst.
# Under α:  one-token donate-idle fires once (merge=5→task=1), then stops.
_b11a_settled=0
_b11a_t0=$(date +%s)
while true; do
    _b11a_m=$(fionread "$_MERGE_FIFO" 2>/dev/null || echo -1)
    if [ "$_b11a_m" -eq "$_b11_EPSILON" ]; then
        # Confirm stability: no further transfers should fire (branch 3 requires
        # free_merge > EPSILON, which is false once free_merge == EPSILON).
        sleep 0.15
        _b11a_m2=$(fionread "$_MERGE_FIFO" 2>/dev/null || echo -1)
        if [ "$_b11a_m2" -eq "$_b11_EPSILON" ]; then
            _b11a_settled=1; break
        fi
    fi
    [ $(( $(date +%s) - _b11a_t0 )) -ge 10 ] && break
    sleep 0.1
done

assert "Scenario A: FIONREAD(merge) == EPSILON (ε-buffer retained by C4 give-back)" \
    test "$_b11a_settled" -eq 1

# Assert C1 and task reaching TOKENS - EPSILON (three-way conservation).
_b11a_c1_ok=0
_b11a_task_ok=0
for _b11a_retry in 1 2 3; do
    _b11a_pair=$(fionread_pair "$_MERGE_FIFO" "$_TASK_FIFO")
    _b11a_m_f=$(echo "$_b11a_pair" | awk '{print $1}')
    _b11a_t_f=$(echo "$_b11a_pair" | awk '{print $2}')
    _b11a_held_f=$(cat "$_b11a_held_file" 2>/dev/null || echo 0)
    _b11a_sum=$(( _b11a_held_f + _b11a_m_f + _b11a_t_f ))
    _b11a_task_sum=$(( _b11a_held_f + _b11a_t_f ))
    if [ "$_b11a_sum" -eq 8 ]; then
        _b11a_c1_ok=1
    fi
    if [ "$_b11a_task_sum" -eq $(( 8 - _b11_EPSILON )) ]; then
        _b11a_task_ok=1
    fi
    [ "$_b11a_c1_ok" -eq 1 ] && [ "$_b11a_task_ok" -eq 1 ] && break
    sleep 0.01
done

assert "Scenario A: C1 — consumer_held + FIONREAD(merge) + FIONREAD(task) == TOKENS" \
    test "$_b11a_c1_ok" -eq 1
assert "Scenario A: consumer_held + FIONREAD(task) == TOKENS - EPSILON" \
    test "$_b11a_task_ok" -eq 1

kill "$_b11a_consumer_pid" 2>/dev/null || true
wait "$_b11a_consumer_pid" 2>/dev/null || true
rm -f "$_b11a_held_file"
_cleanup_balancer

# ── Scenario B: idle baseline-reset ──────────────────────────────────────
echo ""
echo "  Scenario B: idle baseline-reset"

_cleanup_balancer

# Export small IDLE_RESET_TICKS so the reset fires quickly (3 * 0.05s = 0.15s).
export REIFY_JOBSERVER_IDLE_RESET_TICKS=3
start_balancer 8 0.05
# Unset immediately — the background python3 process already has the value.
unset REIFY_JOBSERVER_IDLE_RESET_TICKS
wait_for_seed 10 || true

# Verify initial seeded baseline: merge=6, task=2 (TOKENS=8, task=max(1,8//4)=2).
_b11b_pair0=$(fionread_pair "$_MERGE_FIFO" "$_TASK_FIFO")
_b11b_m0=$(echo "$_b11b_pair0" | awk '{print $1}')
_b11b_t0_v=$(echo "$_b11b_pair0" | awk '{print $2}')

assert "Scenario B: initial seed is merge-favored (merge > task)" \
    test "$_b11b_m0" -gt "$_b11b_t0_v"

# Skew: read 4 tokens from merge FIFO, write 4 tokens to task FIFO.
# Both pools sum to TOKENS=8 throughout (sum preserved → idle state maintained).
# Result: merge=2, task=6 (task-heavy skew).
_b11b_skew_exit=0
{
python3 - "$_MERGE_FIFO" "$_TASK_FIFO" <<'PY'
import os, sys, time
merge_path, task_path = sys.argv[1], sys.argv[2]
SKEW = 4
mfd = os.open(merge_path, os.O_RDWR | os.O_NONBLOCK)
tfd = os.open(task_path,  os.O_RDWR | os.O_NONBLOCK)
moved = 0
deadline = time.monotonic() + 3.0
while moved < SKEW and time.monotonic() < deadline:
    try:
        n = min(SKEW - moved, 8)
        data = os.read(mfd, n)
        if data:
            # Write immediately to preserve sum invariant
            written = 0
            while written < len(data):
                written += os.write(tfd, data[written:])
            moved += len(data)
    except BlockingIOError:
        time.sleep(0.005)
os.close(mfd); os.close(tfd)
if moved != SKEW:
    import sys as _sys
    _sys.stderr.write(f"skew helper: only moved {moved}/{SKEW} tokens\n")
    _sys.exit(1)
PY
} || _b11b_skew_exit=$?

assert "Scenario B: skew helper moved 4 tokens merge→task" \
    test "$_b11b_skew_exit" -eq 0

# Poll until pools reset to merge-favored baseline (merge==6, merge > task).
# Under C4: idle_ticks reaches IDLE_RESET_TICKS=3 → ("t2m", 4) burst resets.
# Under α:  both pools > 0 → neither donate-idle branch fires → skew persists.
_b11b_reset=0
_b11b_t0=$(date +%s)
while true; do
    _b11b_pair=$(fionread_pair "$_MERGE_FIFO" "$_TASK_FIFO")
    _b11b_m=$(echo "$_b11b_pair" | awk '{print $1}')
    _b11b_t=$(echo "$_b11b_pair" | awk '{print $2}')
    if [ "$_b11b_m" -eq 6 ] && [ "$_b11b_m" -gt "$_b11b_t" ]; then
        _b11b_reset=1; break
    fi
    [ $(( $(date +%s) - _b11b_t0 )) -ge 15 ] && break
    sleep 0.1
done

assert "Scenario B: idle-reset drives pools back to merge-favored baseline (merge==6)" \
    test "$_b11b_reset" -eq 1

_cleanup_balancer

# ──────────────────────────────────────────────────────────────────────────────
# Block 12: env-var validation — EPSILON and IDLE_RESET_TICKS error paths (test-12)
#   Spawns python3 with invalid env values; asserts exit code 1.
#   Module-level guards run before main(), so the process exits immediately
#   without creating or touching any FIFOs (hermetic by construction).
#   Mirrors the TOKENS/POLL_INTERVAL validation discipline (α pattern).
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 12: env-var validation — bad EPSILON + bad IDLE_RESET_TICKS ---"

# REIFY_JOBSERVER_EPSILON=0 → below minimum (< 1), must exit 1
_b12_eps0=0
REIFY_JOBSERVER_EPSILON=0 python3 "$BALANCER" 2>/dev/null || _b12_eps0=$?
assert "REIFY_JOBSERVER_EPSILON=0 exits 1 (below minimum)" \
    test "$_b12_eps0" -eq 1

# REIFY_JOBSERVER_EPSILON=abc → non-integer, must exit 1
_b12_epsabc=0
REIFY_JOBSERVER_EPSILON=abc python3 "$BALANCER" 2>/dev/null || _b12_epsabc=$?
assert "REIFY_JOBSERVER_EPSILON=abc exits 1 (not an integer)" \
    test "$_b12_epsabc" -eq 1

# REIFY_JOBSERVER_IDLE_RESET_TICKS=0 → below minimum (< 1), must exit 1
# (EPSILON defaults to 1, so validation reaches the IDLE_RESET_TICKS guard)
_b12_irt0=0
REIFY_JOBSERVER_IDLE_RESET_TICKS=0 python3 "$BALANCER" 2>/dev/null || _b12_irt0=$?
assert "REIFY_JOBSERVER_IDLE_RESET_TICKS=0 exits 1 (below minimum)" \
    test "$_b12_irt0" -eq 1

# REIFY_JOBSERVER_IDLE_RESET_TICKS=abc → non-integer, must exit 1
_b12_irtabc=0
REIFY_JOBSERVER_IDLE_RESET_TICKS=abc python3 "$BALANCER" 2>/dev/null || _b12_irtabc=$?
assert "REIFY_JOBSERVER_IDLE_RESET_TICKS=abc exits 1 (not an integer)" \
    test "$_b12_irtabc" -eq 1

# ──────────────────────────────────────────────────────────────────────────────
# Block 14g: env-validation for the pressure knobs (daemon spawn, Block 12 discipline)
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 14g: env-validation for the pressure knobs ---"

# Hermeticity guard: temp FIFO paths + timeout so the script can't fall through
# to main() and block on creating/opening live FIFOs in the RED state.
_b14_tmp_merge="$(mktemp -u /tmp/test-b14-merge-XXXXXX)"
_b14_tmp_task="$(mktemp -u /tmp/test-b14-task-XXXXXX)"

# bad float for HOLD_THRESHOLD
_b14_hold_abc=0
REIFY_JOBSERVER_MERGE_FIFO="$_b14_tmp_merge" \
REIFY_JOBSERVER_TASK_FIFO="$_b14_tmp_task" \
REIFY_JOBSERVER_PRESSURE_HOLD_THRESHOLD=abc \
    timeout 5 python3 "$BALANCER" 2>/dev/null || _b14_hold_abc=$?
assert "REIFY_JOBSERVER_PRESSURE_HOLD_THRESHOLD=abc exits 1 (not a float)" \
    test "$_b14_hold_abc" -eq 1

# release >= hold (50 == 50 → release not < hold)
_b14_rel_ge=0
REIFY_JOBSERVER_MERGE_FIFO="$_b14_tmp_merge" \
REIFY_JOBSERVER_TASK_FIFO="$_b14_tmp_task" \
REIFY_JOBSERVER_PRESSURE_HOLD_THRESHOLD=50.0 \
REIFY_JOBSERVER_PRESSURE_RELEASE_THRESHOLD=50.0 \
    timeout 5 python3 "$BALANCER" 2>/dev/null || _b14_rel_ge=$?
assert "REIFY_JOBSERVER_PRESSURE_RELEASE_THRESHOLD=50 (>=hold=50) exits 1" \
    test "$_b14_rel_ge" -eq 1

# negative MAX_HELD_BACK
_b14_max_neg=0
REIFY_JOBSERVER_MERGE_FIFO="$_b14_tmp_merge" \
REIFY_JOBSERVER_TASK_FIFO="$_b14_tmp_task" \
REIFY_JOBSERVER_MAX_HELD_BACK=-1 \
    timeout 5 python3 "$BALANCER" 2>/dev/null || _b14_max_neg=$?
assert "REIFY_JOBSERVER_MAX_HELD_BACK=-1 exits 1 (negative)" \
    test "$_b14_max_neg" -eq 1

# Cleanup temp paths (in case RED daemon created them before timeout)
rm -f "$_b14_tmp_merge" "$_b14_tmp_task"

# ──────────────────────────────────────────────────────────────────────────────
# Block 16: live-daemon pressure lifecycle (test-16)
#   Uses pre-1 helpers: write_psi_fixture, read_held_back_file, start_balancer
#   with PSI fixture arg.  TOKENS=8 (task_baseline=2, merge_baseline=6,
#   MAX_HELD_BACK=max(1,8//4)=2).
#
#   Scenario A: hold → release lifecycle
#     HIGH-pressure fixture (avg10=99):
#       (1) held-back file > 0 — pressure stage grabbed task tokens
#       (2) FIONREAD(merge)==merge_baseline — MERGE NOT STRANGLED
#       (3) C1: FIONREAD(merge)+FIONREAD(task)+held_back==TOKENS
#     Switch to LOW-pressure fixture (avg10=0.00):
#       (4) held-back→0 and task refills to task_baseline
#
#   Scenario B: give-back suppression
#     HIGH pressure + drained task pool:
#       (5) FIONREAD(merge) stays above EPSILON (C4 m2t blocked)
#
#   RED: no pressure stage in main() → state file never written → (1) times out;
#        m2t fires freely under HIGH pressure → merge drops to EPSILON → (5) fails.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 16: pressure lifecycle (hold→release + give-back suppression) ---"

_b16_TOKENS=8
_b16_psi_fixture="$(mktemp /tmp/test-b16-psi-XXXXXX)"
_b16_held_back_file="$(mktemp /tmp/test-b16-held-back-XXXXXX)"
_b16_TASK_BL=$(( _b16_TOKENS / 4 ))           # max(1,8//4)=2
_b16_MERGE_BL=$(( _b16_TOKENS - _b16_TASK_BL ))  # 6

_b16_EPSILON="$_JB_EPSILON"

# ── Scenario A: hold → release lifecycle ─────────────────────────────────
echo ""
echo "  Scenario A: hold → release"

write_psi_fixture "$_b16_psi_fixture" "99.00"
_cleanup_balancer

export REIFY_JOBSERVER_HELD_BACK_FILE="$_b16_held_back_file"
start_balancer "$_b16_TOKENS" 0.02 "$_b16_psi_fixture"
unset REIFY_JOBSERVER_HELD_BACK_FILE
wait_for_seed 10 || true

# (1) Poll until held-back file > 0 (pressure stage actively holding tokens)
_b16a_nonzero=0
_b16a_t0=$(date +%s)
while true; do
    _b16a_hb=$(read_held_back_file "$_b16_held_back_file")
    [ "$_b16a_hb" -gt 0 ] && { _b16a_nonzero=1; break; }
    [ $(( $(date +%s) - _b16a_t0 )) -ge 5 ] && break
    sleep 0.05
done

assert "Scenario A: (1) held-back > 0 under HIGH pressure (pressure stage active)" \
    test "$_b16a_nonzero" -eq 1

# (2) FIONREAD(merge)==merge_baseline — MERGE NOT STRANGLED
_b16a_m=$(fionread "$_MERGE_FIFO" 2>/dev/null || echo -1)
assert "Scenario A: (2) FIONREAD(merge)==merge_baseline (MERGE NOT STRANGLED)" \
    test "$_b16a_m" -eq "$_b16_MERGE_BL"

# (3) C1 extended: FIONREAD(merge)+FIONREAD(task)+held_back==TOKENS
_b16a_c1=0
for _b16a_r in 1 2 3; do
    _b16a_pair=$(fionread_pair "$_MERGE_FIFO" "$_TASK_FIFO")
    _b16a_mf=$(echo "$_b16a_pair" | awk '{print $1}')
    _b16a_tf=$(echo "$_b16a_pair" | awk '{print $2}')
    _b16a_hb=$(read_held_back_file "$_b16_held_back_file")
    [ $(( _b16a_mf + _b16a_tf + _b16a_hb )) -eq "$_b16_TOKENS" ] && { _b16a_c1=1; break; }
    sleep 0.05
done
assert "Scenario A: (3) C1 — FIONREAD(merge)+FIONREAD(task)+held_back==TOKENS" \
    test "$_b16a_c1" -eq 1

# Switch to LOW pressure; (4) poll until held-back→0 and task refills
write_psi_fixture "$_b16_psi_fixture" "0.00"

_b16a_rel=0
_b16a_t0=$(date +%s)
while true; do
    _b16a_hb=$(read_held_back_file "$_b16_held_back_file")
    _b16a_tf=$(fionread "$_TASK_FIFO" 2>/dev/null || echo -1)
    [ "$_b16a_hb" -eq 0 ] && [ "$_b16a_tf" -ge "$_b16_TASK_BL" ] && { _b16a_rel=1; break; }
    [ $(( $(date +%s) - _b16a_t0 )) -ge 10 ] && break
    sleep 0.05
done
assert "Scenario A: (4) held-back→0 and task refills to baseline after LOW pressure" \
    test "$_b16a_rel" -eq 1

_cleanup_balancer

# ── Scenario B: give-back suppression under HIGH pressure ─────────────────
echo ""
echo "  Scenario B: give-back suppression"

write_psi_fixture "$_b16_psi_fixture" "99.00"
_cleanup_balancer
> "$_b16_held_back_file"  # reset held-back file

export REIFY_JOBSERVER_HELD_BACK_FILE="$_b16_held_back_file"
start_balancer "$_b16_TOKENS" 0.05 "$_b16_psi_fixture"
unset REIFY_JOBSERVER_HELD_BACK_FILE
wait_for_seed 10 || true

# Consumer drains+holds task pool.  Under HIGH pressure (GREEN), pressure stage
# may grab task tokens first (consumer gets 0).  Either way free_task→0.
_b16b_held_file=$(mktemp /tmp/test-b16b-held-XXXXXX)
start_batch_consumer "$_TASK_FIFO" "$_b16b_held_file" 1.5
_b16b_consumer_pid=$!

# (5) Wait for consumer drain attempt to finish (file written = drain done)
_b16b_t0=$(date +%s)
while [ ! -s "$_b16b_held_file" ]; do
    [ $(( $(date +%s) - _b16b_t0 )) -ge 5 ] && break
    sleep 0.05
done
assert "Scenario B: (5a) consumer drain attempt finished (file written)" \
    test -s "$_b16b_held_file"

# (5b) Poll 1s: assert FIONREAD(merge) NEVER drops to EPSILON.
#   RED: m2t fires (no suppression) → merge→EPSILON → FAIL.
#   GREEN: suppress_giveback active → m2t blocked → merge stays at merge_baseline.
_b16b_supp=1
_b16b_t0=$(date +%s)
while true; do
    _b16b_m=$(fionread "$_MERGE_FIFO" 2>/dev/null || echo -1)
    [ "$_b16b_m" -le "$_b16_EPSILON" ] && { _b16b_supp=0; break; }
    [ $(( $(date +%s) - _b16b_t0 )) -ge 1 ] && break
    sleep 0.05
done
assert "Scenario B: (5b) FIONREAD(merge) stays above EPSILON (give-back suppressed)" \
    test "$_b16b_supp" -eq 1

kill "$_b16b_consumer_pid" 2>/dev/null || true
wait "$_b16b_consumer_pid" 2>/dev/null || true
rm -f "$_b16b_held_file"
_cleanup_balancer
rm -f "$_b16_psi_fixture" "$_b16_held_back_file"

# ──────────────────────────────────────────────────────────────────────────────
# Block 18: FIFO owner stamp write (test-18, task 5146)
#   verify.sh cannot distinguish a live FIFO from one left behind by a crashed
#   balancer (existence-only `[ -p FIFO ]` guard).  The daemon must write a
#   sidecar owner stamp "${FIFO}.owner" = "<pid> <boot_id>" AFTER opening each
#   FIFO O_RDWR, for BOTH the merge and task FIFOs, so verify.sh can probe
#   liveness before trusting the FIFO's existence.
#
#   (a) ${_MERGE_FIFO}.owner and ${_TASK_FIFO}.owner exist as regular files
#       (polled, bounded ~5s).
#   (b) First whitespace field of each stamp == $_BALANCER_PID, and that pid
#       is alive (kill -0 / /proc/<pid> present).
#   (c) Second field of each stamp == the host boot_id
#       ($(cat /proc/sys/kernel/random/boot_id)).
#
#   RED today: the balancer writes no stamp — the poll below times out and
#   the stamp files never appear.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 18: FIFO owner stamp write ---"

_cleanup_balancer   # ensure clean state from any prior run

start_balancer 4 0.05
wait_for_seed 10 || true

_b18_host_boot="$(cat /proc/sys/kernel/random/boot_id 2>/dev/null || true)"

# Poll (bounded ~5s) until BOTH owner stamps exist.
_b18_stamps_present=0
_b18_t0=$(date +%s)
while true; do
    if [ -f "${_MERGE_FIFO}.owner" ] && [ -f "${_TASK_FIFO}.owner" ]; then
        _b18_stamps_present=1; break
    fi
    [ $(( $(date +%s) - _b18_t0 )) -ge 5 ] && break
    sleep 0.05
done

assert "Block 18: both owner stamps appear within timeout" \
    test "$_b18_stamps_present" -eq 1

assert "Block 18: merge owner stamp is a regular file" \
    test -f "${_MERGE_FIFO}.owner"

assert "Block 18: task owner stamp is a regular file" \
    test -f "${_TASK_FIFO}.owner"

_b18_merge_pid=""; _b18_merge_boot=""
if [ -f "${_MERGE_FIFO}.owner" ]; then
    read -r _b18_merge_pid _b18_merge_boot < "${_MERGE_FIFO}.owner" || true
fi
_b18_task_pid=""; _b18_task_boot=""
if [ -f "${_TASK_FIFO}.owner" ]; then
    read -r _b18_task_pid _b18_task_boot < "${_TASK_FIFO}.owner" || true
fi

assert "Block 18: merge stamp pid == balancer pid" \
    test "$_b18_merge_pid" = "$_BALANCER_PID"

assert "Block 18: task stamp pid == balancer pid" \
    test "$_b18_task_pid" = "$_BALANCER_PID"

assert "Block 18: merge stamp pid is alive" \
    bash -c '[ -n "$1" ] && { kill -0 "$1" 2>/dev/null || [ -d "/proc/$1" ]; }' _ "$_b18_merge_pid"

assert "Block 18: task stamp pid is alive" \
    bash -c '[ -n "$1" ] && { kill -0 "$1" 2>/dev/null || [ -d "/proc/$1" ]; }' _ "$_b18_task_pid"

# Guarded on _b18_host_boot being non-empty (task 5146 review comment 1,
# round 2): read_boot_id() and this test's own `cat` read the same host file
# under the same user, so if it's unreadable here it's unreadable to the
# daemon too, and the daemon's stamp records the "-" fail-open sentinel
# instead of a real boot_id. Asserting `test "-" = ""` would then false-fail
# even though the code is behaving correctly (mirrors the HOST_BOOT_ID guard
# in test_jobserver_role_fifo.sh case (h)). Rather than skip outright, assert
# the fail-open sentinel directly in that branch so coverage holds either way.
if [ -n "$_b18_host_boot" ]; then
    assert "Block 18: merge stamp boot_id == host boot_id" \
        test "$_b18_merge_boot" = "$_b18_host_boot"

    assert "Block 18: task stamp boot_id == host boot_id" \
        test "$_b18_task_boot" = "$_b18_host_boot"
else
    echo "  NOTE: host boot_id unreadable here; asserting daemon's '-' fail-open sentinel instead"

    assert "Block 18: merge stamp boot_id == '-' fail-open sentinel (host boot_id unreadable)" \
        test "$_b18_merge_boot" = "-"

    assert "Block 18: task stamp boot_id == '-' fail-open sentinel (host boot_id unreadable)" \
        test "$_b18_task_boot" = "-"
fi

_cleanup_balancer

# ──────────────────────────────────────────────────────────────────────────────
# Block 19: clean-exit unlink (test-19, task 5146)
#   A crash/SIGKILL must NOT unlink (that's what makes staleness detectable
#   across balancer crashes) but a CLEAN SIGTERM must unlink both FIFOs and
#   both owner stamps, so a graceful restart never leaves a stale stamp
#   behind for the next daemon incarnation to trip over.
#
#   setup-dev.sh's systemd-level ".owner" cleanup, which backs this in-process
#   unlink, is checked by test_setup_dev_jobserver_units.sh.
#
#   RED today: the balancer never unlinks on exit (poll below times out with
#   the FIFOs/stamps still present).
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 19: clean-exit unlink ---"

_cleanup_balancer   # ensure clean state from any prior run

start_balancer 4 0.05
wait_for_seed 10 || true

# Wait for both owner stamps to appear before triggering shutdown, so the
# unlink assertions below prove removal, not "never created".
_b19_stamps_present=0
_b19_t0=$(date +%s)
while true; do
    if [ -f "${_MERGE_FIFO}.owner" ] && [ -f "${_TASK_FIFO}.owner" ]; then
        _b19_stamps_present=1; break
    fi
    [ $(( $(date +%s) - _b19_t0 )) -ge 5 ] && break
    sleep 0.05
done
assert "Block 19: owner stamps present before shutdown (precondition)" \
    test "$_b19_stamps_present" -eq 1

_b19_merge_fifo="$_MERGE_FIFO"
_b19_task_fifo="$_TASK_FIFO"

# Clean SIGTERM (not SIGKILL) — the graceful-exit path under test.
kill "$_BALANCER_PID" 2>/dev/null || true
wait "$_BALANCER_PID" 2>/dev/null || true
_BALANCER_PID=""

# Poll (bounded ~5s) until all four paths are gone.
_b19_all_gone=0
_b19_t0=$(date +%s)
while true; do
    if [ ! -e "$_b19_merge_fifo" ] && [ ! -e "$_b19_task_fifo" ] \
        && [ ! -e "${_b19_merge_fifo}.owner" ] && [ ! -e "${_b19_task_fifo}.owner" ]; then
        _b19_all_gone=1; break
    fi
    [ $(( $(date +%s) - _b19_t0 )) -ge 5 ] && break
    sleep 0.05
done

assert "Block 19: all four paths (FIFOs + owner stamps) gone within timeout" \
    test "$_b19_all_gone" -eq 1
assert "Block 19: merge FIFO removed after clean exit" \
    test ! -e "$_b19_merge_fifo"
assert "Block 19: task FIFO removed after clean exit" \
    test ! -e "$_b19_task_fifo"
assert "Block 19: merge owner stamp removed after clean exit" \
    test ! -e "${_b19_merge_fifo}.owner"
assert "Block 19: task owner stamp removed after clean exit" \
    test ! -e "${_b19_task_fifo}.owner"

# _MERGE_FIFO/_TASK_FIFO now point at already-removed paths; _cleanup_balancer's
# rm -f tolerates that (no-op), so this stays leak-free either way.
_cleanup_balancer

# ──────────────────────────────────────────────────────────────────────────────
# Block 19b: SIGKILL leaves FIFOs + owner stamps behind (test-19b, task 5146
#   review comment 1, round 3)
#
#   The central invariant this whole feature rests on -- "a crash/SIGKILL
#   must NOT unlink the stamp, which is what makes staleness detectable" --
#   was, until now, asserted only in Block 19's prose comment above, never
#   exercised. Block 19 proves a clean SIGTERM DOES unlink; this block proves
#   the inverse: a SIGKILL (which Python cannot catch or run any cleanup
#   for) leaves everything behind. A future refactor that installs a broad
#   atexit/finally unlink (intending to only catch SIGTERM) could silently
#   defeat the whole crash-detection mechanism, and no other test would
#   catch it.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 19b: SIGKILL leaves FIFOs + owner stamps behind ---"

_cleanup_balancer   # ensure clean state from any prior run

start_balancer 4 0.05
wait_for_seed 10 || true

# Wait for both owner stamps to appear before SIGKILLing, so the
# still-present assertions below prove survival, not "never created".
_b19b_stamps_present=0
_b19b_t0=$(date +%s)
while true; do
    if [ -f "${_MERGE_FIFO}.owner" ] && [ -f "${_TASK_FIFO}.owner" ]; then
        _b19b_stamps_present=1; break
    fi
    [ $(( $(date +%s) - _b19b_t0 )) -ge 5 ] && break
    sleep 0.05
done
assert "Block 19b: owner stamps present before SIGKILL (precondition)" \
    test "$_b19b_stamps_present" -eq 1

_b19b_merge_fifo="$_MERGE_FIFO"
_b19b_task_fifo="$_TASK_FIFO"

# SIGKILL -- the crash path the whole owner-stamp mechanism exists to detect.
# Python cannot catch this signal, so none of the clean-exit unlink code runs.
kill -9 "$_BALANCER_PID" 2>/dev/null || true
wait "$_BALANCER_PID" 2>/dev/null || true
_BALANCER_PID=""

# Brief grace window for the kernel to finish the reap before asserting.
# holder-sleep:allow — kernel-reap grace, not a holder handshake.
sleep 0.2

assert "Block 19b: merge FIFO still present after SIGKILL (crash leaves evidence)" \
    test -e "$_b19b_merge_fifo"
assert "Block 19b: task FIFO still present after SIGKILL (crash leaves evidence)" \
    test -e "$_b19b_task_fifo"
assert "Block 19b: merge owner stamp still present after SIGKILL (crash leaves evidence)" \
    test -e "${_b19b_merge_fifo}.owner"
assert "Block 19b: task owner stamp still present after SIGKILL (crash leaves evidence)" \
    test -e "${_b19b_task_fifo}.owner"

# _MERGE_FIFO/_TASK_FIFO still point at the (still-present) leaked paths;
# _cleanup_balancer's rm -f removes them so this block stays leak-free.
_cleanup_balancer

# ──────────────────────────────────────────────────────────────────────────────
# Block 20: @own-slice §6.3 parity, balancer side (task 7335)
#   The `0::` strings are EXACTLY dark-factory
#   plans/load-throttle-harmonisation-prd.md §6.3's table rows: that table is
#   the one home of the parity fixtures both implementations construct (this
#   file and tests/infra/test_cpu_admit.sh Cycle OS).  The rule they exercise
#   is dark-factory docs/cgroup-slice-topology.md §How a child finds its
#   project slice.
#
#   With REIFY_JOBSERVER_PSI_PROC_PATH=@own-slice the daemon publishes the
#   pressure file it resolved to <held-back>.psi-path:
#     rows 1, 4: the df-x.slice file (row 4: NOT the nearer sub-slice's), and
#                no WARNING;
#     rows 2, 3: <root>/proc/pressure/cpu, and exactly ONE WARNING however
#                many ticks run.  The host file is at avg10 99, so a hold
#                (held_back > 0) proves the loop ran and reads the host.
#
#   RED: the daemon publishes no .psi-path and reads `@own-slice` as a path.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 20: @own-slice §6.3 parity (balancer side) ---"

_OWN_SLICE_WORKDIR="$(mktemp -d /tmp/test-balancer-own-slice-XXXXXX)"
_OS_SLICE="/user.slice/user-1000.slice/user@1000.service/df.slice/df-x.slice"
_OS_ROW1="$_OS_SLICE/df-verify-x-0123456789ab.scope"
_OS_ROW2="/user.slice/user-1000.slice/user@1000.service/app.slice/orchestrator-x.service"
_OS_SUBSLICE="$_OS_SLICE/df-x-governed.slice/df-x-governed-agents.slice"
_OS_ROW4="$_OS_SUBSLICE/run-u1.scope"

# make_own_slice_root <cgroup-0-path> <host-avg10> [<cgroup-dir>:<avg10> ...]
#   Mirrors tests/infra/test_cpu_admit.sh's builder of the same name: a fresh
#   fake filesystem root for REIFY_OWN_SLICE_FS_ROOT holding proc/self/cgroup
#   (one `0::` line), the host proc/pressure/cpu, and one
#   sys/fs/cgroup<cgroup-dir>/cpu.pressure per listed dir.  Echoes the root.
make_own_slice_root() {
    local cg_path="$1" host_avg10="$2"
    shift 2
    local root spec dir
    root="$(mktemp -d -p "$_OWN_SLICE_WORKDIR" root-XXXXXX)"
    mkdir -p "$root/proc/self" "$root/proc/pressure"
    printf '0::%s\n' "$cg_path" > "$root/proc/self/cgroup"
    write_psi_fixture "$root/proc/pressure/cpu" "$host_avg10"
    for spec in "$@"; do
        dir="${spec%:*}"
        mkdir -p "$root/sys/fs/cgroup$dir"
        write_psi_fixture "$root/sys/fs/cgroup$dir/cpu.pressure" "${spec##*:}"
    done
    echo "$root"
}

# start_own_slice_balancer <root> <tokens>: the daemon on the sentinel, against <root>.
start_own_slice_balancer() {
    export REIFY_OWN_SLICE_FS_ROOT="$1"
    start_balancer "$2" 0.05 "@own-slice"
    unset REIFY_OWN_SLICE_FS_ROOT
}

psi_path_published() { [ -s "${_BALANCER_HELD_BACK_FILE}.psi-path" ]; }
published_psi_path() { cat "${_BALANCER_HELD_BACK_FILE}.psi-path" 2>/dev/null || true; }
own_slice_warning_count() { grep -c 'WARNING.*@own-slice' "$_BALANCER_STDERR" || true; }
held_back_positive() { [ "$(read_held_back_file "$_BALANCER_HELD_BACK_FILE")" -gt 0 ]; }
held_back_zero() { [ "$(read_held_back_file "$_BALANCER_HELD_BACK_FILE")" -eq 0 ]; }
warning_count_exceeds_one() { [ "$(own_slice_warning_count)" -gt 1 ]; }
# Watches 1 s of further ticks (20 at 0.05 s): the count never passes 1.
warning_count_stays_single() { ! poll_until 1 warning_count_exceeds_one; }

# expect_slice_read <row> <root>: the published path is the df-x.slice file, silently.
expect_slice_read() {
    local row="$1" root="$2" n
    _cleanup_balancer
    start_own_slice_balancer "$root" 4
    wait_for_seed 10 || true
    assert "Block 20 row $row: <held-back>.psi-path is published" poll_until 5 psi_path_published
    assert "Block 20 row $row: it names the df-x.slice file (got '$(published_psi_path)')" \
        test "$(published_psi_path)" = "$root/sys/fs/cgroup$_OS_SLICE/cpu.pressure"
    n="$(own_slice_warning_count)"
    assert "Block 20 row $row: no @own-slice WARNING (got $n)" test "$n" -eq 0
    _cleanup_balancer
}

# expect_host_read <row> <root>: the published path is the host file, with one WARNING.
expect_host_read() {
    local row="$1" root="$2" n
    _cleanup_balancer
    start_own_slice_balancer "$root" 4
    wait_for_seed 10 || true
    assert "Block 20 row $row: <held-back>.psi-path is published" poll_until 5 psi_path_published
    assert "Block 20 row $row: it names <root>/proc/pressure/cpu (got '$(published_psi_path)')" \
        test "$(published_psi_path)" = "$root/proc/pressure/cpu"
    assert "Block 20 row $row: host avg10 99 → held_back > 0 (the loop reads the host)" \
        poll_until 5 held_back_positive
    assert "Block 20 row $row: the WARNING is not repeated per tick" \
        warning_count_stays_single
    n="$(own_slice_warning_count)"
    assert "Block 20 row $row: exactly one @own-slice WARNING (got $n)" test "$n" -eq 1
    _cleanup_balancer
}

# Row 1, under a project slice.
expect_slice_read 1 "$(make_own_slice_root "$_OS_ROW1" 99 "$_OS_SLICE:10")"
# Row 4, inside a governed sub-slice: the nearer sub-slice file is present too.
expect_slice_read 4 "$(make_own_slice_root "$_OS_ROW4" 99 "$_OS_SLICE:10" "$_OS_SUBSLICE:99")"
# Row 2, not under one: the unit's own cpu.pressure is present and NOT read.
expect_host_read 2 "$(make_own_slice_root "$_OS_ROW2" 99 "$_OS_ROW2:10")"
# Row 3, unreadable: row 1's path with df-x.slice/cpu.pressure absent.
expect_host_read 3 "$(make_own_slice_root "$_OS_ROW1" 99 "$_OS_ROW1:10")"

# ──────────────────────────────────────────────────────────────────────────────
# Block 21: @own-slice hold/release lifecycle + .psi-path clean-exit unlink
#   (task 7335; PRD boundary row 14: host PSI ≥ 50, own slice < 40 ⇒ held_back 0)
#   Row 1's shape with the HOST fixture at avg10 60 throughout, TOKENS=8.
#     slice 10 → held_back 0 after seeding;
#     slice 99 → held_back > 0 (the daemon ticks and the slice file governs);
#     slice 10 → held_back back to 0.  A daemon reading the host (60 ≥ the
#                release threshold 40) could never release: the discriminating
#                assertion.
#   Then a clean SIGTERM unlinks <held-back>.psi-path.
#   RED: `@own-slice` reads as an unreadable path, so the hold never happens,
#   and no .psi-path is ever published.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 21: @own-slice hold/release lifecycle + .psi-path unlink ---"

_b21_root="$(make_own_slice_root "$_OS_ROW1" 60 "$_OS_SLICE:10")"
_b21_slice_file="$_b21_root/sys/fs/cgroup$_OS_SLICE/cpu.pressure"
_cleanup_balancer
start_own_slice_balancer "$_b21_root" 8
wait_for_seed 10 || true

assert "Block 21: <held-back>.psi-path is published" poll_until 5 psi_path_published
assert "Block 21: slice 10 / host 60 → held_back 0 after seeding" held_back_zero

write_psi_fixture "$_b21_slice_file" "99.00"
assert "Block 21: slice 99 → held_back > 0 within 5 s (the slice file governs a hold)" \
    poll_until 5 held_back_positive

write_psi_fixture "$_b21_slice_file" "10.00"
assert "Block 21: slice 10 with host still 60 → held_back returns to 0 within 10 s" \
    poll_until 10 held_back_zero

_b21_psi_path_file="${_BALANCER_HELD_BACK_FILE}.psi-path"
assert "Block 21: .psi-path present before shutdown (precondition)" test -s "$_b21_psi_path_file"

# Clean SIGTERM — the graceful-exit path that unlinks the published path.
kill "$_BALANCER_PID" 2>/dev/null || true
wait "$_BALANCER_PID" 2>/dev/null || true
_BALANCER_PID=""

assert "Block 21: .psi-path removed after clean exit" poll_until 5 test ! -e "$_b21_psi_path_file"
_cleanup_balancer

test_summary
