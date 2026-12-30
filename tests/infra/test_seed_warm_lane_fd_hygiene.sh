#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# The trash-rm jobs scripts/seed-warm-lane.sh detaches hold none of the caller's
# descriptors: not its stdin, stdout or stderr, and not its lane lock. It shares
# seed_warm_lane_harness_lib.sh with the other test_seed_warm_lane_*.sh suites.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh: detached jobs hold no caller descriptor ==="

seed_suite_init test-seed-fd-hygiene

# ─────────────────────────────────────────────────────────────────────────────
# Block V: detached trash-rm holds no caller FD (task #6219) — originally,
# the two backgrounded trash-rm jobs in scripts/seed-warm-lane.sh (the orphan
# sweep, the reseed-trash rm) closed only the lane-lock FD they knew about
# (`9<&-`) and did NOT redirect fd 1/fd 2 at all. Both are now fixed: fd 1/fd
# 2 are redirected to /dev/null, and every OTHER inherited descriptor -- not
# just a hardcoded FD 9 or FD 8 -- is closed generically via
# `_close_inherited_fds` (task #6219 amendment; see its doc-comment in
# scripts/seed-warm-lane.sh, next to the log helpers). A caller that captures
# the script's stdout through a PIPE rather than a file — _reseed_lane in
# scripts/warm-lane-gc.sh, whose `2>&1 | while IFS= read -r line; do warn "  [seed] $line"; done` is the live
# example — therefore blocks until that detached rm ALSO exits, defeating the
# whole point of detaching a possibly-large-tree rm from the acquire path.
#
# Method: a PATH-shimmed `rm` records its OWN fd 1/fd 2 targets for any
# `*/.reseed-trash/*` argument, then no-ops (exit 0) IMMEDIATELY — no sleep,
# no hang, no timing dependence (tests/infra/test_no_new_wallclock_upper_bounds.sh
# is a live static guard against new wall-clock upper-bound asserts, and this
# pool-bucket suite's C-P3 discipline requires load-independent verdicts). The
# shim opens its own log file so the probe cannot perturb what it measures.
#
# fd-PROBING MECHANIC: the shim captures its own PID (`$BASHPID`) into a
# plain variable FIRST, outside any command substitution, and reads each
# descriptor through that saved PID's /proc fd directory. A self-referential
# probe spelled inside `$(...)` reads the capture pipe instead; mechanism and
# guard: tests/infra/README.md "Self-referential fd-probe guard".
#
# The whole invocation deliberately mirrors the real blocking caller,
# _reseed_lane in scripts/warm-lane-gc.sh — `bash "$SCRIPT" ... 2>&1 | consumer` — so
# BOTH fd 1 and fd 2 are the SAME pipe in one run, covering both descriptors.
# Neither run_helper nor run_helper_real fits: both capture stdout via a real
# FILE precisely to dodge this hang (see the NOTE in
# run_helper_real, seed_warm_lane_harness_lib.sh), so this block invokes the script directly through its own
# bespoke pipe-connected stub dir instead.
#
# TIMING: pre-fix, the detached child still inherits the pipe, so THIS
# invocation blocks on it too — but only for the instant the shim needs to
# printf+exit (no sleep in the shim), so the test does not hang; the
# pipeline's own completion is then a valid, already-settled read of the log.
# Post-fix, the pipeline no longer waits on the grandchild at all, so the
# shim's log write can race the main shell's very next statement (confirmed
# empirically: an unconditional read immediately after the pipeline is
# sometimes empty post-fix). Every log read below therefore goes through
# `_wait_until` rather than a bare read, so the block is deterministic in
# BOTH the RED and the GREEN state, with no upper-bound timing assertion.
#
# Non-vacuity is the load-bearing part of the design — independent guards are
# required throughout, because a "does not hold a descriptor onto X" assert
# would otherwise pass trivially if the fixture never connected the resource
# or the site never fired:
#   V3/V7 (site-fired):  the shim log really carries an entry for the path.
#   V4    (pipe-wired):  REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 forces the
#         reseed-trash rm (only, its SYNC branch) into the FOREGROUND, where
#         inheriting the pipe is CORRECT — asserting THAT invocation's fd 1
#         IS `pipe:*` proves, in the same harness, that a pipe was genuinely
#         connected.
#   V12   (FD-8-wired): the same SYNC knob, wrapped in the gc-mirroring
#         exec-8/exec-9 lock harness (see V9-V13 below), proves the harness
#         genuinely holds FD 8 open across the (now-foreground) reseed-trash
#         rm — the FD-8 analogue of V4's role for the pipe.
#
# V9-V13 EXTEND this block with a SECOND caller descriptor: warm-lane-gc.sh's
# own EXCLUSIVE lane-lock FD (8, ${lane}.lock — in scripts/warm-lane-gc.sh,
# _with_entry_gate's lane_lock_acquire and later lane_lock_release, with
# _reseed_lane's seed subshell + pipe run between them). See
# scripts/seed-warm-lane.sh's `_close_inherited_fds` doc-comment (next to the log helpers) and its LANE-LOCK RELEASE CONTRACT
# block for the full flock-is-attached-to-the-OPEN-FILE-DESCRIPTION argument
# for why a detached child inheriting a dup of FD 8 keeps gc's exclusive
# lane lock held for its entire orphaned rm -rf, even after gc's own
# `exec 8>&-` — making the lane read as locked to every later consumer
# against a process that is not a consumer at all (not restated here, G7).
# The rm shim below now records a FOURTH tab-separated field: the child's
# full /proc/$BASHPID/fd inventory (TAB-joined `<n>=><target>` items — see
# the shim comment below for why tab rather than space), so V9-V13 can
# target a SPECIFIC lock path rather than fd 1/fd 2 alone — a "no fd >= 3"
# assert would be flaky, a healthy inventory legitimately carries a
# transient pipe: entry from the probe's own $(readlink ...) plus
# 255=><shim path> and 0/1/2=>/dev/null. The V8 structural detector gains a
# matching second criterion (a DETACH line must call `_close_inherited_fds`,
# not just carry a stdout redirect), asserted
# separately as V13 so V8's own original, narrower assertion is unaffected
# and stays green throughout.
#
# V14-V18 (task #6219 amendment 2) close the block's remaining asymmetry: fd
# 1, fd 2 and the fd>=3 inventory were all measured, fd 0 never was -- and fd
# 0 was exactly the half of the header's PIPE-SAFE claim that was untrue,
# because it rested on bash's async-list /dev/null stdin default, which
# applies only "in the absence of any explicit redirections" and so never
# reached the orphan-sweep detach nested inside `while ... done < <(find
# ...)`. V14/V15 assert fd 0 for both sites off the same field-4 inventory
# the FD-8 arm already records (V15 was RED); V16 is their non-vacuity
# control, in the SYNC/foreground harness where inheriting the caller's stdin
# is CORRECT -- which is also why every invocation in the V0-V7 arms is now
# wired to a REAL stdin FILE rather than the runner's ambient stdin. V17 adds
# the matching structural criterion (a DETACH line must carry an explicit
# `</dev/null`), and V18 pins the shipped `_close_inherited_fds` body itself:
# its close-error suppression must scope to the eval builtin rather than
# permanently redirecting the shell's own stderr.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block V: detached trash-rm holds no caller FD (task #6219) ---"

