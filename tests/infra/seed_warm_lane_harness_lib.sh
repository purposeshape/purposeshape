#!/usr/bin/env bash
# tests/infra/seed_warm_lane_harness_lib.sh — the harness the bash suites of
# scripts/seed-warm-lane.sh (tests/infra/test_seed_warm_lane*.sh) share
# (task 8719).
#
# Sourcing it defines functions and constants only: no mktemp, no trap, no
# finalizer. Two entry points, both MAIN-SHELL ONLY:
#   seed_suite_init <stem>   the whole prologue of a seed suite: _TMPDIRS,
#                            _BGPIDS, the EXIT trap, the isolated lane root,
#                            then seed_harness_init. <stem> names the suite's
#                            lanes, so litter stays attributable to it; no
#                            suite's stem may be a prefix of another's.
#   seed_harness_init        the stubs, capture files, lane logs and detectors
#                            alone, for a suite that owns its own _TMPDIRS,
#                            EXIT trap and init_isolated_lane_root call, as
#                            test_warm_lane_pool.sh does for its Block FC. It
#                            installs no trap, because bash EXIT traps do not
#                            stack.
# Either one arms the lane-isolation detectors as end-of-suite finalizers, and
# run_helper/run_helper_real refuse to run before it, so no suite can drive the
# seed through this harness unobserved.
#
# Provides:
#   REPO_ROOT, SCRIPT            SCRIPT is the seed under test; a suite may
#                                reassign it (Block W's W10 runs a copy)
#   EPOCH_2020, STALE_EPOCH      the bulk stamp's epoch, UTC and host-local
#   run_helper <argv...>         run the seed with cp/find/touch/git stubbed
#   run_helper_real <argv...>    run the seed with only cp and git stubbed
#   reset_calls                  empty CALLS_FILE, the stubs' argv record
#   _exc_code <NAME>             the code the seed's --exit-codes gives NAME
#   _wait_until <seconds> <predicate-cmd...>
#   _calls_file_has_trash_rm <calls-file>
#   _assert_no_bare_tmp_lanes <log-file> <label>
#   and everything test_helpers.sh provides, which it sources.
#
# Env-driven stub behaviour:
#   REIFY_TEST_REFLINK_OK    — cp stub: "1" → exit 0; else print error + exit 1
#   REIFY_TEST_GIT_DIFF_FILES — git stub: emitted as output of diff --name-only
#   REIFY_TEST_GIT_HEAD      — git stub: emitted as output of rev-parse HEAD
#   REIFY_TEST_TRASH_GLOB_LEGACY/_SIBLING — (task #5633) selective rm stubs'
#     trash-path match patterns; sourced once from _TRASH_GLOB_LEGACY/
#     _TRASH_GLOB_SIBLING and threaded into run_helper_real's PIN/SLEEP
#     stubs and Block T's T4 stub via this env var pair (each stub also
#     carries a literal default equal to the current value, so a caller that
#     does not thread it is unaffected).
#
# run_helper and run_helper_real capture STDOUT and STDERR SEPARATELY:
#   OUT     — captured stdout from the script
#   ERR_OUT — captured stderr from the script
#   RC      — exit code
#   REAL_STUB_DIR — (run_helper_real only, task #5633) this invocation's
#                    minted PATH stub dir; survives the call (reclaimed by
#                    the suite's EXIT trap, see _REAL_STUB_ROOT) rather than
#                    being unlinked eagerly, so a detached grandchild of the
#                    script under test can still resolve stubs via PATH.
#
# Designed to be sourced, not executed directly:
#   source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

