#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# The lane lock scripts/seed-warm-lane.sh takes at acquisition: refuse or queue
# on a live holder, release on every exit path, leave an inherited hold alone,
# and the refusal's exit codes. It shares seed_warm_lane_harness_lib.sh with the
# other test_seed_warm_lane_*.sh suites.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

# slot_holder_handshake_lib.sh — holder_wait_until_waiter_queued, the causal barrier Q5d/Q9 use.
[ -f "$SCRIPT_DIR/slot_holder_handshake_lib.sh" ] || { echo "ERROR: slot_holder_handshake_lib.sh not found at $SCRIPT_DIR/slot_holder_handshake_lib.sh"; exit 1; }
source "$SCRIPT_DIR/slot_holder_handshake_lib.sh"

echo "=== scripts/seed-warm-lane.sh: the lane lock ==="

seed_suite_init test-seed-lane-lock

# ─────────────────────────────────────────────────────────────────────────────
# Block Q — acquisition-time lane-lock exclusivity (task #5223, PRD
# docs/prds/warm-lane-pool-cow-seeding.md §9.5 inv.11)
#
# The lane lock is an exclusive flock on the sibling-path ${LANE_DIR}.lock (the
# SAME convention thin-warm-lane.sh T3 / warm-lane-gc.sh's live-consumer probe
# already use) held across the destructive replace+clone, so a reseed never
# clobbers a lane a live consumer still holds (inv.2). Acquired by DEFAULT under
# --fresh-checkout (esc-5214/task 5354 fail-safe flip: the #5223 --lane-lock
# guard was opt-in and thus bypassable by a caller that simply omitted it — the
# exact esc-5214 acquire-path clobber). --lane-lock stays accepted (implied under
# --fresh-checkout; still the explicit opt-in for --reset-in-place, the B13
# control arm — no production pool acquire passes --reset-in-place since
# dark_factory:5380).
#
# Uses run_helper_real (real fixture: a non-empty <lane_dir>/target containing
# a sentinel file) so the mv/clobber actually executes or is actually refused.
# The held-lock scenarios start a BACKGROUNDED subshell lock-holder through
# _q_hold_lane_lock (below), not an fd inherited in this test shell, so
# contention is against a genuinely separate process -- deterministic
# RED/GREEN, no fixed-sleep race.
#
# Q1/Q2/Q3 (step-1/step-2). Q4 (step-3/step-4). Q5 (step-5/step-6).
# Q5d, Q6a/Q6b (task #5223 amend, reviewer_comprehensive test-coverage
# findings): Q5d exercises the previously-untested WAIT="unlimited"
# block-until-acquired branch (mixed-case, via a backgrounded seed run +
# done-marker file); Q6a/Q6b confirm the lock block genuinely spans
# --reset-in-place too, not just the --fresh-checkout path every case above
# exercises.
# Q3 (task 5354, REWRITTEN) + Q9 (task 5354, NEW) pin the fail-safe DEFAULT:
# with the lock HELD and --fresh-checkout but NO --lane-lock, seed REFUSES
# (Q3, WAIT=0 → exit 75) or QUEUEs (Q9, WAIT=unlimited → blocks then reseeds)
# rather than clobbering the live consumer (the esc-5214 acquire-path regression).
# Q7/Q8 (task 5354, NEW) pin the --assume-lane-lock-held opt-out that a caller
# already holding ${LANE_DIR}.lock (thin --reseed FD 9, gc reclaim FD 8) uses to
# skip the default acquire without self-refusing: Q7 = the opt-out is honored
# (seed reseeds instead of refusing), Q8 = --assume-lane-lock-held + --lane-lock
# is a contradiction (usage error, exit 2).
# Q10 (task 5354, NEW) pins the complementary SCOPING property: the fail-safe
# default acquire is gated on --fresh-checkout || --lane-lock and does NOT extend
# to bare --reset-in-place (B13 control arm; no production pool caller) — a held
# lock is ignored there (exit 0, not 75), the property Q6a/Q6b (reset-in-place
# WITH --lane-lock) and the reset-in-place cases with no held lock, E1
# (test_seed_warm_lane_mtime.sh) and H3a (test_seed_warm_lane_build_dir.sh),
# leave unpinned.
# Q11/Q12/Q13 (task 5568, NEW) pin the lane-lock refusal's own discriminant.
# The normative statement — why 75 is the wrong code, why the flag is opt-in
# rather than an unconditional flip, and the dark-factory arm — lives in ONE
# place: docs/prds/warm-lane-pool-cow-seeding.md §9.5 inv.11, deliberately NOT
# restated here (G7 no-lockstep-duplication; same discipline as Block S/inv.12
# in test_seed_warm_lane_mtime.sh).
# What each case pins:
#   Q11 — --distinct-lock-refusal-rc on the flock -n arm: 77 with the flag
#         (a), 75 without it (b, the COMPAT PIN and (a)'s differential
#         partner: same fixture, same held lock, the flag the only
#         difference), plus the paths where the flag must be inert — success
#         (c), --assume-lane-lock-held (d), WAIT=unlimited (f). (e), the
#         --record-base mode, went with that mode (task 9317).
#   Q12 — the SAME rc contract on the flock -w N queue-timeout arm, with its
#         own compat pin: both arms share ONE rc (one cause, one remediation).
#   Q13 — the LANE_LOCK_CONTENDED stderr token on both arms, UNCONDITIONAL
#         (a/b with the flag absent, c with it present). Its non-vacuity
#         control is Q11c's token-absent assertion on the success path.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block Q: acquisition-time lane-lock exclusivity (--lane-lock) ---"

# Shared base fixture: base with empty sidecar so RUSTFLAGS+invocation guards pass.
Q_BASE_PARENT="$(_make_base Q)"
Q_BASE="$Q_BASE_PARENT/target"
mkdir -p "$Q_BASE/debug"
echo "base artifact" > "$Q_BASE/debug/base_artifact.a"

# _q_sentinel_lane <tag> — mint an isolated lane whose target/ holds a
# sentinel file, and echo it. Subshell-safe: it registers nothing.
_q_sentinel_lane() {
    local lane
    lane="$(make_isolated_lane "Q-lane-$1")" || return 1
    mkdir -p "$lane/target"
    echo "sentinel content" > "$lane/target/SENTINEL.txt"
    printf '%s\n' "$lane"
}

# _q_hold_lane_lock <lane> — start a BACKGROUNDED flock -x holder on
# ${lane}.lock and wait for its ready marker, which the holder touches only
# after acquiring, so the lock is provably held by a separate process when this
# returns (a fixed sleep would race the holder under load). Every Block Q holder
# starts here, so none can drop that wait. Sets Q_HELD_LOCK (the held lock
# file) and Q_HELD_LOCK_PID; release with _q_release_lane_lock.
_q_hold_lane_lock() {
    local lane="$1"
    Q_HELD_LOCK="${lane}.lock"
    local ready="${Q_HELD_LOCK}.ready-marker"
    _TMPDIRS+=("$Q_HELD_LOCK" "$ready")
    touch "$Q_HELD_LOCK"
    ( flock -x 9 && touch "$ready" && sleep 300 ) 9>"$Q_HELD_LOCK" &
    Q_HELD_LOCK_PID=$!
    _BGPIDS+=("$Q_HELD_LOCK_PID")
    holder_wait_for_marker "$ready" 150
}
_q_release_lane_lock() {
    kill "$Q_HELD_LOCK_PID" 2>/dev/null || true
    wait "$Q_HELD_LOCK_PID" 2>/dev/null || true
}

