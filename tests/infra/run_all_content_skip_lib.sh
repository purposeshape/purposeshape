#!/usr/bin/env bash
# tests/infra/run_all_content_skip_lib.sh — run_all.sh's content-addressed
# per-member SKIP engine (task 5273, merge-gate-riders PRD §4 rider γ; a lib
# since task 8689, run-all-runner δ; PRD
# docs/prds/v0_6/run-all-runner-infra-harness.md §8 δ).
#
# Contract:
#   _ra_skip_engine <infra-dir> <inbound-role> [member...]
#       prints its decision lines and returns the kept members, in input
#       order, in _RA_SKIP_KEPT;
#   _ra_skip_state_write [failed-name...]
#       writes the post-run state ledger from the verdict the last engine call
#       left in this lib's own state.
# Production-inert: the engine does nothing (no decision lines, every member
# kept) unless REIFY_RUN_ALL_CONTENT_SKIP=1, <inbound-role> is merge, and a
# state path resolves from <infra-dir> through run-all-ledger-paths-lib.sh. It
# also does nothing, and so leaves the state ledger alone, while dark-factory's
# test-unit cache has the class `infra` on: that cache then decides which
# members need not run (docs/prds/v0_6/skip-unchanged-tests.md, decision 2).
#
# State it owns: the _RA_SKIP_* / _RA_STATE_* variables below, written by the
# engine and read by the write; run_all.sh reads only _RA_SKIP_KEPT.
#
# Knobs: REIFY_RUN_ALL_CONTENT_SKIP, REIFY_RUN_ALL_SKIP_MAX_AGE_HOURS (default
# 24), REIFY_RUN_ALL_SKIP_MAX_MERGES (default 25), RUN_ALL_SKIP_CLOSURES_MANIFEST
# (default: run-all-skip-closures.manifest beside this lib), and the
# ledger-path knobs run-all-ledger-paths-lib.sh reads. Of the test-unit cache's
# session: DF_VERIFY_UNITS and DF_VERIFY_UNITS_ON.
#
# Depends on scripts/lib_git_env_scrub.sh (every git call) and
# tests/infra/run-all-ledger-paths-lib.sh (the state and flaky-ledger paths),
# which it sources itself; their source guards make a second source a no-op.
#
# Source at top level. It imposes no shell option, sets no trap, exports
# nothing and never exits: a missing dependency returns 1 from the source.
# Every failure inside it is fail-open: an optimization, never a gate. Its test
# is tests/infra/test_run_all_content_skip_lib.py, which sources it alone;
# tests/infra/test_run_all_content_skip.sh drives it end to end through
# run_all.sh.

if [ "${_REIFY_RUN_ALL_CONTENT_SKIP_LIB_SOURCED:-}" = "1" ]; then
    return 0
fi

_RA_CONTENT_SKIP_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_RA_CONTENT_SKIP_REPO_ROOT="$(cd "$_RA_CONTENT_SKIP_LIB_DIR/../.." && pwd)"
_RA_CONTENT_SKIP_GIT_ENV_SCRUB="$_RA_CONTENT_SKIP_LIB_DIR/../../scripts/lib_git_env_scrub.sh"
if [ ! -f "$_RA_CONTENT_SKIP_GIT_ENV_SCRUB" ]; then
    echo "run_all_content_skip_lib.sh: ERROR — scripts/lib_git_env_scrub.sh not found at $_RA_CONTENT_SKIP_GIT_ENV_SCRUB" >&2
    return 1
fi
# shellcheck source=scripts/lib_git_env_scrub.sh
source "$_RA_CONTENT_SKIP_GIT_ENV_SCRUB" || return 1
_RA_CONTENT_SKIP_LEDGER_PATHS="$_RA_CONTENT_SKIP_LIB_DIR/run-all-ledger-paths-lib.sh"
if [ ! -f "$_RA_CONTENT_SKIP_LEDGER_PATHS" ]; then
    echo "run_all_content_skip_lib.sh: ERROR — tests/infra/run-all-ledger-paths-lib.sh not found at $_RA_CONTENT_SKIP_LEDGER_PATHS" >&2
    return 1
