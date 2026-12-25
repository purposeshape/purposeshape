#!/usr/bin/env bash
# tests/infra/run_all_flaky_ledger_lib.sh — run_all.sh's durable FLAKY ledger
# (task #5142; a lib since task 8689, run-all-runner δ; PRD
# docs/prds/v0_6/run-all-runner-infra-harness.md §8 δ): append one JSONL line
# per member that passed only on its Phase-2.5 serial retry, and warn on a
# chronic offender.
#
# Provides:
#   _ra_flaky_ledger_append <ledger> <infra-dir> <role> <run-id> <name>
#   _ra_flaky_chronic_check <ledger> <n> <m> <name>
#   _ra_flaky_chronic_window <n-var> <m-var>
# Every input arrives as an argument; the lib reads no run_all.sh global.
# Where the ledger lives is run-all-ledger-paths-lib.sh's: run_all.sh resolves
# it once and passes it in.
#
# Knobs: REIFY_RUN_ALL_FLAKY_LEDGER_DISABLE=1 makes the append and the check
# no-ops; REIFY_RUN_ALL_FLAKY_CHRONIC_N (default 3) and
# REIFY_RUN_ALL_FLAKY_CHRONIC_M (default 20) are read by
# _ra_flaky_chronic_window.
#
# Pure observability (INV-4): every function fails open and returns 0.
# Depends on scripts/lib_git_env_scrub.sh (the append's branch read), which it
# sources itself; that lib's source guard makes a second source a no-op.
#
# Source at top level. It imposes no shell option, sets no trap, exports
# nothing and never exits: a missing dependency returns 1 from the source.
# Its test is tests/infra/test_run_all_flaky_ledger_lib.py, which sources it
# alone.

if [ "${_REIFY_RUN_ALL_FLAKY_LEDGER_LIB_SOURCED:-}" = "1" ]; then
    return 0
fi

_RA_FLAKY_LEDGER_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_RA_FLAKY_LEDGER_LIB_GIT_ENV_SCRUB="$_RA_FLAKY_LEDGER_LIB_DIR/../../scripts/lib_git_env_scrub.sh"
if [ ! -f "$_RA_FLAKY_LEDGER_LIB_GIT_ENV_SCRUB" ]; then
    echo "run_all_flaky_ledger_lib.sh: ERROR — scripts/lib_git_env_scrub.sh not found at $_RA_FLAKY_LEDGER_LIB_GIT_ENV_SCRUB" >&2
    return 1
fi
# shellcheck source=scripts/lib_git_env_scrub.sh
source "$_RA_FLAKY_LEDGER_LIB_GIT_ENV_SCRUB" || return 1
_REIFY_RUN_ALL_FLAKY_LEDGER_LIB_SOURCED=1