# ── Q1: lock HELD by a live consumer → --lane-lock refuses (EX_TEMPFAIL 75),
# does NOT clobber the lane (sentinel survives), cp never invoked. ───────────
Q_LANE1="$(_q_sentinel_lane 1)"
_q_hold_lane_lock "$Q_LANE1"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE1" --fresh-checkout --lane-lock

assert "Q1: lock held by live consumer → exit 75 (EX_TEMPFAIL)" test "$RC" -eq 75
assert "Q1: stderr mentions the lock/live-consumer refusal" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "lock|consumer"' _ "$ERR_OUT"
assert "Q1: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "Q1: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_LANE1/target/SENTINEL.txt"
assert "Q1: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# ── Q2: lock FREE → --lane-lock succeeds (RC 0, stdout resolved <lane>/target,
# target replaced from base). ─────────────────────────────────────────────────
Q_LANE2="$(make_isolated_lane Q-lane2)"
mkdir -p "$Q_LANE2/target"
echo "sentinel content" > "$Q_LANE2/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE2" --fresh-checkout --lane-lock

assert "Q2: lock free → exit 0" test "$RC" -eq 0
assert "Q2: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE2/target"'" ]' _ "$OUT"
assert "Q2: sentinel file GONE (target was replaced from base)" \
    bash -c '[ ! -e "'"$Q_LANE2/target/SENTINEL.txt"'" ]'
assert "Q2: base_artifact.a IS present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE2/target/debug/base_artifact.a"
assert "Q2: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# ── Q3: fail-safe DEFAULT — lock HELD, --fresh-checkout but NO --lane-lock →
# seed acquires the lane lock BY DEFAULT (esc-5214/task 5354) and REFUSES
# (EX_TEMPFAIL 75) rather than clobbering a live consumer's lane. This is the
# task-required regression: the #5223 guard is no longer bypassable by a caller
# that simply forgets --lane-lock (the exact esc-5214 acquire-path clobber).
# Pairs with Q9 (queue instead of refuse under WAIT=unlimited). ───────────────
Q_LANE3="$(_q_sentinel_lane 3)"
_q_hold_lane_lock "$Q_LANE3"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE3" --fresh-checkout
# NOTE: no --lane-lock above -- the lock is acquired by DEFAULT under --fresh-checkout.

assert "Q3: fail-safe default: lock held, no --lane-lock → exit 75 (EX_TEMPFAIL)" \
    test "$RC" -eq 75
assert "Q3: fail-safe default: stderr mentions the lock/live-consumer refusal" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "lock|consumer"' _ "$ERR_OUT"
assert "Q3: fail-safe default: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "Q3: fail-safe default: sentinel survives (lane NOT clobbered)" \
    test -f "$Q_LANE3/target/SENTINEL.txt"
assert "Q3: fail-safe default: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# ── Q4: FD-hygiene — a detached background trash-rm must NOT inherit the held
# lane-lock FD 9, so the lock is fully released the instant seed itself exits
# (not only once the orphaned background rm eventually finishes). ───────────
# REIFY_WARM_LANE_RESEED_TRASH_SYNC left UNSET (default async path) and a
# real non-empty target so a background trash rm is actually spawned; the
# sleeping rm stub (REIFY_TEST_SLEEP_RESEED_TRASH_RM=1) keeps that background
# process alive for ~2s so the immediate lock re-probe below is deterministic.
Q_LANE4="$(make_isolated_lane Q-lane4)"
mkdir -p "$Q_LANE4/target"
echo "stale artifact" > "$Q_LANE4/target/stale.a"
Q_LOCK4="${Q_LANE4}.lock"
_TMPDIRS+=("$Q_LOCK4")

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_SLEEP_RESEED_TRASH_RM=1 \
    run_helper_real "$Q_BASE" "$Q_LANE4" --fresh-checkout --lane-lock

assert "Q4: seed exits 0 (async trash rm spawned)" test "$RC" -eq 0
assert "Q4: lane lock is re-acquirable immediately after seed exits (no FD-9 leak to background rm)" \
    bash -c 'exec 8>"$1"; flock -n 8' _ "$Q_LOCK4"

# ── Q4b (task #5705): the DETERMINISTIC, load-independent companion to Q4.
#
# Q4 above probes an OBSERVABLE TIMING PROPERTY: it asks whether the lock reads
# back free the instant seed exits. That is the right property, but it can only
# ever fail PROBABILISTICALLY — pre-#5705 it went RED in roughly 2-8% of runs
# under host load and passed the rest of the time, because the window it catches
# is the scheduling gap between a background job's fork() and that child's
# close(9). Q4b instead asserts the STRUCTURAL fact that makes the timing
# property true (technique S, docs/prds/infra-test-wallclock-deflake.md §2):
# seed must have executed its explicit `flock -u 9` release path, which it
# announces on stderr. That marker is emitted or it is not — no load, no
# scheduling, no flake. Keeping BOTH is deliberate: Q4 is the end-to-end
# observation, Q4b is the regression guard that cannot silently degrade into a
# coin flip.
#
# Reuses the $ERR_OUT captured by the Q4 run above — no second seed invocation.
assert "Q4b: seed emits the explicit lane-lock release marker on stderr (the LOCK_UN path actually ran)" \
    bash -c 'printf "%s\n" "$1" | grep -q "explicit flock -u before exit"' _ "$ERR_OUT"

# ── Q4c (task #5705 code review): the BEHAVIOURAL guard. Q4/Q4b/Q4e between
# them prove the release path RAN; none of them proves it had the intended
# EFFECT. ─────────────────────────────────────────────────────────────────────
#
# THE COVERAGE HOLE THIS CLOSES, established by mutation: delete
# `trap _release_lane_lock EXIT` from scripts/seed-warm-lane.sh and exactly two
# asserts go red — Q4b's marker grep and Q4e's marker grep. BOTH of the
# "lock is re-acquirable immediately after seed exits" asserts still PASS,
# because the defect they target is a scheduling race that seed's own detached
# child almost always loses. So the only permanent guards were structural
# greps: they would still pass for a release that ran but did nothing — a
# typo'd `flock -u 9`, or a `flock -u` reordered after a close of FD 8 (which
# leaves the OFD locked while the marker still prints). The one behavioural
# check of the real semantics lived in test_seed_lane_lock_release_soak.sh,
# which is default-SKIPPING and therefore never runs in the gate.
#
# WHY Q4's EXISTING KNOB CANNOT FILL IT: REIFY_TEST_SLEEP_RESEED_TRASH_RM=1
# keeps a background rm alive past the probe, but that child runs
# _close_inherited_fds BEFORE it execs the sleeping rm stub, so the sleeper
# holds NO lane-lock FD and squats on nothing.
#
# THE FIXTURE: REIFY_TEST_LOCKFD_SQUATTER=1 makes run_helper_real's cp stub
# fork a plain `sleep` that inherits FD 8 (LANE_LOCK_FD) and never closes it. It outlives seed by
# construction, so at probe time a live process provably holds a dup of the OFD
# carrying seed's exclusive flock. The lock can then only read back FREE if
# seed's LOCK_UN really dropped it for the WHOLE open file description rather
# than merely for seed's own descriptor — which is the central claim of #5705,
# and is exactly what closing a descriptor cannot do.
#
# NON-VACUITY is structural, not a second timing observation: the three
# Q4c-fixture asserts pin that the squatter exists, is still alive at probe
# time, and that /proc/<pid>/fd/8 really resolves to THIS lane's lock file. If
# the fixture ever stops reproducing that shape it fails loudly instead of
# quietly degrading into "the lock was free because nothing held it".
Q_LANE4C="$(make_isolated_lane Q-lane4c)"
mkdir -p "$Q_LANE4C/target"
echo "stale artifact" > "$Q_LANE4C/target/stale.a"
Q_LOCK4C="${Q_LANE4C}.lock"
_TMPDIRS+=("$Q_LOCK4C")
Q_SQPID_FILE4C="$(mktemp /tmp/test-seed-warm-lane-lockfd-squatter-XXXXXX)"
_TMPDIRS+=("$Q_SQPID_FILE4C")

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    REIFY_TEST_LOCKFD_SQUATTER=1 REIFY_TEST_LOCKFD_SQUATTER_PIDFILE="$Q_SQPID_FILE4C" \
    run_helper_real "$Q_BASE" "$Q_LANE4C" --fresh-checkout --lane-lock