fi
# shellcheck source=tests/infra/run-all-ledger-paths-lib.sh
source "$_RA_CONTENT_SKIP_LEDGER_PATHS" || return 1
_REIFY_RUN_ALL_CONTENT_SKIP_LIB_SOURCED=1

# ===========================================================================
# Content-addressed per-member SKIP engine (task 5273, merge-gate-riders PRD
# §4 rider γ). Drops a mapped drift-guard pool member from the merge-tier run
# when its tracked-file closure is byte-identical (git tree compare +
# worktree-clean) to its green sha: the HEAD of its last execution, which
# passed (a merge candidate, which may never land on main; PRD §4.2(2)), so an
# unchanged member is not re-run every merge. A member is mapped by its row in
# run-all-skip-closures.manifest; its closure is COMPUTED from its source by
# tests/infra/skip_closures_guard.py (task 12224; that module's docstring is
# the closure rule, and its IMPLICIT is the runner's own closure). This engine
# reads the closures through one `--print-closures` call and keeps no
# manifest parser or implicit list of its own.
#
# Contract: _ra_skip_engine <infra-dir> <inbound-role> [member...] prints its
# decision lines and returns the kept members, in input order, in
# _RA_SKIP_KEPT. The verdict the post-run write needs stays in this lib's own
# state below, read only by _ra_skip_state_write [failed-name...].
#
# PRODUCTION-INERT two-key + state-path gate: the engine does NOTHING (no
# decision lines, every member kept) unless ALL of
#   REIFY_RUN_ALL_CONTENT_SKIP=1
#   AND <inbound-role> == merge     (the caller passes _RA_INBOUND_ROLE, the
#                                    INBOUND role snapshot run_all.sh takes just
#                                    before `export DF_VERIFY_ROLE=task` — NOT
#                                    the normalized DF_VERIFY_ROLE, which is
#                                    always "task" from that export onward)
#   AND a state path resolves (run-all-ledger-paths-lib.sh)
# hold. So every existing run_all invocation / fixture (none set these) is a
# silent no-op, and activation is left to sibling task 5276 wiring the durable
# state path. The one LOUD miss: both keys hold but
# REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 resolved no state path. Integrated in the POOL path only (the merge tier runs the pool);
# legacy/H9 paths and the background role never skip.
# ===========================================================================
declare -ga _RA_SKIP_KEPT=()        # result: the members the engine keeps, in input order
declare -gA _RA_SKIP_CLOSURE=()     # member basename -> computed closure pathspecs (one per line)
declare -gA _RA_STATE_GREEN=()      # member -> green sha (HEAD of its last passing execution)
declare -gA _RA_STATE_AT=()         # member -> last_executed_at (epoch seconds)
declare -gA _RA_STATE_MERGES=()     # member -> merges_at_last_exec
declare -gA _RA_SKIP_SKIPPED=()     # member -> 1 iff skipped this run
declare -gA _RA_SKIP_MAPPED=()      # member -> 1 iff it has a closure row (discovered this run)
declare -ga _RA_STATE_NAMES=()      # every member name present in the state ledger
declare -ga _RA_SKIP_EXEC_MAPPED=() # members executed AND mapped this run (green advances in the post-run write)
declare -g _RA_SKIP_ACTIVE=0        # 1 iff the two-key + state-path gate is satisfied
declare -g _RA_SKIP_GLOBAL_MERGES=0 # global merge counter read from the ledger
declare -g _RA_SKIP_STATE_MISSING=0 # 1 iff the state path is set but the file is absent
declare -g _RA_SKIP_STATE_BAD=0     # 1 iff the state file contains a malformed line
declare -g _RA_SKIP_TOPLEVEL=""     # repo toplevel resolved from <infra-dir>
declare -ga _RA_SKIP_SPECS=()       # scratch: closure pathspecs for one member
declare -g _RA_SKIP_STATE=""        # the state ledger path, resolved by _ra_skip_engine from <infra-dir> (empty ⇒ engine inert)