# Source guard — prevent double-sourcing.
if [ "${_REIFY_SEED_WARM_LANE_HARNESS_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_SEED_WARM_LANE_HARNESS_LIB_SOURCED=1

_SEED_HARNESS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$_SEED_HARNESS_DIR/../.." && pwd)"
SCRIPT="$REPO_ROOT/scripts/seed-warm-lane.sh"

[ -f "$_SEED_HARNESS_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $_SEED_HARNESS_DIR/test_helpers.sh"
    exit 1
}
# shellcheck source=tests/infra/test_helpers.sh
source "$_SEED_HARNESS_DIR/test_helpers.sh"

# Epoch for the bulk stamp: 2020-01-01T00:00:00 UTC
EPOCH_2020=1577836800

# The bulk-stamp epoch as the seed's stale-stamp post-condition computes it
# (TZ-robust): in the host's timezone.
STALE_EPOCH="$(date -d '2020-01-01T00:00:00' +%s)"

# _TRASH_GLOB_LEGACY / _TRASH_GLOB_SIBLING (task #5633 code review): the two
# case-pattern shapes that mark a reseed-trash path -- legacy in-lane
# (pre-#4896) and pool-level sibling (post-#4896). Defined ONCE here, rather
# than hand-copied at each call site, and threaded into every place that needs
# to recognise a trash path: the PIN and SLEEP rm stubs inside run_helper_real
# (via the REIFY_TEST_TRASH_GLOB_* env vars, read at stub RUNTIME with a literal
# default equal to these values, so a call path that does not thread the env var
# is byte-for-byte unaffected), the T4 synthetic rm stub (Block T), and
# _calls_file_has_trash_rm's line match -- so these previously-independent
# copies of the same pattern cannot silently drift apart if the trash layout
# changes again the way #4896 changed it.
_TRASH_GLOB_LEGACY='*target.reseed-trash.*'
_TRASH_GLOB_SIBLING='*/.reseed-trash/*'

# ── The lane log and its checkers ─────────────────────────────────────────────

# _note_real_lane: structural companion to test_helpers.sh's shared-trash
# runtime detector (_note_shared_trash_use / _assert_no_shared_trash_use, the
# invariant of task 5590: no seed invocation may write into the machine-shared
# /tmp/.reseed-trash) — logs EVERY run_helper_real lane arg ($2) to
# _REAL_LANES_FILE, regardless of whether THIS run actually triggered a
# rename-to-trash (defence-in-depth for lanes that don't reach that path today
# but could after a future fixture tweak, and the source of R4's end-to-end
# coverage signal). Every run_helper_real call site passes <base_dir> <lane_dir>
# [flags...] positionally, so $2 is always the lane. The bare-/tmp filtering
# itself is deliberately NOT done here — it lives in the
# _assert_no_bare_tmp_lanes checker, which runs in the main shell (via
# `assert`'s no-subshell "$@" invocation) and so can safely aggregate into a
# local array.
# As with _note_shared_trash_use, the trailing `return 0` is mandatory (bare
# unguarded statement), and the state is file-backed for the same
# subshell-visibility reason documented there.
_note_real_lane() {
    printf '%s\n' "${2:-}" >> "$_REAL_LANES_FILE"
    return 0
}

# _note_helper_lane: analogous to _note_real_lane, but for plain run_helper
# (task 5609), whose call sites are NOT uniformly <base> <lane> [flags...] —
# some are flag-first with no lane arg at all, e.g. --help, or --record-base
# <base>, whose one non-flag arg is a base — so a positional-shape filter is
# required to identify the lane arg reliably instead of logging $2
# unconditionally.
#
# The filter walks every arg of the call, collects the ones that do NOT start
# with "-" (in order), and — only if at least two were collected — records the
# SECOND one as the lane. This is shape-based over the WHOLE call, not just
# $1/$2: unlike an earlier version keyed only on whether $1 itself looked like a
# flag, this also classifies correctly for a flag-FIRST call that still carries
# a lane further along, e.g. `run_helper --lane-lock "$BASE" "$LANE"`, and for a
# further non-flag positional AFTER the lane, e.g. --base-commit shaX. Being
# shape-based rather than an enumerated allowlist, it keeps classifying
# correctly as call sites are added or removed, unlike a hardcoded list which
# would silently rot.
#
# As with _note_shared_trash_use/_note_real_lane, the trailing `return 0` is
# mandatory: this runs as a bare unguarded statement at the top of
# run_helper, and a nonzero return here would abort the whole suite under
# set -euo pipefail. State is file-backed (_HELPER_LANES_FILE) for the same
# subshell-visibility reason.
_note_helper_lane() {
    local a=() x
    for x in "$@"; do
        case "$x" in
            -*) ;;
            *) a+=("$x") ;;
        esac
    done
    if [ "${#a[@]}" -ge 2 ]; then
        printf '%s\n' "${a[1]}" >> "$_HELPER_LANES_FILE"
    fi
    return 0
}

