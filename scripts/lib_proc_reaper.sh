#!/usr/bin/env bash
# scripts/lib_proc_reaper.sh — host-wide orphaned test-binary reaper (Layer B).
#
# Run directly; `reap-orphans` is its only entry point. Invoked by
# scripts/reap-orphaned-test-binaries.sh and by tests/infra/test_proc_reaper.sh.
#
# Layer A, the in-process teardown of a verify run, is the Python executor's
# (scripts/reify_verify/teardown.py::tear_down). Both layers:
# docs/notes/orphaned-test-binary-reaper.md.
#
# KNOBS for reap-orphans subcommand:
#   REIFY_REAPER_DEPS_GLOB        glob for candidate exe paths
#                                 (default: */target/debug/deps/* */target/release/deps/*)
#   REIFY_REAPER_MIN_AGE_SECS     minimum process age in seconds (default 7200)
#   REIFY_REAPER_ORPHAN_PPIDS     space-separated PPIDs considered orphan parents
#                                 (default: 1)
#   REIFY_REAPER_COMMS            space-separated comm names of orphan-parent procs
#                                 (default: systemd init)
#   REIFY_REAPER_UID              UID to filter by (default: $(id -u))
#   REIFY_REAPER_PS_TIMEOUT       max seconds for the host-wide ps scan (default 15)
#                                 On timeout: emits a WARNING and skips the sweep cycle.
#   REIFY_REAPER_PS_PPID_TIMEOUT  max seconds for per-candidate parent-comm ps (default 5)
#
# Direct-exec usage (standalone sweep):
#   REIFY_REAPER_DEPS_GLOB=... REIFY_REAPER_MIN_AGE_SECS=0 \
#     ./scripts/lib_proc_reaper.sh reap-orphans [--dry-run]
#
# --dry-run also reports candidates that matched the deps-glob + age filters
# but were SPARED by the orphan-PPID/ancestry gate (ancestry-intact / live
# process) as "spared (non-orphan/live ancestry): ..." — audit visibility for
# confirming the reaper cannot false-kill a live job (e.g. esc-5020). This
# reporting is dry-run only: the real sweep stays silent on spares so it
# doesn't spam one line per live deps-glob binary on a busy host.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_LIB_PROC_REAPER_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_LIB_PROC_REAPER_SH_SOURCED=1

# ---------------------------------------------------------------------------
# _reaper_bounded_ps <secs> <ps-args...>
#   Run `ps <ps-args>` under a wall-clock bound of <secs> seconds using GNU
#   `timeout` (when available on PATH); falls back to bare `ps` for portability.
#   Exit code is propagated verbatim — callers may inspect $? for 124 (timeout).
#   Mirrors the `command -v timeout` guard pattern in lib_portable.sh.
# ---------------------------------------------------------------------------
_reaper_bounded_ps() {
    local _secs="$1"
    shift
    if command -v timeout >/dev/null 2>&1; then
        timeout "$_secs" ps "$@"
    else
        ps "$@"
    fi
}

