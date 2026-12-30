#!/usr/bin/env bash
# scripts/lib_lane_lock.sh — The per-lane warm-lane mutex, owned in one place.
#
# `<worktree_base>/<lane>.lock` is ONE inode per lane, per host: the mutex
# that serialises every consumer of a warm lane (inv.2, one consumer per lane
# at a time). This lib owns all of it: the path derivation, the exclusive
# acquire/release on one fixed FD, the shared read-only probe, and the
# held-assertion built on that probe. No reify script derives the path or
# opens the lock FD itself (adoption-ratchet rows lane-lock-path-construction
# and lane-lock-exec-open hold that at zero).
#
# The probe had TWO independent implementations until task 5738, and they
# disagreed about what a degraded measurement means. Its callers:
#
#   scripts/warm-lane-audit.sh       (`_probe_live`, feeding the `live=` field)
#   scripts/warm-lane-lock-guard.sh  (`_probe`, feeding the BUSY sentinel)
#
# CONSTANTS:
#   LANE_LOCK_FD=8
#       The ONE descriptor every acquirer holds the lane lock on. Bash cannot
#       open a numbered FD from a variable without `eval`, so the statements
#       below spell 8 literally (which also keeps them visible to
#       tests/infra/test_flock_detached_fork_guard.sh); this constant is the
#       published name, and test_lane_lock_probe.py pins it against the FD the
#       acquire really holds.
#
# FUNCTIONS (defined when sourced):
#   lane_lock_path <lane_dir>
#       Prints `<lane_dir>.lock`, the lane's SIBLING (one trailing slash is
#       stripped first, so it is never a path inside the lane). The ONLY
#       reify-side derivation of the path. It must name the same inode as
#       dark-factory's verify_cancel.py::lane_lock_path
#       (`lane_dir.with_name(lane_dir.name + '.lock')`), or the mutex is two
#       mutexes.
#
#   lane_lock_acquire <lane_dir> <wait>
#       Opens lane_lock_path's file for writing on LANE_LOCK_FD (creating it)
#       and takes an EXCLUSIVE flock on it. <wait> is `0` (non-blocking),
#       a non-negative integer N (bounded: flock -w N), or exactly `unlimited`
#       (block until acquired). Returns:
#         0  — held on FD 8 until lane_lock_release (or process exit).
#         75 — contended: a live consumer holds it (immediately for 0, still
#              after N seconds otherwise). Prints ONE `LANE_LOCK_CONTENDED:`
#              line naming the lock to stderr; FD 8 is closed again.
#         64 — <wait> is malformed. Nothing is opened or created.
#         1  — anything else: a lock already acquired by this shell (one lock
#              per shell — re-opening FD 8 would close, and so release, the
#              first lock), flock missing, the lock file unopenable, or flock
#              failing with a status other than the -E conflict status.
#       Never aborts a `set -e` caller. Each caller maps the rc onto its OWN
#       exit contract (seed's 75/77 refusal, thin's 75, gc's preserve).
#
#   lane_lock_release
#       Drops the lock lane_lock_acquire took IN THIS SHELL: `flock -u 8`,
#       which unlocks the whole open file description (so every dup a forked
#       child still holds lets go too), then closes FD 8. A no-op when this
#       shell ($BASHPID) did not acquire through the lib: nothing held, already
#       released, a subshell of the acquirer, or a lock inherited from a
#       caller. Keys ONLY on the lib-private owner record, never on FD 8's
#       state or the lock's. Always returns 0, so it is safe inside an EXIT
#       trap under `set -e`. Why it exists: LANE-LOCK RELEASE CONTRACT below.
#
#   lane_lock_probe <lock_path> [<flock_bin>]
#       Takes a non-blocking SHARED flock on an EXISTING lock file and reports
#       whether an exclusive holder occupies it. flock_bin defaults to `flock`.
#       Sets LANE_LOCK_PROBE_STATE  — IDLE | BUSY | UNMEASURABLE
#       Sets LANE_LOCK_PROBE_DETAIL — reason string; EMPTY unless UNMEASURABLE
#       ALWAYS returns 0: every failure it can encounter is a degradation to
#       be reported, not an abort, and both callers run under `set -e`.
#
#   lane_lock_assert_held <lane_dir>
#       lane_lock_probe on lane_lock_path's output (so A1 holds: it never
#       creates the lock or its parent), mapped to a verdict for a caller that
#       was TOLD it runs under a lock someone else took
#       (seed --assume-lane-lock-held):
#         0 — BUSY: some process holds the lock exclusively.
#             Sets LANE_LOCK_ASSERT_DETAIL to ''.
#         1 — anything else. LANE_LOCK_ASSERT_DETAIL says which: the lock file
#             does not exist, nobody holds it exclusively, or the probe's own
#             UNMEASURABLE reason.
#       Also overwrites LANE_LOCK_PROBE_STATE / _DETAIL. The probe opens a
#       FRESH open file description, so a lock the caller holds on its own
#       inherited FD 8 contends with it and reads as held. ACCEPTED GAP: that
#       proves SOME process holds the lock exclusively, not that the caller
#       does; flock exposes no holder identity to check against.
#
# The flock binary is a PARAMETER, not a knob read here. Each caller keeps its
# own documented test seam (REIFY_WARM_LANE_LOCK_GUARD_FLOCK,
# REIFY_WARM_LANE_AUDIT_FLOCK) and passes the resolved value in, so this lib
# is a pure function of (lock_path, flock_bin) with no ambient input and two
# independent CLIs stay uncoupled.
#
# INVARIANTS OF THE READ-ONLY SIDE (lane_lock_probe, and lane_lock_assert_held
# built on it), carried here because they are properties of the MEASUREMENT and
# are identical for every caller (normative statements: seam doc §3 —
# docs/design/merge-verify-lane-dispatch-seam.md). They do not bind the acquire
# side, which must create and exclusively lock the file:
#   A1 — NON-MUTATING. Read-only open on an EXISTING path. Never creates,
#        truncates, or changes the lock file or its parent: no `>`-open, no
#        `>>`-open, no `touch`, no `mkdir`, and deliberately NOT the
#        `flock <file> <cmd>` convenience form.
#   A2 — SHARED, non-blocking, released at once. `-s`, not `-x`: every real
#        lane consumer holds an EXCLUSIVE flock while live, so a shared request
#        still detects it, but two readers never contend with each other. A
#        point-in-time sample by nature.
#
# A3 — THE FAIL DIRECTION OF THE READ-ONLY SIDE — IS DELIBERATELY *NOT* HERE.
# It belongs to the CONSUMER, and the two probe consumers are genuinely
# opposite (guard OPEN, audit CLOSED), which is why UNMEASURABLE exists at all:
# ONE measurement, mapped by each caller in a single `case` arm. WHY each
# direction is right for its own consumer is seam doc §3's to say, and is
# stated only there.
#
# THE -E 124 RATIONALE: `flock -n` (and `flock -w`) returns a bare 1 on
# contention, which is indistinguishable from "flock itself failed" — and
# reading a tool fault as contention is a false BUSY for the probe, and a
# wiring fault disguised as a benign "another consumer" refusal for the
# acquire. A distinct status separates the two; LANE_LOCK_PROBE_CONFLICT_RC is
# chosen ONLY to be DISTINGUISHABLE FROM THAT BARE 1, and is consumed
# EXCLUSIVELY within this lib — passed to `flock -E` by both lane_lock_probe
# and lane_lock_acquire and compared against a few lines later in each. It matches dark-factory's
# current _SEED_WARM_LANE_LOCK_TIMEOUT_RC by CONVENTION (both echo timeout(1)'s
# 124), NOT by coupling: DF never observes this value and this lib never
# observes DF's flock rc, so a DF retune leaves this entirely correct and must
# NOT be chased here. Reasoning: seam doc §3.
#
# ACQUIRER-COUNT-AGNOSTIC: this probe detects ANY exclusive holder and encodes
# no acquirer count, cardinality or identity whatsoever. How many dark-factory
# sites acquire this inode family is seam doc §1's to state, and it has already
# moved once (four -> five); nothing here tracks it, so there is no number in
# this probe that CAN drift from a consumer's header.
#
# ══ LANE-LOCK RELEASE CONTRACT (task #5705) ══════════════════════════════════
#
# THIS BLOCK IS THE SINGLE SOURCE OF TRUTH for the mechanism and for the
# measured rates. Every other site that touches the lane lock's release (the
# callers' headers and help text, seed's detached background jobs,
# tests/infra/test_seed_lane_lock_release_soak.sh, tests/infra/README.md)
# carries a ONE-LINE POINTER here, never a copy of the argument or of the
# numbers, so re-measuring (which the soak harness exists to make easy) edits
# one place (the house G7 no-lockstep-duplication rule).
#
# WHY AN EXPLICIT LOCK_UN AND NOT JUST PROCESS EXIT / `exec 8>&-`: a flock is
# attached to the OPEN FILE DESCRIPTION, not to the descriptor. seed's
# detached background jobs (the orphan sweep and the reseed-trash rm) close
# every inherited descriptor, INCLUDING the lane lock's, via seed-warm-lane.sh's
# `_close_inherited_fds` in the forked CHILD, AFTER the fork, so between fork()
# and that close the child holds a dup of this very OFD and the exclusive lock
# is STILL HELD, even once the acquiring process has exited. A consumer probing
# the instant seed exits then sees a held lock, and acquire_lane's default is a
# non-blocking `flock -n` (refusing with seed's LANE_LOCK_REFUSAL_RC: 75
# EX_TEMPFAIL by default, 77 under --distinct-lock-refusal-rc), so it is
# spuriously refused. The refusal is spurious EITHER WAY: #5568's rc only makes
# a real refusal legible, it does not make this window benign. `flock -u` on
# any descriptor referring to the OFD drops the lock for every process holding
# a dup, which closes the window; closing our own descriptor provably does not.
# Measured on a 32-core host under 24 busy-spin workers, when seed still held
# the lock on FD 9 (the FD number does not enter the mechanism), held-after-exit
# over 200 trials: the child's close alone 16/200, plus the parent's close
# 14/200, plus the parent's `flock -u` 0/200.
#
# WHY AN EXIT TRAP AND NOT A STATEMENT AT THE SUCCESS TAIL: a tail statement is
# unreachable the moment the caller aborts after acquiring. In seed, the hard
# reflink error, the same-FS check, and every `set -euo pipefail` abort in the
# mid-run find walks / the _assert_delta_newer_than_build_outputs
# post-condition are all DOWNSTREAM of the orphan sweep that has already forked
# a detached child, so they carry the identical race.
# (test_seed_warm_lane_lock.sh Q4e pins that failure-path coverage.)
#
# SIGNAL COVERAGE, i.e. what "every exit path" does and does not include: an
# EXIT trap covers signal death too, for TERM/INT/HUP. That is bash's
# documented termsig_handler behaviour: on a terminating signal bash runs the
# EXIT trap FIRST and only then re-raises the signal against itself, so the
# exit status stays signal-accurate. Measured directly against this release
# shape (parent holds the lock, a live child holds a dup of the OFD and never
# closes it, probe fires after the parent is gone), for both a
# foreground-child and a builtin-loop victim: TERM -> trap ran, rc 143, lock
# FREE; INT -> trap ran, rc 130, lock FREE; HUP -> trap ran, rc 129, lock FREE;
# KILL -> trap did NOT run, lock HELD. So SIGKILL is the ONE uncovered case,
# and it is uncoverable in principle: no userspace release can run. Its
# residual exposure is the same fork window described above and no wider: the
# kernel closes FD 8, and only a detached child forked microseconds earlier can
# still be holding a dup; in the dominant real shapes (systemd stop, an
# orchestrator tearing down a cgroup, Ctrl-C on a pipeline) the signal reaches
# the whole process group, so that child dies with us.
# REJECTED ALTERNATIVE: `trap <release> EXIT INT TERM HUP` explicitly. It is
# redundant given the above, and it would be actively harmful. Installing a
# handler for a terminating signal switches bash from "die now" to its
# DEFERRED-trap semantics (a trapped signal received while a foreground
# command runs is not delivered until that command completes), so a SIGTERM
# arriving during seed's multi-GB `cp -a` clone or a whole-tree `find` walk
# would be ignored for the duration, blowing through an orchestrator stop
# window that today kills seed promptly.
#
# WHY THE TRAP IS INSTALLED ONLY ON THE ACQUIRE PATH, AND WHY RELEASE KEYS
# ONLY ON THE OWNER RECORD (R7 M1): a caller that lets the lib acquire installs
# its EXIT trap ONLY in the branch where lane_lock_acquire returned 0, never
# under --assume-lane-lock-held. On that path FD 8 is INHERITED from the caller
# (thin --reseed, warm-lane-gc.sh reclaim): an unguarded `flock -u 8` would
# release the CALLER's lock, strictly worse than the bug being fixed. The
# acquire-path-only trap makes that structurally impossible (on the
# inheritance path the trap does not exist at all; test_seed_warm_lane_lock.sh Q7b
# pins it), and lane_lock_release's owner check is the redundant second guard:
# it keys on the lib-private, non-exported $BASHPID record, never on FD 8 being
# open or locked, because an inherited FD 8 is both.
#
# Ordering note: lane_lock_acquire closes FD 8 itself on every failure, and a
# refusing caller exits before installing its trap, so a refusal never reaches
# the trap and nothing is closed twice.
# ═════════════════════════════════════════════════════════════════════════════