# Fixture: direct copy of the I14/Block T recipe
# (test_seed_warm_lane_reseed.sh) — a base with a
# real artifact + its build-config stamp (RUSTFLAGS="" to match it), and a
# lane with a NON-EMPTY target so seed takes the rename-to-trash path. No
# .fingerprint/ dir anywhere in the base, so inv.13's delta-touch-base guard
# (_assert_delta_touch_base_substantiated) takes its vacuous skip and neither
# --base-commit nor REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT is needed — same
# discipline as Block T's own fixture. One lane fixture serves both
# invocations below (the async default and the SYNC control arm): after the
# first invocation, target/ holds the freshly cloned base content, which is
# itself non-empty, so the second invocation takes the same rename-to-trash
# path again.
V_BASE_PARENT="$(_make_base V)"
V_BASE="$V_BASE_PARENT/target"
mkdir -p "$V_BASE/debug"
echo "base artifact" > "$V_BASE/debug/base_artifact.a"

V_LANE="$(make_isolated_lane V-lane)"
mkdir -p "$V_LANE/target"
echo "stale" > "$V_LANE/target/stale.a"

# Bespoke PATH stub dir (mirrors the t4-*-stub pattern of Block T's _t4_control
# in test_seed_warm_lane_reseed.sh):
# minted under $_LANE_ROOT so the suite's single EXIT trap reclaims it, with
# no new _TMPDIRS registration.
V_STUB="$(mktemp -d "$_LANE_ROOT/V-stub-XXXXXX")"

# cp: the reflink-OK body from run_helper_real's cp stub, trimmed to just
# the physical copy -- this block does not need the FD9-squatter arm.
cat > "$V_STUB/cp" << 'V_CP_STUB_EOF'
#!/usr/bin/env bash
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
V_CP_STUB_EOF
chmod +x "$V_STUB/cp"

# git: copied verbatim from the suite's shared stub -- the .fingerprint-
# vacuous-skip fixture never consults REIFY_TEST_GIT_DIFF_FILES/HEAD.
cp "$STUB_DIR/git" "$V_STUB/git"

# rm: the fd-probing shim. Built on run_helper_real's PIN rm-stub shape --
# same */.reseed-trash/* glob, same exec /bin/rm passthrough for every other
# rm call (build-dir invalidation etc.) -- with the no-op arm extended to
# record its own fd 1/fd 2 targets before exiting. See the block header above
# for why $BASHPID (captured into a plain variable before the command
# substitution) stands in for /proc/self here. Written as a quoted heredoc
# into a mktemp'd dir, matching every other stub in this file.
#
# Fourth field (task #6219 FD-8 arm): the child's full fd inventory, built
# into a plain variable BEFORE the printf so the log write itself is never
# what gets measured -- TAB-joined "<n>=><target>" items read via
# /proc/$_v_mypid/fd (BASHPID, never /proc/self, same reason as fd 1/fd 2
# above). TAB rather than space (amendment, robustness): the outer record is
# itself tab-separated (`IFS=$'\t' read -r path fd1 fd2 fdset`, below), and
# `read` assigns any surplus fields AND their intervening delimiters
# verbatim to the LAST named variable, so joining inner items on the SAME
# delimiter the outer read already special-cases is free -- no escaping
# needed. A space-joined inventory, by contrast, breaks on any target path
# containing a space (word-splits one logical item into two) and is subject
# to pathname expansion wherever a target contains glob metacharacters (a
# healthy inventory legitimately contains one, "pipe:[12345]") when a
# consumer later does `for item in $fdset`; tab avoids the first hazard
# outright and _v_fdset_has_target below additionally disables globbing for
# the second. MEASURED while building this: each $(readlink ...) below --
# including the fd1/fd2 reads themselves -- transiently occupies a
# descriptor in THIS shim's own table, so a HEALTHY inventory legitimately
# contains a pipe: entry (observed at fd 3) plus 255=><this shim's path> and
# 0/1/2=>/dev/null (bash's own async-list stdin default) even post-fix.
# Callers must therefore target a SPECIFIC path, never assert "no fd >= 3" --
# that would be flaky by construction.
cat > "$V_STUB/rm" << 'V_RM_STUB_EOF'
#!/usr/bin/env bash
for arg in "$@"; do
    case "$arg" in
        */.reseed-trash/*)
            _v_mypid="$BASHPID"
            _v_fdset=""
            for _v_fdpath in "/proc/$_v_mypid/fd/"*; do
                _v_fdset="$_v_fdset"$'\t'"${_v_fdpath##*/}=>$(readlink "$_v_fdpath" 2>/dev/null || true)"
            done
            printf '%s\t%s\t%s\t%s\n' "$arg" \
                "$(readlink "/proc/$_v_mypid/fd/1")" \
                "$(readlink "/proc/$_v_mypid/fd/2")" \
                "${_v_fdset#$'\t'}" \
                >> "$REIFY_TEST_FDLOG"
            exit 0
            ;;
    esac
done
exec /bin/rm "$@"
V_RM_STUB_EOF
chmod +x "$V_STUB/rm"

V_TRASH_GLOB="*/.reseed-trash/$(basename "$V_LANE").*"

# _v_fdlog_has_entry <fdlog> <path-glob> [exclude-exact-path] -- _wait_until
# predicate: true once <fdlog> carries a line whose path (tab-separated
# field 1) matches <glob>, other than a line whose path is EXACTLY
# [exclude-exact-path] if given. Mirrors _calls_file_has_trash_rm's
# line-match shape. The optional exclusion exists only for the
# V9-V13 arm below (task #6219 FD-8 arm): one seed invocation there fires
# BOTH detach sites into a SHARED fdlog, and the reseed-trash rename entry's
# PID suffix is unknown ahead of time and not safely distinguishable from
# the orphan-sweep entry's suffix by a glob (both are plain digit strings),
# so it is identified by eliminating the orphan's exact, test-planted path
# rather than by pattern or by log-write order (log-write order is never
# assumed in this file -- see the V4 comment above on the ambiguity that
# once flaked because of it).
_v_fdlog_has_entry() {
    local fdlog="$1" glob="$2" exclude="${3:-}" path
    [ -f "$fdlog" ] || return 1
    while IFS=$'\t' read -r path _ _ _; do
        [ -n "$exclude" ] && [ "$path" = "$exclude" ] && continue
        case "$path" in
            $glob) return 0 ;;
        esac
    done < "$fdlog"
    return 1
}