# _ra_skip_compute_closures <infra-dir> — populate _RA_SKIP_CLOSURE from ONE
# call to the closure computer (skip_closures_guard.py --print-closures, one
# `<member> <path>` line per pathspec) over the closures manifest
# (RUN_ALL_SKIP_CLOSURES_MANIFEST override, default beside this script). A
# member with no line is unmapped; an absent manifest maps none (the computer
# prints nothing and exits 0). Bounded by `timeout`; returns the computer's
# exit status (124 on timeout), and the caller fails open on non-zero.
_ra_skip_compute_closures() {
    _RA_SKIP_CLOSURE=()
    local _m="${RUN_ALL_SKIP_CLOSURES_MANIFEST:-$_RA_CONTENT_SKIP_LIB_DIR/run-all-skip-closures.manifest}"
    local _out _rc=0 _member _path
    _out="$(timeout 300 python3 "$_RA_CONTENT_SKIP_LIB_DIR/skip_closures_guard.py" --print-closures \
        --infra-dir "$1" --manifest "$_m")" || _rc=$?
    [ "$_rc" -eq 0 ] || return "$_rc"
    while IFS=' ' read -r _member _path; do
        [ -n "$_member" ] && [ -n "$_path" ] || continue
        _RA_SKIP_CLOSURE["$_member"]+="$_path"$'\n'
    done <<< "$_out"
    return 0
}

# _ra_skip_read_state — parse the _RA_SKIP_STATE ledger into the
# _RA_STATE_* maps + the global merge counter. Line format (whitespace-
# delimited, no jq dependency on the read path):
#   __MERGES__ <int>                          the global merge counter
#   <member> <green_sha> <at_epoch> <merges>  one per mapped member
# Comment (^#) / blank lines ignored. Sets _RA_SKIP_STATE_MISSING when the
# path is set but the file is absent; sets _RA_SKIP_STATE_BAD on any
# non-conforming line (the storm-escape signal, acted on in the engine).
_ra_skip_read_state() {
    _RA_STATE_GREEN=(); _RA_STATE_AT=(); _RA_STATE_MERGES=()
    _RA_STATE_NAMES=()
    _RA_SKIP_GLOBAL_MERGES=0
    _RA_SKIP_STATE_MISSING=0
    _RA_SKIP_STATE_BAD=0
    local _s="$_RA_SKIP_STATE"
    if [ -z "$_s" ] || [ ! -f "$_s" ]; then
        _RA_SKIP_STATE_MISSING=1
        return 0
    fi
    local _f1 _f2 _f3 _f4 _extra
    while read -r _f1 _f2 _f3 _f4 _extra || [ -n "$_f1" ]; do
        [ -n "$_f1" ] || continue
        case "$_f1" in '#'*) continue ;; esac
        if [ "$_f1" = "__MERGES__" ]; then
            case "$_f2" in ''|*[!0-9]*) _RA_SKIP_STATE_BAD=1; continue ;; esac
            [ -z "$_f3" ] || { _RA_SKIP_STATE_BAD=1; continue; }
            _RA_SKIP_GLOBAL_MERGES="$_f2"
            continue
        fi
        # per-member: exactly 4 fields, fields 3 & 4 are epoch integers.
        if [ -z "$_f4" ] || [ -n "$_extra" ]; then _RA_SKIP_STATE_BAD=1; continue; fi
        case "$_f3" in ''|*[!0-9]*) _RA_SKIP_STATE_BAD=1; continue ;; esac
        case "$_f4" in ''|*[!0-9]*) _RA_SKIP_STATE_BAD=1; continue ;; esac
        _RA_STATE_GREEN["$_f1"]="$_f2"
        _RA_STATE_AT["$_f1"]="$_f3"
        _RA_STATE_MERGES["$_f1"]="$_f4"
        _RA_STATE_NAMES+=("$_f1")
    done < "$_s"
    return 0
}

# _ra_skip_closure_specs <member> — _RA_SKIP_SPECS = the member's computed
# closure (its own file always among them, contract K3), one array element per
# repo-relative pathspec. Never word-split: a glob reaches git verbatim and is
# matched as a pathspec, so a deleted file under it still shows as a delta.
_ra_skip_closure_specs() {
    _RA_SKIP_SPECS=()
    local _list="${_RA_SKIP_CLOSURE[$1]:-}"
    [ -n "$_list" ] || return 0
    mapfile -t _RA_SKIP_SPECS <<< "${_list%$'\n'}"
}