Q_SQPID4C="$(cat "$Q_SQPID_FILE4C" 2>/dev/null || true)"

assert "Q4c: seed exits 0 (the squatter fixture does not disturb the reseed itself)" \
    test "$RC" -eq 0
assert "Q4c-fixture: the cp stub recorded a squatter PID (the lane-lock-FD dup-holder was really forked)" \
    bash -c '[ -n "$1" ]' _ "$Q_SQPID4C"
assert "Q4c-fixture: that squatter is STILL ALIVE now that seed has exited (it outlives seed by construction)" \
    kill -0 "$Q_SQPID4C"
assert "Q4c-fixture: ... and it really holds a dup of seed's lane-lock FD 8 (/proc/<pid>/fd/8 resolves to THIS lane's lock)" \
    bash -c '[ "$(readlink "/proc/$1/fd/8" 2>/dev/null)" = "$(realpath "$2")" ]' _ "$Q_SQPID4C" "$Q_LOCK4C"
assert "Q4c: the lane lock is FREE anyway — LOCK_UN dropped it for the whole OFD, not just for seed's own descriptor" \
    bash -c 'exec 8>"$1"; flock -n 8' _ "$Q_LOCK4C"

kill "$Q_SQPID4C" 2>/dev/null || true

# ── Q4e (task #5705): the release must cover seed's FAILURE paths, not just its
# success tail. A release written as a trailing statement is UNREACHABLE the
# moment seed aborts after acquiring the lock — and seed has plenty of such
# aborts downstream of acquisition: the hard reflink error, the same-FS check,
# and every `set -euo pipefail` abort in the mid-run find walks and the
# _assert_delta_newer_than_build_outputs post-condition. All of those happen
# AFTER the orphan sweep has already forked its detached `{ rm -rf ...; } 9<&- &`
# child, so the identical fork-window race applies on every one of them.
#
# The fixture drives the reflink hard-error path — REIFY_TEST_REFLINK_OK is
# deliberately left UNSET, so run_helper_real's cp stub prints
# "cp: failed to clone: Operation not supported" and exits 1, and seed aborts
# with exit 1 having already acquired the lane lock.
#
# A pre-seeded ORPHANED trash entry (<lane-basename>.<pid> under the lane's own
# private dirname(LANE)/.reseed-trash) makes the orphan sweep fire, so a real
# detached child is forked before the abort; REIFY_TEST_SLEEP_RESEED_TRASH_RM=1
# keeps that child alive past the probe below. A Q4e-fixture assert pins that
# the sweep really ran, so the shape being tested cannot silently stop
# reproducing if the sweep's entry naming ever changes.
#
# HONEST SCOPE, as with Q4/Q4b: the MARKER assert is the deterministic RED here
# — it fails outright while the release is a tail statement. The lock-reacquire
# assert is the end-to-end companion and can only ever fail probabilistically
# (the detached child usually wins the race to its own close(9) during the
# mv+rmdir+cp work that precedes the abort). Both are kept for the same reason
# Q4 and Q4b both are.
Q_LANE4E="$(make_isolated_lane Q-lane4e)"
mkdir -p "$Q_LANE4E/target"
echo "stale artifact" > "$Q_LANE4E/target/stale.a"
Q_LOCK4E="${Q_LANE4E}.lock"
_TMPDIRS+=("$Q_LOCK4E")

Q_TRASH4E="$(dirname "$Q_LANE4E")/.reseed-trash"
mkdir -p "$Q_TRASH4E/$(basename "$Q_LANE4E").999999"
echo "orphan artifact" > "$Q_TRASH4E/$(basename "$Q_LANE4E").999999/orphan.a"

reset_calls
RUSTFLAGS="" REIFY_TEST_SLEEP_RESEED_TRASH_RM=1 \
    run_helper_real "$Q_BASE" "$Q_LANE4E" --fresh-checkout --lane-lock

assert "Q4e: seed ABORTS with exit 1 on the hard reflink error (downstream of a successful lane-lock acquire)" \
    test "$RC" -eq 1
assert "Q4e: ... and it really was the reflink hard-error path (stderr names the aborted clone)" \
    bash -c 'printf "%s\n" "$1" | grep -q "Reflink clone FAILED"' _ "$ERR_OUT"
assert "Q4e-fixture: the orphan sweep really forked a detached child before that abort (non-vacuity)" \
    bash -c 'printf "%s\n" "$1" | grep -q "Sweeping orphaned trash entry"' _ "$ERR_OUT"
assert "Q4e: seed emits the lane-lock release marker on the FAILURE path too (release is not tail-only)" \
    bash -c 'printf "%s\n" "$1" | grep -q "explicit flock -u before exit"' _ "$ERR_OUT"
assert "Q4e: lane lock is re-acquirable immediately after the ABORTED seed exits" \
    bash -c 'exec 8>"$1"; flock -n 8' _ "$Q_LOCK4E"

# ── Q5: bounded-wait "queue" via REIFY_WARM_LANE_LANE_LOCK_WAIT ─────────────
# The WAIT knob lets seed's own lane-lock acquire QUEUE (bounded flock -w N)
# instead of refusing instantly (flock -n, the WAIT-unset default from Q1-Q4
# above). It binds only a caller that lets seed self-acquire -- tests/infra
# (these blocks) and dark-factory's ephemeral warm-seed path
# (take_lane_lock=False). It is INERT on both production pool acquires, which
# pass --assume-lane-lock-held; there DF's outer flock carries the wait (30s)
# and the timeout code (124). See the --lane-lock note in
# scripts/seed-warm-lane.sh's header.
#
# Q5a: lock HELD (the _q_hold_lane_lock holder, as in Q1) + WAIT=1 -> still
# refuses (75), but only AFTER the bounded wait elapses -- i.e. it queued, it
# did not refuse at 0s like Q1.
# SECONDS is a plain lower-bound check (-ge, not -le/-lt) so it cannot be a
# flaky wall-clock UPPER bound (tests/infra/test_no_new_wallclock_upper_bounds.sh
# only flags -le/-lt time comparisons; a slower CI host only ever makes an
# elapsed-queued wait LONGER, never shorter, so -ge 1 cannot flake high).
Q_LANE5="$(_q_sentinel_lane 5)"
_q_hold_lane_lock "$Q_LANE5"

reset_calls
SECONDS=0
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_LANE5" --fresh-checkout --lane-lock
Q5A_WAITED_S=$SECONDS

assert "Q5a: lock held + WAIT=1 -> exit 75 (EX_TEMPFAIL) after the bounded wait" \
    test "$RC" -eq 75