# _assert_no_bare_tmp_lanes <log-file> <label>: the CHECKER both recorders
# feed. It fails naming every logged lane whose parent is bare /tmp; <label>
# names the call convention in that message. It runs in the main shell (via
# assert's no-subshell "$@"), so a local array is safe here even though the
# recorders cannot use one. The two no-arg forms are what seed_harness_init
# registers as end-of-suite finalizers (R3 for run_helper_real, R6 for
# run_helper).
_assert_no_bare_tmp_lanes() {
    local log="$1" label="$2"
    local lane
    local offenders=()
    while IFS= read -r lane; do
        [ -n "$lane" ] || continue
        case "$lane" in
            /*) [ "$(dirname "$lane")" = "/tmp" ] && offenders+=("$lane") ;;
        esac
    done < "$log"
    [ "${#offenders[@]}" -eq 0 ] && return 0
    printf '%s lane dir was bare /tmp (no private parent): %s\n' \
        "$label" "${offenders[@]}"
    return 1
}
_assert_no_bare_tmp_run_helper_real_lanes() {
    _assert_no_bare_tmp_lanes "$_REAL_LANES_FILE" run_helper_real
}
_assert_no_bare_tmp_run_helper_lanes() {
    _assert_no_bare_tmp_lanes "$_HELPER_LANES_FILE" run_helper
}

# ── Entry points ──────────────────────────────────────────────────────────────

# _seed_harness_write_stubs: the cp/find/touch/git PATH stubs, into $STUB_DIR.
_seed_harness_write_stubs() {
    # cp stub: record argv; REIFY_TEST_REFLINK_OK=1 → exit 0, else error + exit 1
    cat > "$STUB_DIR/cp" << 'STUB_EOF'
#!/usr/bin/env bash
echo "cp $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
if [ "${REIFY_TEST_REFLINK_OK:-}" = "1" ]; then
    # When REIFY_TEST_CP_CREATE_DEST=1, physically create the destination dir+file
    # so that mtime tests can assert on target/ contents.
    if [ "${REIFY_TEST_CP_CREATE_DEST:-}" = "1" ]; then
        dest="${*: -1}"
        mkdir -p "$dest/debug"
        echo "artifact" > "$dest/debug/artifact.a"
    fi
    exit 0
fi
echo "cp: failed to clone: Operation not supported" >&2
exit 1
STUB_EOF
    chmod +x "$STUB_DIR/cp"

    # find stub: record argv, exit 0 (no-op; Block D uses real find)
    cat > "$STUB_DIR/find" << 'STUB_EOF'
#!/usr/bin/env bash
echo "find $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
exit 0
STUB_EOF
    chmod +x "$STUB_DIR/find"

    # touch stub: record argv, exit 0 (no-op; Block D uses real touch)
    cat > "$STUB_DIR/touch" << 'STUB_EOF'
#!/usr/bin/env bash
echo "touch $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
exit 0
STUB_EOF
    chmod +x "$STUB_DIR/touch"

    # git stub: record argv; controlled diff/rev-parse output via env vars.
    # REIFY_TEST_GIT_DIFF_FAIL=1 makes diff --name-only exit non-zero (for fail-closed RED).
    cat > "$STUB_DIR/git" << 'STUB_EOF'
#!/usr/bin/env bash
echo "git $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
# Detect diff --name-only and emit controlled file list (or fail)
for arg in "$@"; do
    if [ "$arg" = "--name-only" ]; then
        if [ "${REIFY_TEST_GIT_DIFF_FAIL:-0}" = "1" ]; then
            echo "git diff failed: simulated error" >&2
            exit 1
        fi
        if [ -n "${REIFY_TEST_GIT_DIFF_FILES:-}" ]; then
            printf "%s\n" "${REIFY_TEST_GIT_DIFF_FILES}"
        fi
        exit 0
    fi
done
# Detect rev-parse HEAD and emit controlled sha
for arg in "$@"; do
    if [ "$arg" = "rev-parse" ]; then
        echo "${REIFY_TEST_GIT_HEAD:-abc1234}"
        exit 0
    fi
done
exit 0
STUB_EOF
    chmod +x "$STUB_DIR/git"
}

# seed_harness_init — MAIN-SHELL ONLY. Mints the harness's per-run state and
# registers the detectors. Every path goes into the caller's _TMPDIRS, or under
# $_LANE_ROOT, which already is, so the caller's own EXIT trap reclaims it.
# Call it after init_isolated_lane_root, which also refuses an undeclared
# _TMPDIRS.
seed_harness_init() {
    if [ -z "${_LANE_ROOT:-}" ]; then
        echo "ERROR: seed_harness_init: no isolated lane root — call init_isolated_lane_root <stem> first" >&2
        return 1
    fi

    STUB_DIR="$(mktemp -d /tmp/test-seed-warm-lane-stub-XXXXXX)" || return 1
    _TMPDIRS+=("$STUB_DIR")

    # _REAL_LANES_FILE / _HELPER_LANES_FILE: append-only detector state for
    # _note_real_lane / _note_helper_lane. Unlike $_TRASH_HITS_FILE (minted
    # by init_isolated_lane_root), they are fed by this lib's own
    # run_helper/run_helper_real wrappers. Nested directly under $_LANE_ROOT
    # (a sibling of each lane's own private parent, never inside one), so
    # the suite's EXIT trap's `rm -rf "$_LANE_ROOT"` reclaims them with no
    # new _TMPDIRS entry and no extra top-level /tmp entry, and R0c's
    # "parent contains the lane and nothing else" check (which inspects a
    # lane's own private parent, not _LANE_ROOT itself) is unaffected.
    # _HELPER_LANES_FILE is kept SEPARATE from _REAL_LANES_FILE (task 5609)
    # rather than merged into it: R3's offender message names the call
    # convention ("run_helper_real lane dir was bare /tmp"), and R4 asserts
    # specific run_helper_real lanes are present in _REAL_LANES_FILE as a
    # Q5d/Q9 subshell-visibility coverage signal — merging the two streams
    # would make R3's message wrong for half its inputs and let a run_helper
    # lane silently satisfy R4's coverage check.
    _REAL_LANES_FILE="$_LANE_ROOT/.real-lanes"
    _HELPER_LANES_FILE="$_LANE_ROOT/.helper-lanes"
    : > "$_REAL_LANES_FILE" || return 1
    : > "$_HELPER_LANES_FILE" || return 1

    # The suite-wide detectors run as end-of-suite finalizers (test_helpers.sh's
    # test_register_finalizer), so they observe every block wherever it sits:
    # R1, the shared-trash detector, then R3 and R6, the bare-/tmp lane checkers.
    test_register_finalizer _assert_no_shared_trash_use || return 1
    test_register_finalizer _assert_no_bare_tmp_run_helper_real_lanes || return 1
    test_register_finalizer _assert_no_bare_tmp_run_helper_lanes || return 1

    # _REAL_STUB_ROOT: a single per-run parent for every per-invocation PATH
    # stub dir run_helper_real mints (task #5633). WHY a per-run root
    # registered here, rather than `_TMPDIRS+=("$real_stub_dir")` inside
    # run_helper_real itself: two of Block Q's call sites — Q5d (Q_LANE8)
    # and Q9 (Q_LANE11) — invoke run_helper_real from inside a backgrounded
    # ( ... ) & subshell, where a bash array append is discarded the instant
    # the subshell exits — the same hazard test_helpers.sh documents for
    # _LANE_ROOT (and, for file-backed state, for _TRASH_HITS_FILE).
    # Anchoring every per-call stub dir under ONE root registered here in
    # the main shell mirrors _LANE_ROOT exactly: it is subshell-safe by
    # construction and keeps the suite's /tmp footprint at exactly one extra
    # top-level entry, reclaimed by the suite's EXIT trap.
    #
    # WHY the stub dir must be reclaimed by that trap at all, instead of
    # each invocation unlinking its own dir the instant its direct child
    # exits (the pre-#5633 behaviour): scripts/seed-warm-lane.sh's trash rm
    # is a DETACHED GRANDCHILD (`{ rm -rf "$RESEED_TRASH" ...; } 9<&- &`,
    # and its twin in the orphaned-trash sweep) that is forked before seed
    # exits but resolves `rm` through PATH at an arbitrary LATER instant. An
    # eager per-invocation unlink races that lookup; deferring every stub
    # dir's reclaim to the suite's EXIT trap closes the race for every
    # run_helper_real caller at once. See run_helper_real and Block T (task
    # #5633) for the full mechanism and the regression guard.
    #
    # Naming (task #5633 code review): deliberately "warm-lane-stubroot", NOT a
    # "real-stub-root"/"real-stub" prefix extension -- the RETIRED pre-#5633
    # per-invocation dirs were named /tmp/test-seed-real-stub-XXXXXX, and any
    # stray survivors of an aborted old run are still glob-matched by
    # /tmp/test-seed-real-stub-*. A root name sharing that prefix would let an
    # operator's (or janitor's) `rm -rf` of the retired pattern also delete a
    # concurrently-running suite's live stub root -- reintroducing the same
    # PATH-lookup race this task fixes, but for every invocation in the run at
    # once. This name matches the existing test-seed-warm-lane-* family used by
    # STUB_DIR/CALLS_FILE/ERR_FILE/OUT_FILE instead.
    _REAL_STUB_ROOT="$(mktemp -d /tmp/test-seed-warm-lane-stubroot-XXXXXX)" || return 1
    _TMPDIRS+=("$_REAL_STUB_ROOT")

    CALLS_FILE="$(mktemp /tmp/test-seed-warm-lane-calls-XXXXXX)" || return 1
    _TMPDIRS+=("$CALLS_FILE")

    ERR_FILE="$(mktemp /tmp/test-seed-warm-lane-err-XXXXXX)" || return 1
    _TMPDIRS+=("$ERR_FILE")

    OUT_FILE="$(mktemp /tmp/test-seed-warm-lane-out-XXXXXX)" || return 1
    _TMPDIRS+=("$OUT_FILE")

    _seed_harness_write_stubs
}

# _seed_suite_cleanup: seed_suite_init's EXIT trap body. Not named `cleanup`,
# so sourcing this lib never replaces a suite's own.
_seed_suite_cleanup() {
    local pid d
    for pid in "${_BGPIDS[@]+${_BGPIDS[@]}}"; do
        kill "$pid" 2>/dev/null || true
    done
    for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done
}

# seed_suite_init <stem> — MAIN-SHELL ONLY. See the header.
seed_suite_init() {
    _TMPDIRS=()
    _BGPIDS=()
    trap _seed_suite_cleanup EXIT
    # Mints $_LANE_ROOT, the single per-run grandparent for every lane fixture a
    # suite creates via make_isolated_lane, plus $_TRASH_HITS_FILE and the
    # shared-trash snapshot. It appends its root to _TMPDIRS, so it must follow
    # the assignment above; the rationale lives with the code in test_helpers.sh.
    init_isolated_lane_root "${1:-}" || return 1
    seed_harness_init
}

# ── run_helper ────────────────────────────────────────────────────────────────
# Invokes the script under the stub PATH.
# Sets OUT (stdout), ERR_OUT (stderr), RC (exit code) as globals.
run_helper() {
    : "${_HELPER_LANES_FILE:?run_helper needs seed_harness_init (or seed_suite_init) first}"
    local rc=0
    _note_helper_lane "$@"
    > "$ERR_FILE"
    OUT="$(
        REIFY_TEST_CALLS_FILE="$CALLS_FILE" \
        PATH="$STUB_DIR:$PATH" \
            bash "$SCRIPT" "$@" 2>"$ERR_FILE"
    )" || rc=$?
    ERR_OUT="$(cat "$ERR_FILE")"
    _note_shared_trash_use "$@"
    RC=$rc
}

# run_helper_real: like run_helper but without stubbing find/touch — for Block D
# which asserts actual mtime changes on a real fixture tree.
run_helper_real() {
    : "${_REAL_LANES_FILE:?run_helper_real needs seed_harness_init (or seed_suite_init) first}"
    local rc=0
    _note_real_lane "$@"
    > "$ERR_FILE"
    # Only stub cp and git; let find/touch be real binaries
    local real_stub_dir
    # Minted under $_REAL_STUB_ROOT (task #5633), not bare /tmp: the per-run
    # root is reclaimed once by the suite's EXIT trap instead of this
    # invocation unlinking its own dir eagerly — see REAL_STUB_DIR below and
    # seed_harness_init's _REAL_STUB_ROOT comment for why an eager unlink races the
    # seed's detached trash-rm grandchild.
    real_stub_dir="$(mktemp -d "$_REAL_STUB_ROOT/stub-XXXXXX")"
    # REAL_STUB_DIR: publish this invocation's stub dir as a plain global,
    # like OUT/ERR_OUT/RC below — set immediately after mktemp so it is
    # correct even if a later assertion in this function body were to abort.
    # Only observable for calls made from the MAIN shell; Block Q's Q5d/Q9
    # backgrounded ( ... ) & calls discard it like any other plain-variable
    # write made inside a subshell (same hazard as _TMPDIRS). Task #5633 code review: that also means a plain unset/reset
    # placed HERE could never make a subshell call "look unset" to the main
    # shell either -- a subshell's writes (including unsetting) never
    # propagate out, so the two backgrounded call sites instead reset
    # REAL_STUB_DIR to empty in the MAIN shell, immediately before
    # backgrounding, which is the only place such a reset
    # can actually take effect.
    REAL_STUB_DIR="$real_stub_dir"
    # cp stub that physically copies src to dest (no --reflink needed for tests)
    cat > "$real_stub_dir/cp" << 'REAL_STUB_EOF'
#!/usr/bin/env bash
echo "cp $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
# REIFY_TEST_LOCKFD_SQUATTER=1 (task #5705, Block Q's Q4c): fork a long-lived child that
# DELIBERATELY inherits every descriptor open in this stub -- including seed's
# lane-lock FD 8 (LANE_LOCK_FD) -- and never closes any of them. That is the
# one thing seed's own detached jobs only do TRANSIENTLY (their
# _close_inherited_fds runs in the child, microseconds after the fork), so it
# turns the fork-window race into a GUARANTEED live dup-holder at probe time:
# hermetic, no scheduling, no load. The squatter's PID goes to
# REIFY_TEST_LOCKFD_SQUATTER_PIDFILE so the caller can prove it is alive and
# really holds the lock FD (readlink /proc/<pid>/fd/8), then reap it. Forked
# BEFORE the copy so it exists on the cp-failure path too. Callers that do not
# set this var are byte-for-byte unaffected. Its stdout/stderr alone go to
# /dev/null: seed captures the clone's stderr through a pipe it reads to EOF
# (task 11078), so a squatter holding that pipe would stall seed until it died.
if [ "${REIFY_TEST_LOCKFD_SQUATTER:-}" = "1" ]; then
    sleep "${REIFY_TEST_LOCKFD_SQUATTER_SECS:-30}" >/dev/null 2>&1 &
    echo "$!" > "${REIFY_TEST_LOCKFD_SQUATTER_PIDFILE:-/dev/null}"
fi
if [ "${REIFY_TEST_REFLINK_OK:-}" = "1" ]; then
    # Physically copy src→dest using plain cp -a (test environment is non-XFS)
    # Parse out: cp -a --reflink=always <src> <dest>
    src=""
    dest=""
    for arg in "$@"; do
        case "$arg" in
            -a|--reflink=always) ;;
            -*) ;;
            *) [ -z "$src" ] && src="$arg" || dest="$arg" ;;
        esac
    done
    if [ -n "$src" ] && [ -n "$dest" ]; then
        /bin/cp -a "$src" "$dest"
    fi
    exit 0
fi
echo "cp: failed to clone: Operation not supported" >&2
exit 1
REAL_STUB_EOF
    chmod +x "$real_stub_dir/cp"
    cp "$STUB_DIR/git" "$real_stub_dir/git"
    # Selective rm stub: only active when REIFY_TEST_PIN_RESEED_TRASH=1.
    # Records argv, exits 0 (no-op, pins trash on disk) for any arg matching
    # *target.reseed-trash.* (in-lane, pre-#4896) OR */.reseed-trash/* (pool-level
    # sibling, post-#4896) so callers can assert on the pinned trash dir.
    # All other rm calls exec /bin/rm to stay real (build-dir invalidation, etc.).
    # Callers that do not set REIFY_TEST_PIN_RESEED_TRASH are byte-for-byte unchanged.
    if [ "${REIFY_TEST_PIN_RESEED_TRASH:-}" = "1" ]; then
        cat > "$real_stub_dir/rm" << 'REAL_RM_STUB_EOF'
#!/usr/bin/env bash
echo "rm $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
for arg in "$@"; do
    case "$arg" in
        ${REIFY_TEST_TRASH_GLOB_LEGACY:-*target.reseed-trash.*}|${REIFY_TEST_TRASH_GLOB_SIBLING:-*/.reseed-trash/*}) exit 0 ;;
    esac
done
exec /bin/rm "$@"
REAL_RM_STUB_EOF
        chmod +x "$real_stub_dir/rm"
    elif [ "${REIFY_TEST_SLEEP_RESEED_TRASH_RM:-}" = "1" ]; then
        # Selective SLEEPING rm stub: only active when
        # REIFY_TEST_SLEEP_RESEED_TRASH_RM=1. For the trash path (same glob as
        # the PIN stub above), sleeps ~2s before exiting 0 (no-op, like PIN) --
        # long enough that a caller probing immediately after the seed script
        # itself has exited (RC returned to run_helper_real) can deterministically
        # observe a detached background `rm &` that is STILL RUNNING, e.g. to
        # assert it did/didn't leak an inherited FD. All other rm calls exec
        # /bin/rm to stay real. Callers that do not set this var are unchanged.
        cat > "$real_stub_dir/rm" << 'REAL_SLEEP_RM_STUB_EOF'
#!/usr/bin/env bash
echo "rm $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
for arg in "$@"; do
    case "$arg" in
        ${REIFY_TEST_TRASH_GLOB_LEGACY:-*target.reseed-trash.*}|${REIFY_TEST_TRASH_GLOB_SIBLING:-*/.reseed-trash/*})
            sleep 2
            exit 0
            ;;
    esac
done
exec /bin/rm "$@"
REAL_SLEEP_RM_STUB_EOF
        chmod +x "$real_stub_dir/rm"
    fi
    # NOTE: stdout is captured via a real FILE (OUT_FILE), NOT command
    # substitution ($(...)). A file redirect has no EOF-on-all-writers
    # semantics: this returns as soon as the direct `bash "$SCRIPT"` child
    # exits, like a plain `wait`, letting Block Q's Q4 observe seed's own exit
    # independently of ANY detached grandchild this script forks -- present
    # or future. $(...) does not have that property: a backgrounded child of
    # $SCRIPT that inherited stdout (fd 1) would keep a pipe's write end
    # open, so $(...) would block until THAT descendant also exited (the
    # classic bash "command substitution hangs on a background job"
    # pitfall) -- masking exactly the FD-hygiene bug that Q4 exists to
    # catch: with a pipe, its probe would never run until the leaking
    # background rm had already exited on its own, so the lock would always
    # read back FREE regardless of whether seed itself leaked FD 9.
    # (Task #6219: seed's own trash rm jobs -- e.g. the reseed-trash `rm &`,
    # formerly cited here as the live example -- no longer hold fd 1/fd 2 at
    # all, so that example is now stale; see Block V. The choice of a
    # file over $(...) stays load-bearing regardless, against any future
    # detached child that DOES inherit them.)
    > "$OUT_FILE"
    REIFY_TEST_CALLS_FILE="$CALLS_FILE" \
    REIFY_TEST_TRASH_GLOB_LEGACY="$_TRASH_GLOB_LEGACY" \
    REIFY_TEST_TRASH_GLOB_SIBLING="$_TRASH_GLOB_SIBLING" \
    PATH="$real_stub_dir:$PATH" \
        bash "$SCRIPT" "$@" >"$OUT_FILE" 2>"$ERR_FILE" || rc=$?
    OUT="$(cat "$OUT_FILE")"
    ERR_OUT="$(cat "$ERR_FILE")"
    _note_shared_trash_use "$@"
    RC=$rc
    # Deliberately NOT `rm -rf "$real_stub_dir"` here (task #5633; a pre-#5633
    # eager unlink lived on this line). WHY: scripts/seed-warm-lane.sh's trash
    # rm is a DETACHED GRANDCHILD (`{ rm -rf "$RESEED_TRASH" ...; } 9<&- &`,
    # and its twin in the orphaned-trash sweep) that is
    # forked before seed exits but does its PATH lookup at an arbitrary LATER
    # instant. Unlinking real_stub_dir the moment the DIRECT child (`bash
    # "$SCRIPT"` above) exits races that lookup — when the unlink won, the
    # grandchild resolved the real /bin/rm instead of the
    # REIFY_TEST_PIN_RESEED_TRASH/REIFY_TEST_SLEEP_RESEED_TRASH_RM stub and
    # genuinely deleted the trash the stub exists to pin (the intermittent
    # I14g / M-setup failures #5633 fixes).
    # WHY NOT wait for the grandchild instead: Block Q's Q4, Q5d and Q9
    # deliberately require this helper to return the instant the DIRECT child
    # exits, as already documented at the OUT_FILE-vs-command-substitution
    # NOTE above — waiting here would serialise every caller on a detached
    # background rm those blocks are specifically testing around.
    # LIFETIME: real_stub_dir now lives under $_REAL_STUB_ROOT (see mktemp
    # above), reclaimed once for every invocation by the suite's
    # EXIT trap — see Block T (task #5633) for the regression guard.
}

reset_calls() {
    > "$CALLS_FILE"
}

# _wait_until <deadline-seconds> <predicate-cmd...> (task #5633 code review)
# Generic bounded causal poll (technique R, docs/prds/infra-test-wallclock-deflake.md):
# runs "$@" every 0.05s until it exits 0 or <deadline-seconds> elapses,
# returning 0 the instant the predicate first succeeds and 1 on timeout, so
# every bounded predicate wait in the seed suites shares one skeleton instead of
# hand-copying it. A wait for a marker FILE uses slot_holder_handshake_lib.sh's
# holder_wait_for_marker instead.
_wait_until() {
    local deadline_s="$1"
    shift
    local max_ticks=$(( deadline_s * 20 ))
    local tick=0
    while [ "$tick" -lt "$max_ticks" ]; do
        "$@" && return 0
        sleep 0.05
        tick=$(( tick + 1 ))
    done
    return 1
}

# _calls_file_has_trash_rm <calls-file> (task #5633 code review)
# _wait_until predicate: true as soon as <calls-file> contains a line that
# both starts with "rm " and mentions a trash path -- matching
# _TRASH_GLOB_LEGACY/_TRASH_GLOB_SIBLING, the SAME source the PIN/
# SLEEP/T4 rm stubs read via REIFY_TEST_TRASH_GLOB_*, so the recorder and
# this predicate cannot drift apart. Called as `_wait_until <deadline>
# _calls_file_has_trash_rm "$CALLS_FILE"` ahead of I14g and M-setup's
# trash-presence checks, and exercised directly by Block T's T3
# discrimination control. A timeout is a REAL signal, not noise: it means
# the detached rm was NOT the stub -- a real /bin/rm records nothing --
# which is exactly the #5633 failure mode.
_calls_file_has_trash_rm() {
    local calls_file="$1" line
    [ -f "$calls_file" ] || return 1
    while IFS= read -r line; do
        case "$line" in
            "rm "$_TRASH_GLOB_LEGACY|"rm "$_TRASH_GLOB_SIBLING) return 0 ;;
        esac
    done < "$calls_file"
    return 1
}

# _exc_code <NAME>: the code the seed's --exit-codes gives NAME. Prints nothing
# for a name the table lacks, so a `test "$RC" -eq` against it
# fails rather than passing vacuously. awk reads the whole table, so the seed
# never writes into a closed pipe.
_exc_code() {
    bash "$SCRIPT" --exit-codes | awk -F'\t' -v name="$1" '$2 == name { print $1 }'
}