# _v_fdlog_field <fdlog> <path-glob> <1|2|4> [exclude-exact-path] -- prints
# the fd1 (field 2), fd2 (field 3) or fd-inventory (field 4, task #6219 FD-8
# arm -- the TAB-joined "<n>=><target>" list) recorded for the FIRST line
# whose path matches <glob>, honouring the same optional exact-path
# exclusion as _v_fdlog_has_entry. Callers only invoke this after
# _v_fdlog_has_entry has already proven a matching line exists.
_v_fdlog_field() {
    local fdlog="$1" glob="$2" field="$3" exclude="${4:-}" path fd1 fd2 fdset
    while IFS=$'\t' read -r path fd1 fd2 fdset; do
        [ -n "$exclude" ] && [ "$path" = "$exclude" ] && continue
        case "$path" in
            $glob)
                case "$field" in
                    1) printf '%s' "$fd1" ;;
                    2) printf '%s' "$fd2" ;;
                    4) printf '%s' "$fdset" ;;
                esac
                return 0
                ;;
        esac
    done < "$fdlog"
    return 1
}

# _v_field_not_pipe / _v_field_is_pipe <fdlog> <glob> <1|2> -- wait for the
# entry (bounded, deterministic -- see TIMING above), then compare its fd
# field against the pipe:* shape. A missing entry is a FAILURE for both --
# neither can pass vacuously off an absent line.
_v_field_not_pipe() {
    local fdlog="$1" glob="$2" field="$3" val
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" || return 1
    val="$(_v_fdlog_field "$fdlog" "$glob" "$field")"
    [ -n "$val" ] || return 1
    case "$val" in
        pipe:*) return 1 ;;
        *) return 0 ;;
    esac
}
_v_field_is_pipe() {
    local fdlog="$1" glob="$2" field="$3" val
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" || return 1
    val="$(_v_fdlog_field "$fdlog" "$glob" "$field")"
    case "$val" in
        pipe:*) return 0 ;;
        *) return 1 ;;
    esac
}

# _v_fdset_has_target <fdlog> <path-glob> <target-path> [exclude-exact-path]
# (task #6219 FD-8 arm) -- wait for the entry (bounded, deterministic -- see
# TIMING above), then return 0 iff its fd inventory (field 4) contains an
# "<n>=><target-path>" item whose target is EXACTLY <target-path>. A missing
# log entry is a FAILURE (return 1) -- same no-vacuous-pass discipline as
# _v_field_not_pipe/_v_field_is_pipe. Deliberately targeted at one specific
# path rather than "does the child hold any fd >= 3": see the fourth-field
# comment on the rm shim above for why a fd-count-based assertion would be
# flaky by construction.
# Robustness (amendment): the inventory is scanned with IFS locally narrowed
# to a bare TAB and globbing disabled, rather than a bare `for item in
# $fdset` under the caller's ambient IFS/glob settings. Two hazards
# otherwise: (a) the default IFS also splits on space, so a target path
# containing a space would split one logical item into two and never
# string-match whole, silently passing the "missing" polarity for the wrong
# reason; (b) an unquoted expansion is subject to pathname expansion, and a
# healthy inventory legitimately contains an item with glob metacharacters
# ("pipe:[12345]"). `local IFS` auto-restores the caller's value on return
# (including the early return below); `set -f`/`set +f` are NOT scoped by
# `local`, so every path out of the loop explicitly restores it before
# returning.
_v_fdset_has_target() {
    local fdlog="$1" glob="$2" target="$3" exclude="${4:-}" fdset item
    local IFS
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" "$exclude" || return 1
    fdset="$(_v_fdlog_field "$fdlog" "$glob" 4 "$exclude")"
    IFS=$'\t'
    set -f
    for item in $fdset; do
        case "$item" in
            *"=>$target") set +f; return 0 ;;
        esac
    done
    set +f
    return 1
}

# _v_fdset_missing_target <fdlog> <path-glob> <target-path> [exclude-exact-path]
# -- the "does NOT contain" polarity. Deliberately NOT a bare
# `! _v_fdset_has_target ...`: negating would turn a missing log entry (site
# never fired) into a spurious PASS, defeating the non-vacuity discipline
# this whole block is built around. Both polarities independently gate on
# _v_fdlog_has_entry first, exactly like _v_field_not_pipe/_v_field_is_pipe
# do for fields 2/3.
_v_fdset_missing_target() {
    local fdlog="$1" glob="$2" target="$3" exclude="${4:-}"
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" "$exclude" || return 1
    _v_fdset_has_target "$fdlog" "$glob" "$target" "$exclude" && return 1
    return 0
}

# _v_fdset_fd_target <fdlog> <path-glob> <fdnum> [exclude-exact-path]
# (task #6219 amendment 2) -- print the target of ONE specific descriptor
# <fdnum> out of the fd inventory (field 4), or return 1 if the entry is
# missing or carries no item for that descriptor. _v_fdset_has_target above
# deliberately matches a target on ANY descriptor, which cannot express "fd 0
# specifically": fds 1 and 2 legitimately point at /dev/null too, so
# `_v_fdset_has_target ... /dev/null` is green whether or not fd 0 is. Same
# IFS/glob hardening and the same no-vacuous-pass gate on _v_fdlog_has_entry
# as _v_fdset_has_target (see its comment; not restated, G7).
_v_fdset_fd_target() {
    local fdlog="$1" glob="$2" fdnum="$3" exclude="${4:-}" fdset item
    local IFS
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" "$exclude" || return 1
    fdset="$(_v_fdlog_field "$fdlog" "$glob" 4 "$exclude")"
    IFS=$'\t'
    set -f
    for item in $fdset; do
        case "$item" in
            "$fdnum=>"*) set +f; printf '%s' "${item#"$fdnum=>"}"; return 0 ;;
        esac
    done
    set +f
    return 1
}

# _v_fd_target_is <fdlog> <path-glob> <fdnum> <expected> [exclude-exact-path]
# -- true iff descriptor <fdnum> of the recorded child points EXACTLY at
# <expected>. A missing entry or a missing descriptor is a FAILURE, never a
# vacuous pass -- same discipline as every other predicate in this block.
# Both polarities of the fd-0 assertions below go through this one predicate
# (detached: "/dev/null"; foreground control: the caller's own stdin file), so
# neither can be satisfied by the descriptor simply being absent.
_v_fd_target_is() {
    local fdlog="$1" glob="$2" fdnum="$3" expected="$4" exclude="${5:-}" val
    val="$(_v_fdset_fd_target "$fdlog" "$glob" "$fdnum" "$exclude")" || return 1
    [ "$val" = "$expected" ]
}