assert "Q5a: bounded wait actually elapsed (queued, not an instant refuse like Q1)" \
    test "$Q5A_WAITED_S" -ge 1
assert "Q5a: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_LANE5/target/SENTINEL.txt"
assert "Q5a: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# Q5b: lock FREE + WAIT=1 -> succeeds exactly as Q2 (the knob only changes
# behavior when the lock is contended; an uncontended flock -w N acquires on
# the very first try, same as flock -n or a bare blocking flock).
Q_LANE6="$(make_isolated_lane Q-lane6)"
mkdir -p "$Q_LANE6/target"
echo "sentinel content" > "$Q_LANE6/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_LANE6" --fresh-checkout --lane-lock

assert "Q5b: lock free + WAIT=1 -> exit 0" test "$RC" -eq 0
assert "Q5b: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE6/target"'" ]' _ "$OUT"
assert "Q5b: sentinel file GONE (target was replaced from base)" \
    bash -c '[ ! -e "'"$Q_LANE6/target/SENTINEL.txt"'" ]'

# Q5c: invalid WAIT knob value ("abc") -> usage error (exit 64), no target
# mutation -- rejected before the flock is even attempted.
Q_LANE7="$(make_isolated_lane Q-lane7)"
mkdir -p "$Q_LANE7/target"
echo "sentinel content" > "$Q_LANE7/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=abc \
    run_helper_real "$Q_BASE" "$Q_LANE7" --fresh-checkout --lane-lock

assert "Q5c: invalid WAIT knob ('abc') -> exit 64 (usage error)" test "$RC" -eq 64
assert "EXC-c: an invalid REIFY_WARM_LANE_LANE_LOCK_WAIT under --fresh-checkout exits BAD_KNOB ($(_exc_code BAD_KNOB))" \
    test "$RC" -eq "$(_exc_code BAD_KNOB)"
assert "Q5c: stderr names the invalid knob (REIFY_WARM_LANE_LANE_LOCK_WAIT)" \
    bash -c 'printf "%s\n" "$1" | grep -q "REIFY_WARM_LANE_LANE_LOCK_WAIT"' _ "$ERR_OUT"
assert "Q5c: sentinel file in <lane>/target still present (no target mutation)" \
    test -f "$Q_LANE7/target/SENTINEL.txt"
assert "Q5c: cp NEVER invoked (rejected before any mutation)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# ── Q5d: bounded-wait "unlimited" (mixed-case) -> blocks until acquired,
# never refuses. Exercises the bare blocking `flock 9` branch
# (seed-warm-lane.sh's _llw_unlimited=1 path); same binding scope as Q5
# above. Mixed-case "UnLiMiTeD" also covers the case-insensitive glob match. ──
Q_LANE8="$(_q_sentinel_lane 8)"
_q_hold_lane_lock "$Q_LANE8"
Q_LOCK8="$Q_HELD_LOCK"

# Run seed itself in the BACKGROUND -- with WAIT=unlimited it must block for
# as long as the holder above lives. Completion signal is a done-marker file
# (touched only after run_helper_real returns), NOT the subshell PID's
# liveness: a finished-but-unreaped background job is a zombie, and `kill -0`
# on a zombie PID still succeeds, so PID liveness alone cannot distinguish
# "still blocked" from "done but not yet wait(1)-ed".
Q_DONE8="${Q_LANE8}.done-marker"
_TMPDIRS+=("$Q_DONE8" "${Q_DONE8}.rc" "${Q_DONE8}.out")

# REAL_STUB_DIR staleness guard (task #5633 code review): run_helper_real
# below runs inside the backgrounded subshell that follows, so any write it
# makes to REAL_STUB_DIR is confined to the subshell's own copy and is
# discarded when the subshell exits -- the same fork-local-write hazard
# the harness documents for _REAL_STUB_ROOT (and it is why
# RC/OUT are instead round-tripped through the .rc/.out files below). A
# reset placed inside run_helper_real itself cannot fix this: an unset made
# by the subshell is just as invisible to the main shell as a set would be.
# Clearing it HERE, in the MAIN shell, before backgrounding, is the only
# place a reset can actually take effect -- it makes staleness loud (a plain
# assert failure on an empty value) instead of plausible (a stale-but-still-
# valid directory left over from whichever run_helper_real call last ran in
# the main shell).
REAL_STUB_DIR=""

reset_calls
(
    RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=UnLiMiTeD \
        run_helper_real "$Q_BASE" "$Q_LANE8" --fresh-checkout --lane-lock
    printf '%s' "$RC" > "${Q_DONE8}.rc"
    printf '%s' "$OUT" > "${Q_DONE8}.out"
    touch "$Q_DONE8"
) &
Q_SEED8_PID=$!
_BGPIDS+=("$Q_SEED8_PID")

# OBSERVE seed blocked in its own `flock 9` on the lane lock: the holder lives
# until killed below, so once seed is queued the two not-done assertions that
# follow cannot be outrun.
assert "Q5d-setup: the backgrounded 'unlimited' seed is QUEUED on the lane lock (a blocked flock waiter on ${Q_LOCK8} is listed in /proc/locks)" \
    holder_wait_until_waiter_queued "$Q_LOCK8" 150
assert "Q5d: 'unlimited' (mixed-case) is still blocked while the lock is held (no done-marker yet)" \
    bash -c '[ ! -e "$1" ]' _ "$Q_DONE8"
assert "Q5d: sentinel file in <lane>/target still present while blocked (no clobber yet)" \
    test -f "$Q_LANE8/target/SENTINEL.txt"

# Release the holder; the queued seed should now acquire the lock and run.
_q_release_lane_lock

holder_wait_for_marker "$Q_DONE8" 150
wait "$Q_SEED8_PID" 2>/dev/null || true

Q5D_RC="$(cat "${Q_DONE8}.rc" 2>/dev/null || echo "unset")"
Q5D_OUT="$(cat "${Q_DONE8}.out" 2>/dev/null || echo "")"

assert "Q5d: after the holder releases, 'unlimited' seed completes with exit 0 (got '${Q5D_RC}')" \
    test "$Q5D_RC" -eq 0
assert "Q5d: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE8/target"'" ]' _ "$Q5D_OUT"
assert "Q5d: sentinel file GONE (target was replaced from base after unblocking)" \
    bash -c '[ ! -e "'"$Q_LANE8/target/SENTINEL.txt"'" ]'
assert "Q5d: base_artifact.a IS present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE8/target/debug/base_artifact.a"

# ── Q6: --lane-lock also guards --reset-in-place, not just --fresh-checkout ──
# The lock block runs BEFORE the mode-split (seed-warm-lane.sh comment: "so it
# guards BOTH --fresh-checkout and --reset-in-place"), but Q1-Q5 above only
# ever exercise --fresh-checkout. A future refactor that moved the lock block
# below the mode-split would silently drop reset-in-place protection with no
# failing test above -- Q6 pins the ordering directly against real fixtures.

# Q6a: lock HELD + --reset-in-place + --lane-lock, on a NON-EMPTY lane target
# (which --reset-in-place's OWN clobber guard would otherwise refuse with
# exit 1) -> exit 75, not 1: proves the lock check runs and refuses BEFORE
# the clobber guard gets a chance to run its own (different) refusal.
Q_LANE9="$(_q_sentinel_lane 9)"
_q_hold_lane_lock "$Q_LANE9"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE9" --reset-in-place --lane-lock

assert "Q6a: reset-in-place + lock held -> exit 75 (lock check precedes the clobber guard, not exit 1)" \
    test "$RC" -eq 75