# Source guard — prevent double-sourcing.
if [ "${_REIFY_LIB_LANE_LOCK_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_LIB_LANE_LOCK_SH_SOURCED=1

# The would-block exit status asked of flock via -E (see the header).
LANE_LOCK_PROBE_CONFLICT_RC=124

# The one FD the lane lock is held on (see CONSTANTS in the header).
LANE_LOCK_FD=8

# The lock lane_lock_acquire took: the acquiring shell's $BASHPID and the lock
# path. Lib-private and deliberately NOT exported. Bound to $BASHPID, not a
# boolean, because a `( )` subshell or pipeline stage inherits every variable:
# a boolean would let a subshell believe it acquired the lock, and its
# `flock -u` would drop the parent's lock for the whole open file description.
# Not exported, so a child seed under --assume-lane-lock-held can never
# inherit it and release the lock its caller holds.
_REIFY_LANE_LOCK_OWNER_PID=''
_REIFY_LANE_LOCK_HELD_PATH=''

# The source-time defaults are the LOUD value, never the permissive one. A
# caller that sources this lib but never reaches lane_lock_probe must not read
# a valid-looking IDLE: that would be silently harmless for the guard (IDLE is
# already its fail direction) and the exact INVERSE of the audit's fail-CLOSED
# contract. UNMEASURABLE routes either caller to its own declared direction
# instead. lane_lock_probe resets both on entry, so no real call observes these.
LANE_LOCK_PROBE_STATE='UNMEASURABLE'
LANE_LOCK_PROBE_DETAIL='lane_lock_probe has not been called'
# Same reasoning: never the empty, held-looking value before a real call.
LANE_LOCK_ASSERT_DETAIL='lane_lock_assert_held has not been called'

lane_lock_path() {
    printf '%s\n' "${1%/}.lock"
}

lane_lock_acquire() {
    local lane_dir="$1" wait="$2" lock rc=0

    case "$wait" in
        unlimited) ;;
        ''|*[!0-9]*)
            echo "lane_lock_acquire: wait must be 0, a non-negative integer or 'unlimited' (got '$wait')" >&2
            return 64
            ;;
    esac

    if [ -n "$_REIFY_LANE_LOCK_OWNER_PID" ]; then
        echo "lane_lock_acquire: lane lock already held by this shell: $_REIFY_LANE_LOCK_HELD_PATH" >&2
        return 1
    fi

    if ! command -v flock >/dev/null 2>&1; then
        echo "lane_lock_acquire: flock is missing or not executable" >&2
        return 1
    fi

    lock="$(lane_lock_path "$lane_dir")"
    # The FD is the literal 8 (= LANE_LOCK_FD) in every statement below; see
    # CONSTANTS in the header. Never `exec 8>"$lock" 2>/dev/null`: a redirect
    # on a command-less exec is PERMANENT and would silence the caller.
    exec 8>"$lock" || {
        echo "lane_lock_acquire: cannot open the lane lock for writing: $lock" >&2
        return 1
    }

    # LANE_LOCK_PROBE_CONFLICT_RC is this lib's one would-block status, the
    # acquire's as well as the probe's despite its name (THE -E 124 RATIONALE).
    if [ "$wait" = unlimited ]; then
        flock -x 8 || rc=$?
    elif [ "$wait" = 0 ]; then
        flock -x -n -E "$LANE_LOCK_PROBE_CONFLICT_RC" 8 || rc=$?
    else
        flock -x -w "$wait" -E "$LANE_LOCK_PROBE_CONFLICT_RC" 8 || rc=$?
    fi

    if [ "$rc" -eq "$LANE_LOCK_PROBE_CONFLICT_RC" ]; then
        exec 8>&-
        if [ "$wait" = 0 ]; then
            echo "LANE_LOCK_CONTENDED: Lane lock held by a live consumer (flock -n failed): $lock" >&2
        else
            echo "LANE_LOCK_CONTENDED: Lane lock still held by a live consumer after waiting ${wait}s (flock -w timed out): $lock" >&2
        fi
        return 75
    fi
    if [ "$rc" -ne 0 ]; then
        exec 8>&-
        echo "lane_lock_acquire: flock exited $rc on $lock, which is neither acquired (0) nor would-block ($LANE_LOCK_PROBE_CONFLICT_RC)" >&2
        return 1
    fi

    _REIFY_LANE_LOCK_OWNER_PID="$BASHPID"
    _REIFY_LANE_LOCK_HELD_PATH="$lock"
    return 0
}