# ---------------------------------------------------------------------------
# _reaper_reap_orphans [--dry-run]
#   Scan running processes owned by REIFY_REAPER_UID whose resolved exe
#   (/proc/<pid>/exe) matches REIFY_REAPER_DEPS_GLOB, whose PPID is in
#   REIFY_REAPER_ORPHAN_PPIDS or whose parent comm is in REIFY_REAPER_COMMS,
#   and whose age exceeds REIFY_REAPER_MIN_AGE_SECS.  SIGKILL candidates
#   unless --dry-run.
# ---------------------------------------------------------------------------
_reaper_reap_orphans() {
    local _dry_run=0
    [ "${1:-}" = "--dry-run" ] && _dry_run=1

    local _deps_glob="${REIFY_REAPER_DEPS_GLOB:-*/target/debug/deps/* */target/release/deps/*}"
    local _min_age="${REIFY_REAPER_MIN_AGE_SECS:-7200}"
    local _orphan_ppids="${REIFY_REAPER_ORPHAN_PPIDS:-1}"
    local _reaper_comms="${REIFY_REAPER_COMMS:-systemd init}"
    local _uid="${REIFY_REAPER_UID:-$(id -u)}"

    # Scan all PIDs owned by the target UID in a single ps pass (pid, ppid, etimes).
    # Single invocation is far faster than N×2 per-PID ps calls on busy hosts.
    # Bounded by REIFY_REAPER_PS_TIMEOUT (default 15s): captures output to a var so
    # timeout exit code 124 is observable; on timeout, emits a WARNING and skips
    # this sweep cycle (non-silent, returns promptly — esc-4889-94 fix).
    local _ps_out _ps_rc
    _ps_rc=0
    _ps_out="$(_reaper_bounded_ps "${REIFY_REAPER_PS_TIMEOUT:-15}" \
        -u "$_uid" -o pid=,ppid=,etimes= 2>/dev/null)" || _ps_rc=$?
    if [ "${_ps_rc}" -eq 124 ] 2>/dev/null; then
        echo "lib_proc_reaper.sh: WARNING: host-wide ps scan exceeded ${REIFY_REAPER_PS_TIMEOUT:-15}s under load; skipping orphan sweep this cycle" >&2
        return 0  # deterministic skip: discard any partial ps output captured before SIGKILL
    fi
    # Split once with read: an unquoted expansion would also pathname-expand
    # the deps globs against the caller's CWD (test_proc_reaper.sh Part 10).
    # -d '' reads past newlines, so one-entry-per-line lists keep every line;
    # read then reports EOF, hence || true.
    local -a _deps_globs=() _orphan_ppid_list=() _reaper_comm_list=()
    IFS=$' \t\n' read -r -d '' -a _deps_globs <<< "$_deps_glob" || true
    IFS=$' \t\n' read -r -d '' -a _orphan_ppid_list <<< "$_orphan_ppids" || true
    IFS=$' \t\n' read -r -d '' -a _reaper_comm_list <<< "$_reaper_comms" || true
    local _pid _ppid _etimes _exe _ppid_comm _glob _matched
    while read -r _pid _ppid _etimes; do
        _pid="${_pid# }"; _pid="${_pid% }"
        _ppid="${_ppid# }"; _ppid="${_ppid% }"
        _etimes="${_etimes# }"; _etimes="${_etimes% }"
        [ -n "$_pid" ] && [ -n "$_ppid" ] && [ -n "$_etimes" ] || continue

        # Age filter first (cheap) — skip before any further work.
        [ "$_etimes" -ge "$_min_age" ] 2>/dev/null || continue

        # Resolve exe via /proc/<pid>/exe (spoof-proof, works with copied binaries).
        _exe=$(readlink "/proc/${_pid}/exe" 2>/dev/null || echo "")
        [ -n "$_exe" ] || continue

        # Deps-glob filter: check against each glob pattern.
        _matched=0
        for _glob in "${_deps_globs[@]+"${_deps_globs[@]}"}"; do
            # shellcheck disable=SC2254
            case "$_exe" in
                $_glob) _matched=1; break ;;
            esac
        done
        [ "$_matched" -eq 1 ] || continue

        # PPID filter: PPID must be in orphan set OR parent comm must be in comms set.
        _ppid_comm=$(_reaper_bounded_ps "${REIFY_REAPER_PS_PPID_TIMEOUT:-5}" -o comm= -p "$_ppid" 2>/dev/null | tr -d ' ' || echo "")
        _matched=0
        local _opid _comm
        for _opid in "${_orphan_ppid_list[@]+"${_orphan_ppid_list[@]}"}"; do
            [ "$_ppid" = "$_opid" ] && { _matched=1; break; }
        done
        if [ "$_matched" -eq 0 ]; then
            for _comm in "${_reaper_comm_list[@]+"${_reaper_comm_list[@]}"}"; do
                [ "$_ppid_comm" = "$_comm" ] && { _matched=1; break; }
            done
        fi
        if [ "$_matched" -eq 0 ]; then
            if [ "$_dry_run" -eq 1 ]; then
                echo "reap-orphans [dry-run]: spared (non-orphan/live ancestry): pid=$_pid exe=$_exe age=${_etimes}s ppid=$_ppid ppid_comm=$_ppid_comm" >&2
            fi
            continue
        fi

        # Candidate found.
        if [ "$_dry_run" -eq 1 ]; then
            echo "reap-orphans [dry-run]: pid=$_pid exe=$_exe age=${_etimes}s ppid=$_ppid" >&2
        else
            echo "reap-orphans: killing pid=$_pid exe=$_exe age=${_etimes}s ppid=$_ppid" >&2
            kill -9 "$_pid" 2>/dev/null || true
        fi
    done <<< "$_ps_out"
}

# ---------------------------------------------------------------------------
# Main guard — direct execution dispatches reap-orphans subcommand.
# ---------------------------------------------------------------------------
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
    case "${1:-}" in
        reap-orphans)
            shift
            _reaper_reap_orphans "$@"
            ;;
        *)
            echo "Usage: $(basename "$0") reap-orphans [--dry-run]" >&2
            exit 1
            ;;
    esac
fi