assert "Q6a: stderr mentions the lock/live-consumer refusal (not the clobber-guard message)" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "lock|consumer"' _ "$ERR_OUT"
assert "Q6a: sentinel file in <lane>/target still present (lane NOT touched)" \
    test -f "$Q_LANE9/target/SENTINEL.txt"
assert "Q6a: cp NEVER invoked" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# Q6b: lock FREE + --reset-in-place + --lane-lock, on an EMPTY lane (no
# pre-existing target/ at all, mirroring the fixture of Block E's E1 in
# test_seed_warm_lane_mtime.sh) -> exit 0:
# confirms the lock genuinely spans --reset-in-place's uncontended success
# path too, not just its held-lock refusal path in Q6a.
Q_LANE10="$(make_isolated_lane Q-lane10)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE10" --reset-in-place --lane-lock

assert "Q6b: reset-in-place + lock free + empty lane -> exit 0" test "$RC" -eq 0
assert "Q6b: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE10/target"'" ]' _ "$OUT"
assert "Q6b: base_artifact.a IS present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE10/target/debug/base_artifact.a"
assert "Q6b: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# ── Q7: --assume-lane-lock-held opt-out is HONORED — a caller that already holds
# ${LANE_DIR}.lock passes --assume-lane-lock-held so seed SKIPS its own default
# acquisition and does NOT self-refuse; since task 8624 it VERIFIES the hold
# instead (lane_lock_assert_held). The held-lock fixture (_q_hold_lane_lock's
# backgrounded flock -x holder) simulates the caller's own hold; with the opt-out seed reseeds
# normally (RC 0, target replaced) instead of refusing (75). This is the
# mechanism thin --reseed and gc reclaim (both on FD 8, LANE_LOCK_FD) rely on to
# avoid the flock-non-reentrancy self-refuse under the fail-safe default. ─────
Q_LANE12="$(_q_sentinel_lane 12)"
_q_hold_lane_lock "$Q_LANE12"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE12" --fresh-checkout --assume-lane-lock-held

assert "Q7: --assume-lane-lock-held + lock held → exit 0 (seed skipped its own acquire, no self-refuse)" \
    test "$RC" -eq 0
assert "Q7: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE12/target"'" ]' _ "$OUT"
assert "Q7: sentinel GONE (target replaced from base — the reseed actually ran)" \
    bash -c '[ ! -e "'"$Q_LANE12/target/SENTINEL.txt"'" ]'
assert "Q7: base_artifact.a present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE12/target/debug/base_artifact.a"
assert "Q7: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"
# LH-B1 (task 8624; PRD L1 boundary B1): a hold by a separate process passes
# the verification.
assert "LH-B1 (Q7): a held lock passes the --assume-lane-lock-held verification (no LANE_LOCK_NOT_HELD on stderr)" \
    bash -c '! printf "%s\n" "$1" | grep -q "LANE_LOCK_NOT_HELD"' _ "$ERR_OUT"

_q_release_lane_lock

# ── Q7b (task #5705; FD 8 since task 8624): --assume-lane-lock-held must leave
# the CALLER's lock ALONE. seed drops a lane lock it acquired with
# lane_lock_release (an explicit `flock -u 8`) from an EXIT trap installed ONLY
# on its acquire path, and lane_lock_release keys only on the lib's owner
# record (scripts/lib_lane_lock.sh, LANE-LOCK RELEASE CONTRACT). Without those
# guards an `--assume-lane-lock-held` run would unlock a descriptor it
# INHERITED — releasing the caller's lock and re-opening the very inv.2
# clobber window --lane-lock exists to close. That is strictly worse than the
# bug being fixed, so it gets its own pinned test.
#
# MUTATION NOTE (R7): Q7b reds when release is unconditional, i.e. when
# lane_lock_release ignores the owner record AND seed's trap runs on every
# path. Per-guard measured rows: the message of the task 8624 commit "seed
# acquires, releases and asserts the lane lock through lib_lane_lock.sh".
#
# WHY Q7 ABOVE DOES NOT COVER THIS: Q7 holds the lock in a BACKGROUNDED
# SUBSHELL (`( flock -x 9 ... ) 9>"$LOCK" &`), so its descriptor belongs to
# that subshell and seed never inherits it — an unguarded `flock -u 8` inside
# seed would find FD 8 unopened and change nothing observable. The REAL shape
# of thin --reseed / gc reclaim is the caller holding the lock on FD 8 in the
# very process that execs seed, so Q7b holds it HERE, in the test shell, and
# lets run_helper_real's plain `bash "$SCRIPT"` child inherit it exactly as
# thin's would.
#
# The setup's `flock -n 8` stays the CONTINUATION line of its assert:
# tests/infra/test_flock_detached_fork_guard.sh's real-tree scan reads this
# file, and a standalone flock on an FD this file opens, upstream of its
# detached jobs, would be an acquire site there.
#
# The probe MUST be a separate process: flock is per-open-file-description, so
# a probe run inside this shell would see our own lock and succeed regardless.
#
# REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 (foreground trash rm) is load-bearing for
# DETERMINISM here, and is not the property under test: with the default async
# rm, seed forks a detached rm whose child transiently holds a dup of THIS
# SHELL's OFD 8 until its _close_inherited_fds runs — so the final "probe now
# succeeds" control
# below would race it exactly the way #5705's production bug races acquire_lane.
# Forcing the rm foreground leaves zero detached children, so the control is a
# clean two-way detector rather than a second copy of the race.
Q_LANE12B="$(make_isolated_lane Q-lane12b)"
mkdir -p "$Q_LANE12B/target"
echo "sentinel content" > "$Q_LANE12B/target/SENTINEL.txt"

Q_LOCK12B="${Q_LANE12B}.lock"
_TMPDIRS+=("$Q_LOCK12B")
touch "$Q_LOCK12B"

# _q7b_probe_refused / _q7b_probe_acquired: the Q4 probe form, wrapped so the
# assert lines stay readable. Both spawn a SEPARATE process (see above).
_q7b_probe_acquired() { bash -c 'exec 8>"$1"; flock -n 8' _ "$1"; }
_q7b_probe_refused()  { ! _q7b_probe_acquired "$1"; }

exec 8>"$Q_LOCK12B"
assert "Q7b-setup: the TEST SHELL itself holds the lane lock on FD 8 (thin --reseed's and gc reclaim's real shape, unlike Q7's backgrounded subshell)" \
    flock -n 8

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 \
    run_helper_real "$Q_BASE" "$Q_LANE12B" --fresh-checkout --assume-lane-lock-held

assert "Q7b: --assume-lane-lock-held with the caller's lock INHERITED on FD 8 → exit 0 (seed skipped its own acquire)" \
    test "$RC" -eq 0
assert "Q7b: seed does NOT announce a lane-lock release it does not own (marker absent from stderr)" \
    bash -c '! printf "%s\n" "$1" | grep -q "explicit flock -u before exit"' _ "$ERR_OUT"
assert "Q7b: the CALLER'S LOCK SURVIVED seed — a separate-process probe still cannot acquire it" \
    _q7b_probe_refused "$Q_LOCK12B"

exec 8>&-
assert "Q7b: ... and that same probe SUCCEEDS once the test shell drops FD 8 (a detector, not a constant refusal)" \
    _q7b_probe_acquired "$Q_LOCK12B"