# The caller's stdin (task #6219 amendment 2 -- V14-V16). Every invocation in
# the V0-V7 arms below is wired to this REAL FILE rather than left to inherit
# whatever stdin the test runner happens to have (a tty interactively,
# /dev/null under some CI shapes) -- otherwise V16's control could not
# distinguish "the detached child's fd 0 was redirected to /dev/null by seed"
# from "the whole invocation's stdin was already /dev/null", and the fd-0
# assertions would be vacuous exactly where they matter. Resolved through
# readlink -f because /proc/PID/fd/0 reports the RESOLVED path, which would
# not string-compare equal if any component of $_LANE_ROOT were a symlink.
V_STDIN_FILE="$_LANE_ROOT/.v-caller-stdin"
printf 'caller stdin\n' > "$V_STDIN_FILE"
V_STDIN_REAL="$(readlink -f "$V_STDIN_FILE")"

# ── V0-V3: the async DEFAULT path (both trash-rm sites backgrounded) ────────
V_FDLOG="$_LANE_ROOT/.v-fdlog"
: > "$V_FDLOG"
V_SINK1="$_LANE_ROOT/.v-sink1"

set +e
( PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG" \
    bash "$SCRIPT" "$V_BASE" "$V_LANE" --fresh-checkout ) \
    < "$V_STDIN_FILE" 2>&1 | cat > "$V_SINK1"
V0_RC="${PIPESTATUS[0]}"
set -e

assert "V0: seed exits 0 (fixture sanity, mirrors T0)" test "$V0_RC" -eq 0

assert "V3 (non-vacuity, site fired): the reseed-trash rm really ran and the shim recorded it" \
    _wait_until 10 _v_fdlog_has_entry "$V_FDLOG" "$V_TRASH_GLOB"

assert "V1 (RED, the defect): the detached reseed-trash rm's fd 1 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG" "$V_TRASH_GLOB" 1
assert "V2 (RED, the defect): the detached reseed-trash rm's fd 2 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG" "$V_TRASH_GLOB" 2

# V14 (task #6219 amendment 2): the THIRD standard descriptor. Block V
# measured fd 1, fd 2 and the fd>=3 inventory but never fd 0, which is
# precisely the half of the header's PIPE-SAFE claim that was untrue -- the
# claim leaned on bash's async-list /dev/null stdin default, which applies
# only "in the absence of any explicit redirections" and therefore does NOT
# reach the orphan-sweep detach nested inside `while ... done < <(find ...)`
# (V15 below is the arm that was RED). Both sites now redirect stdin
# EXPLICITLY; see `_close_inherited_fds`'s doc-comment in
# scripts/seed-warm-lane.sh for the argument and the measurement (G7, not
# restated). V16 is this assertion's non-vacuity control.
assert "V14: the detached RESEED-TRASH rm's fd 0 is /dev/null, not the caller's stdin" \
    _v_fd_target_is "$V_FDLOG" "$V_TRASH_GLOB" 0 "/dev/null"

# ── V4: the SYNC control arm — proves a pipe was genuinely connected ───────
# A FRESH, never-before-seeded lane (V_LANE_SYNC), NOT a second run on V_LANE:
# reusing V_LANE would leave run1's own leftover trash entry on disk (the fd
# shim no-ops rather than really deleting it) as a live orphan for THIS run to
# sweep, so once the orphan-sweep site is ALSO fixed (step-4) that entry's fd
# 1 is NOT pipe while the SYNC entry's IS -- and V_TRASH_GLOB's trailing `.*`
# matches either one, so which line _v_fdlog_field finds first becomes a race
# between the backgrounded orphan-sweep child and the foreground SYNC rm
# (caught empirically: this exact ambiguity made V4 flake red once step-4
# landed). A never-seeded lane has no pre-existing trash dir, so no orphan
# sweep can fire and only the SYNC entry ever reaches the log.
V_LANE_SYNC="$(make_isolated_lane V-lane-sync)"
mkdir -p "$V_LANE_SYNC/target"
echo "stale" > "$V_LANE_SYNC/target/stale.a"
V_TRASH_GLOB_SYNC="*/.reseed-trash/$(basename "$V_LANE_SYNC").*"

V_FDLOG_SYNC="$_LANE_ROOT/.v-fdlog-sync"
: > "$V_FDLOG_SYNC"
V_SINK2="$_LANE_ROOT/.v-sink2"

set +e
( PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG_SYNC" \
    REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 \
    bash "$SCRIPT" "$V_BASE" "$V_LANE_SYNC" --fresh-checkout ) \
    < "$V_STDIN_FILE" 2>&1 | cat > "$V_SINK2"
V4_RC="${PIPESTATUS[0]}"
set -e

assert "V4-fixture: the SYNC control run exits 0" \
    test "$V4_RC" -eq 0
assert "V4 (non-vacuity, pipe really wired): under REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 the (now-foreground) reseed-trash rm's fd 1 IS the caller's pipe, proving this harness genuinely connects one" \
    _v_field_is_pipe "$V_FDLOG_SYNC" "$V_TRASH_GLOB_SYNC" 1

# V16 (task #6219 amendment 2) -- the fd-0 analogue of V4's role, in the same
# SYNC harness: with the rm forced into the FOREGROUND it legitimately
# inherits seed's own stdin, so its fd 0 is the caller's stdin FILE. That is
# what makes V14/V15's "/dev/null" verdict load-bearing rather than an
# artefact of the runner's stdin already being /dev/null.
assert "V16 (non-vacuity, caller stdin really wired): under REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 the (now-foreground) reseed-trash rm's fd 0 IS the caller's stdin file, proving this harness genuinely wires a non-/dev/null stdin" \
    _v_fd_target_is "$V_FDLOG_SYNC" "$V_TRASH_GLOB_SYNC" 0 "$V_STDIN_REAL"

# ── V5-V7: the orphan-sweep arm ─────────────────────────────────────────────
# Reuses the orphan-trash plant recipe of Q4e in test_seed_warm_lane_lock.sh — a
# FRESH lane with a
# non-empty target/ (a precondition: the orphan sweep lives inside the same
# `if [ -d "$LANE_TARGET" ] && [ -n "$(ls -A ...)" ]` block as the
# rename-to-trash it accompanies) plus a pre-planted `<lane>.999999` orphan
# entry under the lane's own private dirname(LANE)/.reseed-trash, naming a
# dead PID so seed's crash-recovery sweep treats it as reclaimable. Same pipe
# shape and fd-probing rm stub as V0-V4 above (V_STUB is reused verbatim).
V_LANE2="$(make_isolated_lane V-lane2)"
mkdir -p "$V_LANE2/target"
echo "stale" > "$V_LANE2/target/stale.a"

V_TRASH2="$(dirname "$V_LANE2")/.reseed-trash"
mkdir -p "$V_TRASH2/$(basename "$V_LANE2").999999"
echo "orphan artifact" > "$V_TRASH2/$(basename "$V_LANE2").999999/orphan.a"

V_ORPHAN_GLOB="*/.reseed-trash/$(basename "$V_LANE2").999999"

V_FDLOG2="$_LANE_ROOT/.v-fdlog2"
: > "$V_FDLOG2"
V_SINK3="$_LANE_ROOT/.v-sink3"

set +e
( PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG2" \
    bash "$SCRIPT" "$V_BASE" "$V_LANE2" --fresh-checkout ) \
    < "$V_STDIN_FILE" 2>&1 | cat > "$V_SINK3"
V5_RC="${PIPESTATUS[0]}"
set -e

assert "V5-fixture: seed exits 0 (orphan-sweep fixture sanity)" test "$V5_RC" -eq 0

assert "V7 (non-vacuity, sweep really fired): captured output names the swept orphan entry (mirrors Q4e's fixture assert)" \
    grep -q "Sweeping orphaned trash entry" "$V_SINK3"

assert "V5 (RED, the defect): the detached orphan-sweep rm's fd 1 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG2" "$V_ORPHAN_GLOB" 1
assert "V6 (RED, the defect): the detached orphan-sweep rm's fd 2 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG2" "$V_ORPHAN_GLOB" 2

# V15 (RED, task #6219 amendment 2): the loop-nested site. Measured on the
# pre-amendment script, this entry's fd 0 read back `pipe:[...]` -- the
# `< <(find ...)` process substitution feeding the sweep loop -- while V14's
# non-loop site read /dev/null, which is exactly why the async-list default
# could not carry the invariant. Benign in itself (seed's own exhausted find
# pipe, not the caller's) but false as a general claim, and a future detach
# placed inside a construct whose stdin IS the caller's would have inherited
# it silently.
assert "V15 (RED, the defect): the detached ORPHAN-SWEEP rm's fd 0 is /dev/null, not the stdin of the loop it is nested in" \
    _v_fd_target_is "$V_FDLOG2" "$V_ORPHAN_GLOB" 0 "/dev/null"

# ── V8: structural regression guard — a behavioural test only pins the two
# sites that exist TODAY; a future third detached job in this script would
# silently reintroduce the identical defect. Borrows the DETACH definition
# already used by tests/infra/test_flock_detached_fork_guard.sh (a
# non-comment line whose final effective token is a bare `&`, i.e. not `&&`)
# rather than inventing a competing one. ─────────────────────────────────────

# _v8_detach_offenders <file> [required-substring]... -- prints
# "<lineno>:<reasons>: <line>" for every DETACH line in <file> that does NOT
# also carry a stdout-TARGET redirect (a `>` -- optionally `1>` -- whose
# very next character is not `&`, once a trailing `# comment` is stripped)
# OR is missing any of the given [required-substring] tokens (task #6219
# FD-8 arm's V13: pass `_close_inherited_fds` to additionally require the
# caller-lock close). <reasons> names which criterion/criteria fired
# (no-stdout-redirect, missing-<token>), so an operator can tell a missing
# redirect from a missing close. With no extra args this is exactly the
# original V8 check. Exits 1 if any offender was printed, 0 if none --
# mirrors _flock_fork_offenders' print+return-code shape
# (tests/infra/test_flock_detached_fork_guard.sh).
#
# Stdout-TARGET, not bare `>` (amendment, tightening): a bare search for any
# `>` character wrongly treats a stderr-only dup (`2>&1`) or an fd-1-via-
# fd-2 dup (`>&2`) as "stdout redirected" -- neither ever points fd 1 at a
# real target, so a detached child spelled with only one of those still
# holds fd 1 on the caller's pipe, exactly the failure this whole block
# exists to catch. `[^&]` immediately after the `>` excludes both: the
# character right after `>` in `2>&1` and in `>&2` is literally `&`.
_v8_detach_offenders() {
    local f="$1"
    shift
    local reqs="$*"
    awk -v reqs="$reqs" '
        function is_detach(s) {
            sub(/[[:space:]]+#.*$/, "", s)
            return (s ~ /[^&>|]&[[:space:]]*$/)
        }
        BEGIN { nreq = split(reqs, req, " ") }
        {
            t = $0
            sub(/^[[:space:]]+/, "", t)
            if (t == "" || t ~ /^#/) next
            body = t
            sub(/[[:space:]]+#.*$/, "", body)
            if (!is_detach(t)) next
            reasons = ""
            if (body !~ /(^|[[:space:]])1?>[^&]/) reasons = reasons " no-stdout-redirect"
            for (i = 1; i <= nreq; i++) {
                if (index(body, req[i]) == 0) reasons = reasons " missing-" req[i]
            }
            if (reasons != "") {
                printf "%d:%s: %s\n", NR, reasons, t
                bad = 1
            }
        }
        END { exit (bad ? 1 : 0) }
    ' "$f"
}

# _v8_assert_no_offenders <file> [required-substring]... -- the assert-shaped
# wrapper: prints any offenders (captured by assert's own on-FAIL dump, per
# its tmpfile mechanism) and returns non-zero iff at least one was found.
# Extra args forward to _v8_detach_offenders verbatim.
_v8_assert_no_offenders() {
    local f="$1"
    shift
    local out rc=0
    out="$(_v8_detach_offenders "$f" "$@")" || rc=$?
    if [ "$rc" -ne 0 ]; then
        printf '%s\n' "$out"
        return 1
    fi
    return 0
}

# Sensitivity pin (self-match-safety convention shared with
# test_flock_detached_fork_guard.sh / test_no_new_wallclock_upper_bounds.sh /
# test_reify_audit_ptodo.sh): the offending shape is assembled from shell
# variables into a mktemp'd file, NEVER written as a literal line in this
# file — the repo-wide scan in test_flock_detached_fork_guard.sh (its
# Cycle 8) asserts this very file scans clean under its own
# detached-fork/FD-9 scanner, and a literal offending line here would put that at risk.
V8_FIXTURE_DIR="$(mktemp -d "$_LANE_ROOT/V8-fixture-XXXXXX")"
V8_OFFENDER="$V8_FIXTURE_DIR/offender.sh"
V8_CLEAN="$V8_FIXTURE_DIR/redirected-twin.sh"
_v8_amp='&'
_v8_close='9<&-'
printf '{ rm -rf "$X"; } %s %s\n' "$_v8_close" "$_v8_amp" > "$V8_OFFENDER"
printf '{ rm -rf "$X"; } %s >/dev/null 2>&1 %s\n' "$_v8_close" "$_v8_amp" > "$V8_CLEAN"

V8_OFF_RC=0
_v8_detach_offenders "$V8_OFFENDER" >/dev/null || V8_OFF_RC=$?
assert "V8-sensitivity: the detector FLAGS a synthetic offender (9<&- & with no stdout redirect) -- proves it is not vacuously green" \
    test "$V8_OFF_RC" -ne 0

V8_CLEAN_RC=0
_v8_detach_offenders "$V8_CLEAN" >/dev/null || V8_CLEAN_RC=$?
assert "V8-sensitivity: the detector does NOT flag the redirected twin (>/dev/null 2>&1 added)" \
    test "$V8_CLEAN_RC" -eq 0

# Tightening pins (amendment): the no-stdout-redirect criterion used to
# search for ANY `>` character in the line body, so a stderr-only dup
# (`2>&1`) or an fd-1-via-fd-2 dup (`>&2`) satisfied it despite leaving fd 1
# pointed at whatever it was inherited as -- the caller's pipe, in the real
# failure this block exists to prevent -- since neither shape ever redirects
# fd 1 to a real target. Verified empirically against the shipped awk body
# BEFORE tightening it (see _v8_detach_offenders's doc-comment above): both
# synthetic lines below returned rc=0 (wrongly clean). Reuses $_v8_close
# ('9<&-') as inert filler, same convention as $V8_OFFENDER/$V8_CLEAN above
# -- these two pins are purely about the stdout criterion, so no extra args
# are passed to _v8_detach_offenders.
V8_STDERR_ONLY="$V8_FIXTURE_DIR/stderr-only-twin.sh"
V8_DUP_ONLY="$V8_FIXTURE_DIR/dup-only-twin.sh"
printf '{ rm -rf "$X"; } %s 2>&1 %s\n' "$_v8_close" "$_v8_amp" > "$V8_STDERR_ONLY"
printf '{ rm -rf "$X"; } %s >&2 %s\n' "$_v8_close" "$_v8_amp" > "$V8_DUP_ONLY"

V8_STDERR_ONLY_RC=0
_v8_detach_offenders "$V8_STDERR_ONLY" >/dev/null || V8_STDERR_ONLY_RC=$?
assert "V8-sensitivity (tightening): the detector FLAGS a synthetic near-miss that dups fd2 onto fd1 (2>&1) without ever redirecting fd1 off the caller's pipe" \
    test "$V8_STDERR_ONLY_RC" -ne 0

V8_DUP_ONLY_RC=0
_v8_detach_offenders "$V8_DUP_ONLY" >/dev/null || V8_DUP_ONLY_RC=$?
assert "V8-sensitivity (tightening): the detector FLAGS a synthetic near-miss that dups fd1 onto fd2 (>&2) without ever redirecting fd1 off the caller's pipe" \
    test "$V8_DUP_ONLY_RC" -ne 0

assert "V8: scripts/seed-warm-lane.sh has ZERO detached (bare-&) jobs lacking a stdout redirect (structural regression guard)" \
    _v8_assert_no_offenders "$SCRIPT"

# ── V9-V13: the FD-8 lane-lock arm — replicates warm-lane-gc.sh's production
# invocation EXACTLY: an EXCLUSIVE flock on the per-lane mutex (FD 8,
# LANE_LOCK_FD, ${lane}.lock) held in the PARENT, a SHARED flock on the gen
# lock (FD 9) held in an inner subshell, and seed invoked with
# --assume-lane-lock-held so it never opens the lane-lock FD itself and only
# verifies the hold (warm-lane-gc.sh's Pass-1 lane_lock_acquire and its
# _reseed_lane_pinned seed subshell + pipe; since task 8624 thin --reseed and
# gc reclaim both hold the lane lock on LANE_LOCK_FD, scripts/lib_lane_lock.sh).
# One lane with a NON-EMPTY target/ AND a pre-planted `<lane>.999999`
# orphan (Q4e recipe) fires BOTH detach sites in ONE run,
# mirroring the real caller shape rather than two synthetic ones.
#
# Disambiguating the two entries in the SHARED fdlog: the orphan's suffix is
# the known literal `.999999`, but the reseed-trash rename entry's suffix is
# seed's own $$ at runtime — unknown ahead of time and not safely
# distinguishable from `.999999` by a numeric-range glob (both are plain
# digit strings). It is identified instead by eliminating the orphan's
# exact, test-planted path (the `exclude` parameter threaded through
# _v_fdlog_has_entry/_v_fdlog_field above), never by log-write order: this
# file already caught one flake from assuming order (see the V4 comment).
V_LANE3="$(make_isolated_lane V-lane3)"
mkdir -p "$V_LANE3/target"
echo "stale" > "$V_LANE3/target/stale.a"

V_ORPHAN_PATH3="$(dirname "$V_LANE3")/.reseed-trash/$(basename "$V_LANE3").999999"
mkdir -p "$V_ORPHAN_PATH3"
echo "orphan artifact" > "$V_ORPHAN_PATH3/orphan.a"

V_ORPHAN_GLOB3="*/.reseed-trash/$(basename "$V_LANE3").999999"
V_TRASH_GLOB3="*/.reseed-trash/$(basename "$V_LANE3").*"

# gc's lane lock == seed's own ${LANE_DIR}.lock (both derive it with
# lane_lock_path, scripts/lib_lane_lock.sh) --
# the SAME file, minted fresh here exactly as make_isolated_lane's own
# docstring anticipates ("its sibling
# ${lane}.lock ... files"), reclaimed by the suite's one EXIT trap with no
# new _TMPDIRS registration.
V_LOCK3="${V_LANE3}.lock"
: > "$V_LOCK3"
V_GENLOCK3="$_LANE_ROOT/.v-genlock3"
: > "$V_GENLOCK3"

V_FDLOG3="$_LANE_ROOT/.v-fdlog3"
: > "$V_FDLOG3"
V_SINK4="$_LANE_ROOT/.v-sink4"

# The harness below spells the lane-lock FD as a literal 8; tie it to the lib.
assert "V9-setup: scripts/lib_lane_lock.sh's LANE_LOCK_FD is 8, the FD this harness holds the lane lock on" \
    bash -c 'source "$1"; [ "$LANE_LOCK_FD" = 8 ]' _ "$REPO_ROOT/scripts/lib_lane_lock.sh"

set +e
( exec 8>"$V_LOCK3"
  flock -n 8 || exit 90
  exec 9>"$V_GENLOCK3"
  flock -s 9
  PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG3" \
      bash "$SCRIPT" "$V_BASE" "$V_LANE3" --fresh-checkout --assume-lane-lock-held
) 2>&1 | cat > "$V_SINK4"
V9_RC="${PIPESTATUS[0]}"
set -e

assert "V9-fixture: seed exits 0 under the gc-mirroring FD-8/FD-9 lock harness" \
    test "$V9_RC" -eq 0
assert "V9-fixture (site fired): the reseed-trash rename entry was logged" \
    _wait_until 10 _v_fdlog_has_entry "$V_FDLOG3" "$V_TRASH_GLOB3" "$V_ORPHAN_PATH3"
assert "V9-fixture (site fired): the orphan-sweep entry was logged" \
    _wait_until 10 _v_fdlog_has_entry "$V_FDLOG3" "$V_ORPHAN_GLOB3"
assert "V9-fixture (non-vacuity, sweep really fired): captured output names the swept orphan entry (mirrors Q4e's fixture assert)" \
    grep -q "Sweeping orphaned trash entry" "$V_SINK4"

assert "V9 (RED, the defect): the detached RESEED-TRASH rm's fd inventory holds no descriptor onto the caller's lane-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_TRASH_GLOB3" "$V_LOCK3" "$V_ORPHAN_PATH3"
assert "V10 (RED, the defect): the detached ORPHAN-SWEEP rm's fd inventory holds no descriptor onto the caller's lane-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_ORPHAN_GLOB3" "$V_LOCK3"

assert "V11 (regression pin): the detached RESEED-TRASH rm's fd inventory holds no descriptor onto the gen-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_TRASH_GLOB3" "$V_GENLOCK3" "$V_ORPHAN_PATH3"
assert "V11 (regression pin): the detached ORPHAN-SWEEP rm's fd inventory holds no descriptor onto the gen-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_ORPHAN_GLOB3" "$V_GENLOCK3"

# ── V12: the SYNC control arm — proves FD 8 was genuinely wired ────────────
# Same reasoning as V4: a FRESH, never-before-seeded lane (no orphan
# planted), wrapped in the SAME gc-mirroring exec-8/exec-9 harness, with
# REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 so the reseed-trash rm runs in the
# FOREGROUND and therefore legitimately inherits FD 8. Without this arm,
# every "does not contain" assert above (V9, V10, V11) would pass trivially
# if the harness never opened FD 8 at all.
V_LANE3_SYNC="$(make_isolated_lane V-lane3-sync)"
mkdir -p "$V_LANE3_SYNC/target"
echo "stale" > "$V_LANE3_SYNC/target/stale.a"
V_TRASH_GLOB3_SYNC="*/.reseed-trash/$(basename "$V_LANE3_SYNC").*"

V_LOCK3_SYNC="${V_LANE3_SYNC}.lock"
: > "$V_LOCK3_SYNC"
V_GENLOCK3_SYNC="$_LANE_ROOT/.v-genlock3-sync"
: > "$V_GENLOCK3_SYNC"

V_FDLOG3_SYNC="$_LANE_ROOT/.v-fdlog3-sync"
: > "$V_FDLOG3_SYNC"
V_SINK5="$_LANE_ROOT/.v-sink5"

set +e
( exec 8>"$V_LOCK3_SYNC"
  flock -n 8 || exit 90
  exec 9>"$V_GENLOCK3_SYNC"
  flock -s 9
  PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG3_SYNC" \
      REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 \
      bash "$SCRIPT" "$V_BASE" "$V_LANE3_SYNC" --fresh-checkout --assume-lane-lock-held
) 2>&1 | cat > "$V_SINK5"
V12_RC="${PIPESTATUS[0]}"
set -e

assert "V12-fixture: the SYNC control run exits 0 under the gc-mirroring lock harness" \
    test "$V12_RC" -eq 0
assert "V12 (non-vacuity, FD 8 really wired): under REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 the (now-foreground) reseed-trash rm's fd inventory DOES hold a descriptor onto the caller's lane-lock file, proving this harness genuinely wires FD 8" \
    _v_fdset_has_target "$V_FDLOG3_SYNC" "$V_TRASH_GLOB3_SYNC" "$V_LOCK3_SYNC"

# ── V13: structural regression guard, generic-close criterion ───────────────
# Extends the V8 detector (above) with a second criterion via
# _v8_detach_offenders's optional [required-substring] args: a DETACH line
# must ALSO call `_close_inherited_fds` (task #6219 amendment), not just
# carry a stdout redirect. Kept as a SEPARATE assertion (not a rewrite of
# V8's own call) so V8's original, narrower check is untouched and stays
# green throughout this task.
#
# Mechanism note: scripts/seed-warm-lane.sh originally closed the caller's
# lock FD(s) by number (`8<&-`, `9<&-`) at each detach site -- an inverted
# dependency where the callee had to track every caller's private
# FD-locking convention, which had already produced the identical class of
# leak twice (FD 9 in #5705, FD 8 in #6219). It now calls a single shared
# `_close_inherited_fds` helper (its own doc-comment, next to the log
# helpers, is the single source of truth for the argument -- not restated
# here, G7) that closes every inherited descriptor generically, so V13's
# structural criterion checks for a CALL to that helper rather than a
# token-match on specific FD numbers.
#
# Sensitivity pins reuse $V8_FIXTURE_DIR (same self-match-safety convention
# noted above): a fresh twin has the stdout redirect V8 already requires but
# omits the `_close_inherited_fds` call, isolating this criterion from V8's.
V13_MISSING_CLOSE="$V8_FIXTURE_DIR/missing-close-twin.sh"
printf '{ rm -rf "$X"; } >/dev/null 2>&1 %s\n' "$_v8_amp" > "$V13_MISSING_CLOSE"
V13_CLEAN="$V8_FIXTURE_DIR/generic-close-twin.sh"
printf '{ _close_inherited_fds; rm -rf "$X"; } >/dev/null 2>&1 %s\n' "$_v8_amp" > "$V13_CLEAN"

V13_OFF_RC=0
_v8_detach_offenders "$V13_MISSING_CLOSE" '_close_inherited_fds' >/dev/null || V13_OFF_RC=$?
assert "V13-sensitivity: the extended detector FLAGS a synthetic offender that redirects stdout but never calls _close_inherited_fds -- proves the new criterion is not vacuously green" \
    test "$V13_OFF_RC" -ne 0

V13_CLEAN_RC=0
_v8_detach_offenders "$V13_CLEAN" '_close_inherited_fds' >/dev/null || V13_CLEAN_RC=$?
assert "V13-sensitivity: the extended detector does NOT flag the { _close_inherited_fds; rm ...; } >/dev/null 2>&1 & twin" \
    test "$V13_CLEAN_RC" -eq 0

assert "V13: scripts/seed-warm-lane.sh has ZERO detached (bare-&) jobs failing EITHER criterion (stdout redirect, _close_inherited_fds call) -- structural regression guard for the caller-lock-FD leak" \
    _v8_assert_no_offenders "$SCRIPT" '_close_inherited_fds'

# ── V17: structural regression guard, explicit-stdin criterion ─────────────
# (task #6219 amendment 2) Extends the detector with a THIRD criterion --
# a DETACH line must ALSO carry an explicit `</dev/null` -- reusing
# _v8_detach_offenders's existing [required-substring] mechanism verbatim, so
# no awk change is needed. Kept as a SEPARATE assertion for the same reason
# V13 was: V8's and V13's own narrower checks stay untouched and green.
#
# Why a structural criterion and not just V14/V15's behavioural pair: the
# behavioural asserts pin the two sites that exist TODAY, and the property
# being pinned is one bash grants CONDITIONALLY -- an async list gets
# /dev/null on stdin only "in the absence of any explicit redirections", so a
# future third detach placed inside any construct that redirects stdin (a
# `while ... done < <(...)` loop, a `... < file` block) silently loses it. The
# `_close_inherited_fds` sweep cannot cover the gap either: it deliberately
# starts at fd 3. See `_close_inherited_fds`'s doc-comment in
# scripts/seed-warm-lane.sh for the measurement (G7, not restated).
#
# Offender fixture: $V13_CLEAN is reused as-is -- it is the exact
# `{ _close_inherited_fds; rm -rf "$X"; } >/dev/null 2>&1 &` shape that is
# CLEAN under V8's and V13's criteria and must now be FLAGGED under this one,
# which isolates the new criterion from both of the older ones with no new
# fixture file. Same self-match-safety convention throughout (the shapes are
# assembled from $_v8_amp, never written as literal detach lines here).
V17_STDIN='</dev/null'
V17_CLEAN="$V8_FIXTURE_DIR/explicit-stdin-twin.sh"
printf '{ _close_inherited_fds; rm -rf "$X"; } %s >/dev/null 2>&1 %s\n' \
    "$V17_STDIN" "$_v8_amp" > "$V17_CLEAN"

V17_OFF_RC=0
_v8_detach_offenders "$V13_CLEAN" '_close_inherited_fds' "$V17_STDIN" >/dev/null || V17_OFF_RC=$?
assert "V17-sensitivity: the extended detector FLAGS a detach that closes inherited fds and redirects stdout but leaves stdin to bash's conditional async-list default -- proves the new criterion is not vacuously green" \
    test "$V17_OFF_RC" -ne 0

V17_CLEAN_RC=0
_v8_detach_offenders "$V17_CLEAN" '_close_inherited_fds' "$V17_STDIN" >/dev/null || V17_CLEAN_RC=$?
assert "V17-sensitivity: the extended detector does NOT flag the twin that adds the explicit </dev/null" \
    test "$V17_CLEAN_RC" -eq 0

assert "V17: scripts/seed-warm-lane.sh has ZERO detached (bare-&) jobs failing ANY of the three criteria (stdout redirect, _close_inherited_fds call, explicit </dev/null) -- structural regression guard for the inherited-stdin leak" \
    _v8_assert_no_offenders "$SCRIPT" '_close_inherited_fds' "$V17_STDIN"

# ── V18: _close_inherited_fds must not clobber the caller's stderr ──────────
# (task #6219 amendment 2) The helper suppressed close errors with
# `eval "exec ${_n}<&- 2>/dev/null"` -- the redirect INSIDE the eval'd string,
# where it is a redirection on an `exec` with NO command, which bash applies
# PERMANENTLY to the shell running it rather than to the close. The whole
# diagnostic channel scripts/seed-warm-lane.sh's header contract declares
# ("Stderr: all diagnostics, progress messages, and errors") therefore went to
# /dev/null for the rest of the process, err() before a fail-closed abort
# included. It was masked at both shipped call sites only because each wraps
# the helper in a group that is already `>/dev/null 2>&1`, so the effect was
# invisible until some future caller invoked the helper -- which its own
# doc-comment invites -- from a path that had not pre-redirected fd 2.
#
# Tested against the SHIPPED function body, extracted from the real script
# rather than retyped, so a reword of the helper cannot leave this pin
# silently testing a stale copy. The MUTATION CONTROL below re-inserts the
# defect literally (assembled by literal awk substring replacement, never a
# regex, so no shell/regex metacharacter in the fd spelling can misfire) and
# asserts the probe flips RED -- without it, "stderr survived" would pass for
# any reason at all, including the probe never exercising the helper.
V18_DIR="$(mktemp -d "$_LANE_ROOT/V18-XXXXXX")"
V18_FN="$V18_DIR/fn.sh"
sed -n '/^_close_inherited_fds() {$/,/^}$/p' "$SCRIPT" > "$V18_FN"

assert "V18-fixture: the shipped _close_inherited_fds body was extracted from scripts/seed-warm-lane.sh" \
    grep -q 'exec \${_n}<&-' "$V18_FN"

# Probe: source the extracted body, open one descriptor >= 3 so the loop has
# something real to close, call the helper, then write a sentinel to BOTH
# stdout and stderr. The caller captures the two streams into separate files,
# so "did the helper survive with fd 2 intact" is a plain grep, with no
# timing, no background job and no /proc self-reference subtleties.
V18_PROBE="$V18_DIR/probe.sh"
cat > "$V18_PROBE" << 'V18_PROBE_EOF'
#!/usr/bin/env bash
set -uo pipefail
. "$1"
exec 7>"$2"
_close_inherited_fds
echo "STDERR-ALIVE" >&2
if [ -e /proc/self/fd/7 ]; then echo "FD7-OPEN"; else echo "FD7-CLOSED"; fi
V18_PROBE_EOF
chmod +x "$V18_PROBE"

V18_OUT="$V18_DIR/out"
V18_ERR="$V18_DIR/err"
set +e
bash "$V18_PROBE" "$V18_FN" "$V18_DIR/squat" > "$V18_OUT" 2> "$V18_ERR"
V18_RC=$?
set -e

assert "V18-fixture: the probe exits 0" test "$V18_RC" -eq 0
assert "V18-fixture (helper really ran): the shipped body closed the fd 7 the probe opened for it" \
    grep -q '^FD7-CLOSED$' "$V18_OUT"
assert "V18: the shipped _close_inherited_fds leaves the caller's stderr intact -- the close-error suppression is scoped to the eval builtin, not applied to the shell" \
    grep -q '^STDERR-ALIVE$' "$V18_ERR"

# Mutation control: put the redirect back INSIDE the eval'd string.
_v18_close_ok='eval "exec ${_n}<&-" 2>/dev/null'
_v18_close_bad='eval "exec ${_n}<&- 2>/dev/null"'
V18_MUT="$V18_DIR/fn-mut.sh"
awk -v ok="$_v18_close_ok" -v bad="$_v18_close_bad" '{
        i = index($0, ok)
        if (i > 0) { $0 = substr($0, 1, i - 1) bad substr($0, i + length(ok)) }
        print
     }' "$V18_FN" > "$V18_MUT"

V18_MUT_DIFFERS=0
cmp -s "$V18_FN" "$V18_MUT" || V18_MUT_DIFFERS=1
assert "V18-sensitivity fixture: the mutation actually rewrote the shipped eval line (so the control below is not testing an unchanged copy)" \
    test "$V18_MUT_DIFFERS" -eq 1

V18_MUT_OUT="$V18_DIR/mut-out"
V18_MUT_ERR="$V18_DIR/mut-err"
set +e
bash "$V18_PROBE" "$V18_MUT" "$V18_DIR/squat-mut" > "$V18_MUT_OUT" 2> "$V18_MUT_ERR"
set -e

V18_MUT_STDERR_RC=0
grep -q '^STDERR-ALIVE$' "$V18_MUT_ERR" || V18_MUT_STDERR_RC=$?
assert "V18-sensitivity: the pre-amendment spelling SWALLOWS the caller's stderr -- proves V18 is not vacuously green" \
    test "$V18_MUT_STDERR_RC" -ne 0
assert "V18-sensitivity: the pre-amendment spelling still closed fd 7, so the two spellings differ ONLY in the stderr clobber" \
    grep -q '^FD7-CLOSED$' "$V18_MUT_OUT"

test_summary