lane_lock_release() {
    if [ -z "$_REIFY_LANE_LOCK_OWNER_PID" ] ||
       [ "$_REIFY_LANE_LOCK_OWNER_PID" != "$BASHPID" ]; then
        return 0
    fi
    # Every command is `|| true`-guarded: a failing command inside a caller's
    # EXIT trap would abort the trap mid-way and lose the exit status. The
    # close is deliberately NOT `exec 8>&- 2>/dev/null || true`: an `exec`
    # carrying redirections and NO command applies them PERMANENTLY.
    flock -u 8 2>/dev/null || true
    exec 8>&- || true
    _REIFY_LANE_LOCK_OWNER_PID=''
    _REIFY_LANE_LOCK_HELD_PATH=''
    return 0
}

lane_lock_probe() {
    local lock="$1"
    local flock_bin="${2:-flock}"
    local rc=0

    LANE_LOCK_PROBE_STATE='IDLE'
    LANE_LOCK_PROBE_DETAIL=''

    # An ABSENT lock file is not a degradation: it positively means no consumer
    # has ever taken this lane's lock. IDLE, silently, and never created (A1).
    #
    # Ordered BEFORE the flock check, and that order is load-bearing: this
    # answer needs no flock at all, so a broken or unresolvable one must not
    # turn a positive "nobody ever took this lane" into an unmeasurable one.
    # The audit probes every lane in a pool, where the difference is directly
    # observable — a degraded flock would otherwise report a lockless lane as
    # occupied.
    [ -e "$lock" ] || return 0

    # Tool missing or not executable — a wiring/environment fault, not evidence
    # about the lane.
    if ! command -v "$flock_bin" >/dev/null 2>&1; then
        LANE_LOCK_PROBE_STATE='UNMEASURABLE'
        LANE_LOCK_PROBE_DETAIL="flock is missing or not executable: $flock_bin"
        return 0
    fi

    # The read-only open is a SCOPED block redirect, deliberately NOT
    # `exec 7<"$lock" 2>/dev/null`. A redirection attached to a command-less
    # `exec` is PERMANENT for the shell, so that form would silently discard
    # every diagnostic emitted after this point, leaving an operator with no
    # way to learn the measurement had stopped working. It is safe only inside
    # a `$( )` subshell that contains the permanence — a latent constraint on
    # every call site. The block form has no such constraint and closes fd 7
    # automatically on every path.
    #
    # `2>/dev/null` is ordered BEFORE `7<"$lock"` so it is already in effect if
    # the open itself fails: redirections apply left to right, and bash reports
    # a failed one on whatever stderr is current at that moment.
    #
    # `probed` distinguishes "the body ran" from "the redirect failed" — a
    # failed redirect skips the body entirely, leaving rc at 0, which would
    # otherwise be indistinguishable from a successfully acquired lock.
    local probed=0
    {
        probed=1
        "$flock_bin" -n -s -E "$LANE_LOCK_PROBE_CONFLICT_RC" 7 || rc=$?
        if [ "$rc" -eq 0 ]; then
            # Acquired, so nobody holds it exclusively. Release at once rather
            # than relying on the fd close alone (A2).
            "$flock_bin" -u 7 || true
        fi
    } 2>/dev/null 7<"$lock" || true

    if [ "$probed" -ne 1 ]; then
        LANE_LOCK_PROBE_STATE='UNMEASURABLE'
        LANE_LOCK_PROBE_DETAIL="cannot open the lock file for reading: $lock"
        return 0
    fi

    case "$rc" in
        0)
            ;;
        "$LANE_LOCK_PROBE_CONFLICT_RC")
            # The ONLY path to BUSY: flock ran to completion and reported that
            # the shared request would block, which only an exclusive holder
            # can cause.
            LANE_LOCK_PROBE_STATE='BUSY'
            ;;
        *)
            LANE_LOCK_PROBE_STATE='UNMEASURABLE'
            LANE_LOCK_PROBE_DETAIL="flock exited $rc, which is neither acquired (0) nor would-block ($LANE_LOCK_PROBE_CONFLICT_RC)"
            ;;
    esac
    return 0
}

lane_lock_assert_held() {
    local lock
    lock="$(lane_lock_path "$1")"
    lane_lock_probe "$lock"
    case "$LANE_LOCK_PROBE_STATE" in
        BUSY)
            LANE_LOCK_ASSERT_DETAIL=''
            return 0
            ;;
        IDLE)
            if [ -e "$lock" ]; then
                LANE_LOCK_ASSERT_DETAIL="no process holds an exclusive flock on $lock"
            else
                LANE_LOCK_ASSERT_DETAIL="lock file $lock does not exist"
            fi
            ;;
        *)
            LANE_LOCK_ASSERT_DETAIL="$LANE_LOCK_PROBE_DETAIL"
            ;;
    esac
    return 1
}