# ── LH-B2/LH-B3 (task 8624, S20 L1 boundaries B2/B3; the LH- prefix keeps
# them apart from Block B's RUSTFLAGS B1-B3 in test_seed_warm_lane_guards.sh):
# --assume-lane-lock-held is
# VERIFIED, not trusted. A caller that claims a hold it does not have must not
# get a reseed: seed checks with lane_lock_assert_held BEFORE any target
# mutation and refuses with exit 70 and a `LANE_LOCK_NOT_HELD:` line
# (dark-factory maps 70 to FAULT). LH-B2: the lock file exists but nobody
# holds it. LH-B3: there is no lock file at all, and the check must not create
# one (A1). ─────────────────────────────────────────────────────────────────
Q_LANE_B2="$(make_isolated_lane Q-laneB2)"
mkdir -p "$Q_LANE_B2/target"
echo "sentinel content" > "$Q_LANE_B2/target/SENTINEL.txt"
Q_LOCK_B2="${Q_LANE_B2}.lock"
_TMPDIRS+=("$Q_LOCK_B2")
touch "$Q_LOCK_B2"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE_B2" --fresh-checkout --assume-lane-lock-held

assert "LH-B2: --assume-lane-lock-held with an UNHELD lock → exit 70" \
    test "$RC" -eq 70
assert "EXC-c: --assume-lane-lock-held with no holder exits LANE_LOCK_NOT_HELD ($(_exc_code LANE_LOCK_NOT_HELD))" \
    test "$RC" -eq "$(_exc_code LANE_LOCK_NOT_HELD)"
assert "LH-B2: stderr carries LANE_LOCK_NOT_HELD:" \
    bash -c 'printf "%s\n" "$1" | grep -qF "LANE_LOCK_NOT_HELD:"' _ "$ERR_OUT"
assert "LH-B2: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "LH-B2: sentinel file in <lane>/target still present (lane NOT touched)" \
    test -f "$Q_LANE_B2/target/SENTINEL.txt"
assert "LH-B2: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

Q_LANE_B3="$(make_isolated_lane Q-laneB3)"
mkdir -p "$Q_LANE_B3/target"
echo "sentinel content" > "$Q_LANE_B3/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE_B3" --fresh-checkout --assume-lane-lock-held

assert "LH-B3: --assume-lane-lock-held with NO lock file → exit 70" \
    test "$RC" -eq 70
assert "LH-B3: stderr carries LANE_LOCK_NOT_HELD:" \
    bash -c 'printf "%s\n" "$1" | grep -qF "LANE_LOCK_NOT_HELD:"' _ "$ERR_OUT"
assert "LH-B3: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "LH-B3: the check did NOT create the lock file" \
    bash -c '[ ! -e "$1.lock" ]' _ "$Q_LANE_B3"
assert "LH-B3: sentinel file in <lane>/target still present (lane NOT touched)" \
    test -f "$Q_LANE_B3/target/SENTINEL.txt"

# ── Q8: --assume-lane-lock-held + --lane-lock is a CONTRADICTION → usage error
# (exit 2). --lane-lock says "acquire the lane lock yourself"; --assume-lane-lock-held
# says "the caller already holds it, do NOT acquire" — passing both is caller
# confusion, rejected loudly (naming BOTH flags) rather than silently picking a
# precedence. No held lock needed; rejected before any target mutation. ───────
Q_LANE13="$(make_isolated_lane Q-lane13)"
mkdir -p "$Q_LANE13/target"
echo "sentinel content" > "$Q_LANE13/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE13" --fresh-checkout --lane-lock --assume-lane-lock-held

assert "Q8: --lane-lock + --assume-lane-lock-held → exit 2 (usage error)" \
    test "$RC" -eq 2
assert "Q8: stderr names --lane-lock (the contradiction names both flags)" \
    bash -c 'printf "%s\n" "$1" | grep -q -- "--lane-lock"' _ "$ERR_OUT"
assert "Q8: stderr names --assume-lane-lock-held (the contradiction names both flags)" \
    bash -c 'printf "%s\n" "$1" | grep -q -- "--assume-lane-lock-held"' _ "$ERR_OUT"
assert "Q8: sentinel file in <lane>/target still present (no target mutation)" \
    test -f "$Q_LANE13/target/SENTINEL.txt"
assert "Q8: cp NEVER invoked (rejected before any mutation)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# ── Q9: fail-safe DEFAULT queues under WAIT=unlimited — lock HELD,
# --fresh-checkout but NO --lane-lock + REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited
# → the default-acquired lane lock BLOCKS until the live consumer releases
# (never refuses), then reseeds. Pairs with Q3 (refuse at WAIT=0): together they
# pin "refuse OR queue rather than clobber" for the no-`--lane-lock` acquire path
# (the esc-5214 regression). Mirrors Q5d's backgrounded-seed + done-marker
# pattern, but WITHOUT --lane-lock (the lock is now default-on). ──────────────
Q_LANE11="$(_q_sentinel_lane 11)"
_q_hold_lane_lock "$Q_LANE11"
Q_LOCK11="$Q_HELD_LOCK"

# Run seed in the BACKGROUND -- with WAIT=unlimited and the lock held it must
# block until the holder below is killed. Completion signal is a done-marker
# file (touched only after run_helper_real returns), NOT PID liveness (a
# finished-but-unreaped bg job is a zombie whose PID `kill -0` still succeeds).
Q_DONE11="${Q_LANE11}.done-marker"
_TMPDIRS+=("$Q_DONE11" "${Q_DONE11}.rc" "${Q_DONE11}.out")

# REAL_STUB_DIR staleness guard (task #5633 code review) -- see the
# identical comment at Q5d/Q_LANE8 above: a reset made inside
# run_helper_real cannot reach the main shell from inside this backgrounded
# subshell, so it has to happen here instead.
REAL_STUB_DIR=""

reset_calls
(
    RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited \
        run_helper_real "$Q_BASE" "$Q_LANE11" --fresh-checkout
    printf '%s' "$RC" > "${Q_DONE11}.rc"
    printf '%s' "$OUT" > "${Q_DONE11}.out"
    touch "$Q_DONE11"
) &
Q_SEED11_PID=$!
_BGPIDS+=("$Q_SEED11_PID")

# Same causal barrier as Q5d: observe seed queued on the lane lock first.
assert "Q9-setup: the backgrounded 'unlimited' seed is QUEUED on the lane lock (a blocked flock waiter on ${Q_LOCK11} is listed in /proc/locks)" \
    holder_wait_until_waiter_queued "$Q_LOCK11" 150
assert "Q9: WAIT=unlimited + no --lane-lock is still BLOCKED while the lock is held (no done-marker yet)" \
    bash -c '[ ! -e "$1" ]' _ "$Q_DONE11"
assert "Q9: sentinel survives while blocked (no clobber yet)" \
    test -f "$Q_LANE11/target/SENTINEL.txt"

# Release the holder; the queued seed should now acquire the lock and reseed.
_q_release_lane_lock

holder_wait_for_marker "$Q_DONE11" 150
wait "$Q_SEED11_PID" 2>/dev/null || true

Q9_RC="$(cat "${Q_DONE11}.rc" 2>/dev/null || echo "unset")"
Q9_OUT="$(cat "${Q_DONE11}.out" 2>/dev/null || echo "")"

assert "Q9: after the holder releases, the queued seed completes with exit 0 (got '${Q9_RC}')" \
    test "$Q9_RC" -eq 0
assert "Q9: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE11/target"'" ]' _ "$Q9_OUT"
assert "Q9: sentinel GONE (target replaced from base after unblocking, queued-then-clobbered)" \
    bash -c '[ ! -e "'"$Q_LANE11/target/SENTINEL.txt"'" ]'