# _ra_skip_stood_down — 0 while a test-unit cache session has `infra` among its
# classes on. DF_VERIFY_UNITS_ON is a comma-joined list of class names.
_ra_skip_stood_down() {
    [ -n "${DF_VERIFY_UNITS:-}" ] || return 1
    case ",${DF_VERIFY_UNITS_ON:-}," in
        *,infra,*) return 0 ;;
    esac
    return 1
}

# _ra_skip_engine <infra-dir> <inbound-role> [member...] — the driver. Called
# from the POOL path AFTER the H3 exclusion filter and BEFORE the pool/serial
# partition. Prints a per-member decision line and returns, in _RA_SKIP_KEPT,
# the members in input order minus each byte-identical mapped one it skips,
# so the caller's `discovered` counts only executed members (exactly like H3
# exclusion). Every path sets _RA_SKIP_KEPT; inert and storm-escape keep all.
_ra_skip_engine() {
    local _infra_dir="$1" _role="$2"
    shift 2
    _RA_SKIP_KEPT=("$@")
    _RA_SKIP_ACTIVE=0
    _RA_SKIP_SKIPPED=()
    _RA_SKIP_MAPPED=()
    _RA_SKIP_EXEC_MAPPED=()

    # Two-key + state-path inert gate. Any miss ⇒ silent no-op (feature off),
    # except a state path the ledgers knob asked for and could not resolve:
    # that misconfigured host runs the full pool LOUDLY, every merge verify.
    [ "${REIFY_RUN_ALL_CONTENT_SKIP:-}" = "1" ] || return 0
    [ "$_role" = "merge" ] || return 0
    ! _ra_skip_stood_down || return 0
    _RA_SKIP_STATE="$(run_all_skip_state_path "$_infra_dir")"
    if [ -z "$_RA_SKIP_STATE" ]; then
        if run_all_ledgers_main_checkout_unresolved "$_infra_dir"; then
            echo "WARNING: run_all.sh content-skip: REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 but no main checkout resolves from '$_infra_dir' — no state path, running full pool (no skips this run); flaky ledger at '$(run_all_flaky_ledger_path "$_infra_dir" "$_RA_CONTENT_SKIP_REPO_ROOT")'"
        fi
        return 0
    fi
    _RA_SKIP_ACTIVE=1

    _RA_SKIP_TOPLEVEL="$(reify_git_env_scrub git -C "$_infra_dir" rev-parse --show-toplevel 2>/dev/null || true)"
    _ra_skip_read_state

    # Storm-escape (fail-open, LOUD): the engine is ACTIVE (state path set) but
    # the state file is absent or contains a malformed line. Never guess or skip
    # on unknown state — emit exactly ONE loud line and run the FULL pool this
    # run (every member kept, no per-member decision lines). This is the
    # flaky-ledger amnesia lesson: degrade loudly, not silently. An unset/empty
    # state path is a DIFFERENT case (feature simply off) already handled by the
    # inert gate above, which returns before this point.
    if [ "$_RA_SKIP_STATE_MISSING" = "1" ] || [ "$_RA_SKIP_STATE_BAD" = "1" ]; then
        echo "WARNING: run_all.sh content-skip: state '$_RA_SKIP_STATE' absent or unparseable — running full pool (no skips this run)"
        return 0
    fi

    # The closures, computed once per run. A failure or timeout takes the same
    # fail-open path as the storm-escape: one loud line, every member kept, no
    # per-member decision lines.
    local _closure_rc=0
    _ra_skip_compute_closures "$_infra_dir" || _closure_rc=$?
    if [ "$_closure_rc" -ne 0 ]; then
        echo "WARNING: run_all.sh content-skip: closure computer failed (rc=$_closure_rc) — running full pool (no skips this run)"
        return 0
    fi

    # Backstop thresholds (PRD §4.2(5)): fail-open to the default on a
    # malformed value (mirrors _ra_flaky_chronic_window's idiom). 0 is a legal value
    # (forces a backstop every run — used to tune/deactivate skipping).
    local _max_age _max_merges _now
    _max_age="${REIFY_RUN_ALL_SKIP_MAX_AGE_HOURS:-24}"
    case "$_max_age" in ''|*[!0-9]*) _max_age=24 ;; esac
    _max_merges="${REIFY_RUN_ALL_SKIP_MAX_MERGES:-25}"
    case "$_max_merges" in ''|*[!0-9]*) _max_merges=25 ;; esac
    _now="${EPOCHSECONDS:-$(date +%s)}"

    local _name _green _rc _wt _names _touch _at _merges_at _age _merges_since
    declare -A _skip_set=()
    local _skipped_any=0
    for _name in "$@"; do
        # Unmapped: no closure row ⇒ never skips (fail-open) ⇒ RUN (unmapped).
        if [ -z "${_RA_SKIP_CLOSURE[$_name]+x}" ]; then
            echo "RUN (unmapped): $_name"
            continue
        fi
        _RA_SKIP_MAPPED["$_name"]=1
        # No green baseline ⇒ cannot prove content-clean ⇒ RUN (no-baseline).
        _green="${_RA_STATE_GREEN[$_name]:-}"
        if [ -z "$_green" ]; then
            echo "RUN (no-baseline): $_name"
            continue
        fi
        _ra_skip_closure_specs "$_name"
        # Committed delta over the closure (green..HEAD): non-zero rc (a diff,
        # or a git error such as a bad sha) ⇒ RUN (delta). Capture a
        # representative touched path (first changed file) for the log line.
        _rc=0
        reify_git_env_scrub git -C "$_RA_SKIP_TOPLEVEL" diff --quiet "$_green" HEAD -- "${_RA_SKIP_SPECS[@]}" 2>/dev/null || _rc=$?
        if [ "$_rc" -ne 0 ]; then
            _names="$(reify_git_env_scrub git -C "$_RA_SKIP_TOPLEVEL" diff --name-only "$_green" HEAD -- "${_RA_SKIP_SPECS[@]}" 2>/dev/null)" || _names=""
            _touch="${_names%%$'\n'*}"
            [ -n "$_touch" ] || _touch="(unknown)"
            echo "RUN (delta): $_name touched=$_touch"
            continue
        fi
        # Worktree delta over the closure (staged/unstaged/untracked) ⇒ RUN
        # (delta). The porcelain first line is `XY <path>`; strip the 3-char
        # status prefix to name the touched path.
        _wt="$(reify_git_env_scrub git -C "$_RA_SKIP_TOPLEVEL" status --porcelain -- "${_RA_SKIP_SPECS[@]}" 2>/dev/null || true)"
        if [ -n "$_wt" ]; then
            _touch="${_wt%%$'\n'*}"
            _touch="${_touch:3}"
            [ -n "$_touch" ] || _touch="(worktree)"
            echo "RUN (delta): $_name touched=$_touch"
            continue
        fi
        # Backstop: force a run at least once per MAX_AGE_HOURS / MAX_MERGES
        # even when content-clean (PRD §4.2(5)). Only checked on the
        # would-otherwise-SKIP path (delta/unmapped/no-baseline already run).
        _at="${_RA_STATE_AT[$_name]:-0}"
        _merges_at="${_RA_STATE_MERGES[$_name]:-0}"
        _age=$(( _now - _at ))
        _merges_since=$(( _RA_SKIP_GLOBAL_MERGES - _merges_at ))
        if [ "$_age" -ge $(( _max_age * 3600 )) ] || [ "$_merges_since" -ge "$_max_merges" ]; then
            echo "RUN (backstop-due): $_name"
            continue
        fi
        # Content-clean AND within the backstop window ⇒ SKIP.
        echo "SKIP (content-clean): $_name green=$_green"
        _skip_set["$_name"]=1
        _skipped_any=1
    done

    for _name in "${!_skip_set[@]}"; do _RA_SKIP_SKIPPED["$_name"]=1; done

    # Executed mapped members (mapped AND not skipped) — the green_sha of each
    # one that passes advances in the post-run ledger write
    # (_ra_skip_state_write). A skipped mapped member keeps its prior entry.
    for _name in "${!_RA_SKIP_MAPPED[@]}"; do
        [ "${_skip_set[$_name]:-0}" = "1" ] || _RA_SKIP_EXEC_MAPPED+=("$_name")
    done

    # The kept list without skipped members (H3-analogous).
    if [ "$_skipped_any" -eq 1 ]; then
        _RA_SKIP_KEPT=()
        for _name in "$@"; do
            [ "${_skip_set[$_name]:-0}" = "1" ] || _RA_SKIP_KEPT+=("$_name")
        done
    fi
    return 0
}