# ---------------------------------------------------------------------------
# _ra_flaky_ledger_append <ledger> <infra-dir> <role> <run-id> <name>
# (task #5142)
#
# Persists one JSONL line to the durable FLAKY ledger <ledger> recording that
# <name> passed on the Phase-2.5 serial retry in run <run-id>, with the
# inbound verify <role> and the branch checked out at <infra-dir> --
# otherwise the only trace of a "flaky" reclassification is the transient
# `=== FLAKY ...` stdout line, which nothing archives or counts across runs.
#
# Pure observability, strictly additive (INV-4): fails OPEN (silent no-op)
# when REIFY_RUN_ALL_FLAKY_LEDGER_DISABLE=1, jq or flock is missing, or the
# ledger path/parent is unwritable -- a pure-observability subsystem must
# never break the suite. Crash-safe append via the repo's subshell-flock
# idiom (mirrors scripts/lib_slot_acquire.sh / lib_lane_x_flock.sh) into a
# dedicated `.lock` sibling file, so lock acquisition never contends with a
# reader opening the ledger itself.
# ---------------------------------------------------------------------------
_ra_flaky_ledger_append() {
    local _ledger="$1" _infra_dir="$2" _role="$3" _run_id="$4" _name="$5"
    [ "${REIFY_RUN_ALL_FLAKY_LEDGER_DISABLE:-}" = "1" ] && return 0
    command -v jq >/dev/null 2>&1 || return 0
    command -v flock >/dev/null 2>&1 || return 0

    local _branch _task _line
    _branch="$(reify_git_env_scrub git -C "$_infra_dir" rev-parse --abbrev-ref HEAD 2>/dev/null || true)"
    [ -n "$_branch" ] || _branch="unknown"
    case "$_branch" in
        task/*) _task="${_branch#task/}" ;;
        *) _task="unknown" ;;
    esac

    _line="$(jq -cn \
        --arg ts "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
        --arg test "$_name" \
        --arg role "$_role" \
        --arg task "$_task" \
        --arg branch "$_branch" \
        --arg run_id "$_run_id" \
        '{ts:$ts,test:$test,role:$role,task:$task,branch:$branch,run_id:$run_id}' 2>/dev/null || true)"
    [ -n "$_line" ] || return 0

    mkdir -p "$(dirname "$_ledger")" 2>/dev/null || true
    ( flock 9 || exit 0; printf '%s\n' "$_line" >> "$_ledger" ) 9>>"${_ledger}.lock" 2>/dev/null || true
    return 0
}

# ---------------------------------------------------------------------------
# _ra_flaky_chronic_check <ledger> <n> <m> <name>  (task #5142)
#
# Scans the durable FLAKY ledger <ledger> and, when <name> appears in >=<n>
# of the last <m> DISTINCT recorded run_ids, emits a loud `WARNING: chronic flaky member ...` line to STDERR. "Last M
# runs" = the last M distinct run_ids present in the ledger file, which is
# append-only in chronological order -- a run with zero flaky members writes
# no ledger line by design, so M is necessarily measured over recorded/
# flaky runs only (see design_decisions in the task plan).
#
# Pure observability, strictly additive (INV-4): this NEVER touches the
# exit code or any stdout line -- hard-failing on repeat offenders is a
# policy explicitly deferred to Leo (2026-07-08 flakiness survey; task
# #5142). Fails OPEN (silent no-op) when REIFY_RUN_ALL_FLAKY_LEDGER_DISABLE=1,
# jq is missing, or the ledger file is absent/empty -- a pure-observability
# subsystem must never break the suite.
# ---------------------------------------------------------------------------
_ra_flaky_chronic_check() {
    local _ledger="$1" _n="$2" _m="$3" _name="$4"
    [ "${REIFY_RUN_ALL_FLAKY_LEDGER_DISABLE:-}" = "1" ] && return 0
    command -v jq >/dev/null 2>&1 || return 0
    [ -s "$_ledger" ] || return 0

    local _count
    _count="$(jq -r '[.run_id,.test]|@tsv' "$_ledger" 2>/dev/null | awk -F'\t' -v name="$_name" -v m="$_m" '
        {
            if (!($1 in seen)) {
                order[++n] = $1
                seen[$1] = 1
            }
            if ($2 == name) {
                hit[$1] = 1
            }
        }
        END {
            start = n - m + 1
            if (start < 1) start = 1
            count = 0
            for (i = start; i <= n; i++) {
                if (hit[order[i]] == 1) count++
            }
            print count
        }
    ' 2>/dev/null || true)"
    case "$_count" in
        ''|*[!0-9]*) return 0 ;;
    esac
    [ "$_count" -ge "$_n" ] || return 0

    echo "WARNING: chronic flaky member $_name (flaky in $_count of last $_m recorded runs; N=$_n) -- run_all.sh serial retry-once is masking it; observability only, not hard-failing (policy deferred, task #5142)" >&2
    return 0
}

# _ra_flaky_chronic_window <n-var> <m-var> -- the chronic-offender scan's
# thresholds (task #5142): N from REIFY_RUN_ALL_FLAKY_CHRONIC_N (default 3)
# and M from REIFY_RUN_ALL_FLAKY_CHRONIC_M (default 20), set into the two
# named variables. Pure observability / strictly additive (INV-4), mirroring
# run_all.sh's REIFY_RUN_ALL_PROGRESS_SECS idiom: a malformed or < 1 value
# fails OPEN to the default rather than exiting -- see _ra_flaky_chronic_check.
_ra_flaky_chronic_window() {
    local _rfcw_n="${REIFY_RUN_ALL_FLAKY_CHRONIC_N:-3}" _rfcw_m="${REIFY_RUN_ALL_FLAKY_CHRONIC_M:-20}"
    case "$_rfcw_n" in
        ''|*[!0-9]*) _rfcw_n=3 ;;
    esac
    [ "$_rfcw_n" -ge 1 ] || _rfcw_n=3
    case "$_rfcw_m" in
        ''|*[!0-9]*) _rfcw_m=20 ;;
    esac
    [ "$_rfcw_m" -ge 1 ] || _rfcw_m=20
    printf -v "$1" '%s' "$_rfcw_n"
    printf -v "$2" '%s' "$_rfcw_m"
}