assert "Q9: base_artifact.a present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE11/target/debug/base_artifact.a"

# ── Q10: scoping guard — the fail-safe default acquire is SCOPED to
# --fresh-checkout (|| explicit --lane-lock) and DOES NOT extend to bare
# --reset-in-place — the B13 control arm, with no production pool caller since
# dark_factory:5380 (seed-warm-lane.sh gates its default acquire on
# `[ -n "$FRESH_CHECKOUT" ] || [ -n "$LANE_LOCK_OPT" ]`, deliberately NOT
# $RESET_IN_PLACE; the PRD keeps --lane-lock the explicit opt-in for the
# reset-in-place arm).
# Production inv.11 exclusivity does not rest on this default for either pool
# acquire (DF's outer flock holds it): PRD §9.5 inv.11, 2026-09-11 amendment.
# Q6a/Q6b exercise reset-in-place WITH --lane-lock, and
# E1 (test_seed_warm_lane_mtime.sh) and H3a (test_seed_warm_lane_build_dir.sh)
# exercise reset-in-place with NO held lock — so a leak of the default-on
# acquire into reset-in-place would silently pass every case above. Q10 pins it
# directly: a live consumer HOLDS ${LANE}.lock (_q_hold_lane_lock's backgrounded
# flock -x holder) and seed runs --reset-in-place WITHOUT --lane-lock/--assume-lane-lock-held
# on an EMPTY lane (Q6b's success-path fixture — reset-in-place refuses a
# non-empty target). Because reset-in-place does NOT default-acquire, the held
# lock is simply ignored and seed proceeds (RC 0, cp ran); if the default acquire
# leaked into reset-in-place this would instead refuse with exit 75. ───────────
Q_LANE14="$(make_isolated_lane Q-lane14)"

_q_hold_lane_lock "$Q_LANE14"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE14" --reset-in-place
# NOTE: no --lane-lock and no --assume-lane-lock-held -- bare --reset-in-place
# must NOT default-acquire, so the held lock above is ignored.

assert "Q10: reset-in-place + lock HELD + no --lane-lock → exit 0 (default acquire is NOT scoped to reset-in-place; not 75)" \
    test "$RC" -eq 0
assert "Q10: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE14/target"'" ]' _ "$OUT"
assert "Q10: base_artifact.a present in <lane>/target (reset-in-place clone from base ran despite the held lock)" \
    test -f "$Q_LANE14/target/debug/base_artifact.a"
assert "Q10: cp invoked with --reflink=always (reset-in-place proceeded, not refused)" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

_q_release_lane_lock

# ── Q11: --distinct-lock-refusal-rc — the lane-lock refusal gets its OWN exit
# code, distinct from EX_TEMPFAIL 75 (task 5568). ───────────────────────────
#
# The contract and its rationale live in ONE place —
# docs/prds/warm-lane-pool-cow-seeding.md §9.5 inv.11 ("Refusal signal") — and
# are deliberately not restated here (G7). These cases pin the runtime
# BEHAVIOUR: the exit code with and without the flag, on both refusal arms,
# and the paths where the flag must be inert.
#
# The flag string is spelled once here and reused by every case below.
Q11_FLAG="--distinct-lock-refusal-rc"
# The stderr marker Q13 pins, hoisted here because Q11c doubles as Q13's
# non-vacuity control (the token must be ABSENT on a success run).
Q_CONTENDED_TOKEN="LANE_LOCK_CONTENDED"

# Q11a: lock HELD + the flag → 77, and the refusal is otherwise IDENTICAL to
# Q1 (fail-closed stdout, lane not clobbered, no clone attempted). The flag
# selects a code; it must not weaken the guard the code reports.
Q_HELD_LANE="$(_q_sentinel_lane q11a)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q11a: lock held + --distinct-lock-refusal-rc → exit 77 (lock contention), NOT 75 (disk pressure)" \
    test "$RC" -eq 77
assert "EXC-c: a contended lock under --distinct-lock-refusal-rc exits LANE_LOCK_CONTENDED ($(_exc_code LANE_LOCK_CONTENDED))" \
    test "$RC" -eq "$(_exc_code LANE_LOCK_CONTENDED)"
assert "Q11a: STDOUT is EMPTY (fail-closed, no path emitted — the flag does not weaken the guard)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "Q11a: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
assert "Q11a: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
_q_release_lane_lock

# Q11b: COMPAT PIN — the SAME fixture and the SAME held lock as Q11a, with the
# flag ABSENT → 75, unchanged. This assertion must stay green FOREVER: it is
# what keeps an unpatched dark-factory on today's exact behaviour, and hence
# what makes either landing order safe. Read as a differential against Q11a,
# it also proves the flag is the SOLE cause of the rc change (nothing else in
# this invocation differs).
Q_HELD_LANE="$(_q_sentinel_lane q11b)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock
# NOTE: no --distinct-lock-refusal-rc above -- that omission IS the test.

assert "Q11b: COMPAT PIN — lock held, flag ABSENT → exit 75 unchanged (an unpatched dark-factory sees today's behaviour)" \
    test "$RC" -eq 75
assert "EXC-c: a contended lock by default exits LANE_LOCK_REFUSED ($(_exc_code LANE_LOCK_REFUSED))" \
    test "$RC" -eq "$(_exc_code LANE_LOCK_REFUSED)"
assert "Q11b: COMPAT PIN — sentinel survives (default refusal path otherwise unchanged)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
_q_release_lane_lock

# Q11c: the flag NEVER perturbs the success path — lock FREE + the flag → 0
# and the ordinary resolved-path stdout, exactly as Q2. A code that only names
# a refusal must be invisible when there is no refusal.
#
# This case also carries Q13's NON-VACUITY control: the LANE_LOCK_CONTENDED
# token must be ABSENT here. Without it, every token assertion in Q13 would
# still pass if the token were printed unconditionally at startup, which would
# make `grep LANE_LOCK_CONTENDED` a constant rather than a detector. Same
# fixture, same invocation — one extra assertion rather than a second lane.
Q_LANE17="$(make_isolated_lane Q-lane17)"
mkdir -p "$Q_LANE17/target"
echo "sentinel content" > "$Q_LANE17/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE17" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q11c: flag + lock FREE → exit 0 (the flag never perturbs the success path)" \
    test "$RC" -eq 0
assert "Q11c: flag + lock FREE → STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE17/target"'" ]' _ "$OUT"
assert "Q11c: flag + lock FREE → clone from base actually ran" \
    test -f "$Q_LANE17/target/debug/base_artifact.a"
assert "Q11c: NON-VACUITY for Q13 — the $Q_CONTENDED_TOKEN token is ABSENT on the success path (a detector, not a constant)" \
    bash -c '! printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"

# Q11d/Q11f: the flag is ACCEPTED-BUT-INERT — never a usage error —
# wherever seed acquires no lock and no refusal arm is reachable. The usage
# text and §9.5 inv.11 both invite dark-factory to pass it UNCONDITIONALLY
# rather than replicating seed's internal mode logic; these two cases pin
# each path that promise covers, so a future tightening cannot silently turn a
# DF invocation into a hard exit-2 fault.
#
# (Contrast Q8: --assume-lane-lock-held + --lane-lock IS a usage error, because
# those two make CONTRADICTORY assertions about who holds the lock; this flag
# only selects a code for an outcome that may not occur.)