# _ra_skip_state_write [failed-name...] — post-run ledger write (task 5273
# step-12; per member since task 12224). Called once from the exit path with
# the run's failed member names, and writes after EVERY run on which the
# engine was ACTIVE, pass or fail:
#   - each executed mapped member (_RA_SKIP_EXEC_MAPPED) not among the failed
#     names records green_sha=HEAD + a refreshed timestamp +
#     merges_at_last_exec=the bumped global counter (a pass on the serial
#     retry is a pass, as the gate counts it);
#   - each failed member loses its prior row, so its next run is
#     RUN (no-baseline): a member whose last execution failed is never
#     content-skipped;
#   - every other prior entry (skipped members, members not discovered this
#     run) is preserved verbatim;
#   - the global counter bumps by one.
# A member's pass on tree HEAD is evidence about its own closure whatever
# another member did, so one red member never freezes the others' greens.
# Crash-safe rewrite: a temp file renamed into place under the flaky-ledger
# flock idiom (a `.lock` sibling). Fail-open — any error (unwritable path,
# missing flock/git) leaves the run's exit code untouched; this is an
# optimization side effect, never a gate. Under the storm-escape and
# closure-computer-failure paths _RA_SKIP_EXEC_MAPPED is empty, so a missing
# ledger self-heals to a valid one whatever the run's outcome.
_ra_skip_state_write() {
    [ "$_RA_SKIP_ACTIVE" = "1" ] || return 0
    command -v flock >/dev/null 2>&1 || return 0
    local _state="$_RA_SKIP_STATE"
    [ -n "$_state" ] || return 0

    local _head _now _new_global
    _head="$(reify_git_env_scrub git -C "$_RA_SKIP_TOPLEVEL" rev-parse HEAD 2>/dev/null || true)"
    [ -n "$_head" ] || return 0
    _now="${EPOCHSECONDS:-$(date +%s)}"
    _new_global=$(( _RA_SKIP_GLOBAL_MERGES + 1 ))

    # Compose the new ledger body: passing executed mapped members advanced
    # to HEAD, then every prior entry not already written preserved verbatim;
    # a failed member is written nowhere.
    declare -A _written=() _failed=()
    local _m _body=""
    for _m in "$@"; do
        [ -z "$_m" ] || _failed["$_m"]=1
    done
    for _m in "${_RA_SKIP_EXEC_MAPPED[@]+${_RA_SKIP_EXEC_MAPPED[@]}}"; do
        [ "${_written[$_m]:-0}" = "1" ] && continue
        _written["$_m"]=1
        [ "${_failed[$_m]:-0}" = "1" ] && continue
        _body+="$_m $_head $_now $_new_global"$'\n'
    done
    for _m in "${_RA_STATE_NAMES[@]+${_RA_STATE_NAMES[@]}}"; do
        [ "${_written[$_m]:-0}" = "1" ] && continue
        _written["$_m"]=1
        [ "${_failed[$_m]:-0}" = "1" ] && continue
        _body+="$_m ${_RA_STATE_GREEN[$_m]} ${_RA_STATE_AT[$_m]} ${_RA_STATE_MERGES[$_m]}"$'\n'
    done

    mkdir -p "$(dirname "$_state")" 2>/dev/null || true
    local _tmp="${_state}.tmp.$$"
    (
        flock 9 || exit 0
        { printf '__MERGES__ %s\n' "$_new_global"; printf '%s' "$_body"; } > "$_tmp" \
            && mv -f "$_tmp" "$_state"
    ) 9>>"${_state}.lock" 2>/dev/null || true
    rm -f "$_tmp" 2>/dev/null || true
    return 0
}