# Q11d: under --assume-lane-lock-held, with another process holding the lock.
# NOT a usage error (exit 2) and NOT a refusal (75/77): exit 0. The holder is
# BACKGROUNDED (Q7's shape), so seed does not inherit FD 9 — and
# --assume-lane-lock-held makes seed skip its own acquire anyway.
Q_HELD_LANE="$(_q_sentinel_lane q11d)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --assume-lane-lock-held "$Q11_FLAG"

assert "Q11d: flag + --assume-lane-lock-held (lock held elsewhere) → exit 0 — accepted-but-inert, NOT a usage error (2) and NOT a refusal (75/77)" \
    test "$RC" -eq 0
assert "Q11d: flag + --assume-lane-lock-held → STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_HELD_LANE/target"'" ]' _ "$OUT"
assert "Q11d: flag + --assume-lane-lock-held → stderr carries NO unknown-argument complaint" \
    bash -c '! printf "%s\n" "$1" | grep -qiE "unknown|unrecognized"' _ "$ERR_OUT"
_q_release_lane_lock

# Q11f: under REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited, where seed blocks until
# acquired and neither refusal arm exists — so $LANE_LOCK_REFUSAL_RC is
# computed but never reachable.
Q_LANE_Q11F="$(make_isolated_lane Q-lane-q11f)"
mkdir -p "$Q_LANE_Q11F/target"
echo "sentinel content" > "$Q_LANE_Q11F/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited \
    run_helper_real "$Q_BASE" "$Q_LANE_Q11F" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q11f: WAIT=unlimited + the flag, lock FREE → exit 0 (inert; no refusal arm is reachable)" \
    test "$RC" -eq 0
assert "Q11f: WAIT=unlimited + the flag → STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE_Q11F/target"'" ]' _ "$OUT"

# ── Q12: the SAME rc contract on the BOUNDED-QUEUE timeout arm (task 5568).
# Q11 covers the flock -n immediate refusal; this covers flock -w N timing
# out. Both arms share ONE rc — identical cause, identical remediation; see
# §9.5 inv.11 for why splitting them would be wrong. ───────────────────────

# Q12a: lock HELD + WAIT=1 + the flag → 77 after the bounded wait elapsed.
# The SECONDS check is a plain LOWER bound (-ge, never -le/-lt): it proves the
# run queued rather than refusing instantly like Q11a, and it cannot flake,
# because a slower host only ever makes an elapsed queued wait LONGER.
# (tests/infra/test_no_new_wallclock_upper_bounds.sh flags -le/-lt time
# comparisons for exactly this reason — same idiom and rationale as Q5a.)
Q_HELD_LANE="$(_q_sentinel_lane q12a)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
SECONDS=0
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"
Q12A_WAITED_S=$SECONDS

assert "Q12a: queue timeout + --distinct-lock-refusal-rc → exit 77 (same rc as the flock -n arm; one cause, one code)" \
    test "$RC" -eq 77
assert "Q12a: bounded wait actually elapsed (queued, not an instant refuse like Q11a)" \
    test "$Q12A_WAITED_S" -ge 1
assert "Q12a: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
assert "Q12a: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
_q_release_lane_lock

# Q12b: COMPAT PIN for the queue arm — same fixture, same WAIT=1, flag ABSENT
# → 75 unchanged. Q11b's guarantee, extended to the second refusal arm: both
# arms must keep today's default so an unpatched dark-factory is unaffected.
Q_HELD_LANE="$(_q_sentinel_lane q12b)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock
# NOTE: no --distinct-lock-refusal-rc above -- that omission IS the test.

assert "Q12b: COMPAT PIN — queue timeout, flag ABSENT → exit 75 unchanged" \
    test "$RC" -eq 75
assert "Q12b: COMPAT PIN — sentinel survives (default queue-refusal path otherwise unchanged)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
_q_release_lane_lock

# ── Q13: the OPERATOR-facing half of the discriminant — the stable, machine-
# greppable LANE_LOCK_CONTENDED marker on stderr, emitted by BOTH refusal arms
# UNCONDITIONALLY (task 5568). Why the token exists and why it is ungated:
# §9.5 inv.11, not restated here (G7). ─────────────────────────────────────
#
# NOT redundant with Q11/Q12, which own the rc contract: these cases assert
# only the token, on the two arms x flag-absent/flag-present. The token also
# UNIFIES the arms, whose prose otherwise diverges ("held by a live consumer"
# vs "still held ... after waiting Ns") with no shared grep. Non-vacuity — the
# token must be ABSENT on a success run — is pinned by Q11c.

# Q13a: flock -n refusal, flag ABSENT → the token is present. This is the case
# that matters most: it is the UNPATCHED-FLEET configuration, where the rc is
# still the ambiguous 75 and the token is the ONLY discriminant.
Q_HELD_LANE="$(_q_sentinel_lane q13a)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock

assert "Q13a: flock -n refusal, flag ABSENT → stderr carries the $Q_CONTENDED_TOKEN marker (the ONLY discriminant on an unpatched fleet)" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

# Q13b: flock -w timeout refusal, flag ABSENT → the SAME token, so one grep
# catches both arms despite their divergent prose.
Q_HELD_LANE="$(_q_sentinel_lane q13b)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock

assert "Q13b: queue-timeout refusal emits the SAME $Q_CONTENDED_TOKEN token (one grep catches BOTH arms)" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

# Q13c: both arms WITH the flag → the token is STILL present, i.e. it is
# unconditional rather than an artifact of the new code path. (The rc under
# the flag is Q11a's/Q12a's contract, not re-asserted here.)
Q_HELD_LANE="$(_q_sentinel_lane q13c1)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q13c: flock -n refusal WITH the flag → the $Q_CONTENDED_TOKEN token is STILL present (unconditional, not gated on the flag)" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

Q_HELD_LANE="$(_q_sentinel_lane q13c2)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q13c: queue-timeout refusal WITH the flag → the $Q_CONTENDED_TOKEN token is STILL present on the queue arm too" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

# ── R4: end-to-end coverage — the structural detector must have observed the
# two run_helper_real invocations made from inside a backgrounded ( ... ) &
# subshell: Q5d's Q_LANE8 and Q9's Q_LANE11. These are the ONLY two such
# sites in the file — every other `( ... ) &` in Block Q is a
# `( flock -x 9 && touch ... && sleep 300 ) 9>"$LOCK" &` lock-holder, not a
# seed run. $Q_LANE8/$Q_LANE11 are assigned in the MAIN shell (Block Q, in
# the Q5d/Q9 fixture setup, before their respective backgrounded subshells)
# via make_isolated_lane, so both are in scope here. Asserted against
# _REAL_LANES_FILE, the observation log every run_helper_real invocation
# appends to via _note_real_lane (including from inside Q5d/Q9's backgrounded
# subshells, now that the log is file-backed rather than an array). The
# ${_REAL_LANES_FILE:-/nonexistent} fallback is defensive only — it keeps this
# a plain assert FAILURE rather than an unbound-variable abort under set -u if
# the variable were ever undefined. grep -Fxq matches the lane path literally
# and as a whole line. ───────────────────────────────────────────────────────
assert "R4: the structural detector observed the run_helper_real invocations made from inside a backgrounded subshell (Q5d/Q9)" \
    bash -c 'grep -Fxq -- "$2" "$1" && grep -Fxq -- "$3" "$1"' _ "${_REAL_LANES_FILE:-/nonexistent}" "$Q_LANE8" "$Q_LANE11"

test_summary
