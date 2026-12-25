#!/usr/bin/env bash
# tests/infra/run_all_test_preamble_lib.sh — the preamble test_run_all.sh and
# its satellites (test_run_all_{pool,host_infra,flaky,markers,subset}.sh)
# share (task 8696).
#
# It installs the suite's EXIT trap (`trap cleanup EXIT`, removing every dir
# in _TMPDIRS), so a suite that sources it sets no EXIT trap of its own: bash
# EXIT traps do not stack (see test_helpers.sh's warm-lane note).
#
# Provides:
#   RUN_ALL, LOAD_TOLERANCE_LIB, VERIFY_EVENTS   resolved beside this lib
#   _TMPDIRS, cleanup                            dirs removed when the suite exits
#   REIFY_RUN_ALL_FLAKY_LEDGER                   exported, private to the suite
#   run_all_test_require_inputs                  exit 1 on a tree missing its inputs
#   mk_test_mock <path> [exit_code] [bucket]
#   classification_* (run-all-classification-lib.sh, sourced when present)
#   events_count <channel> <event> [FIELD=VALUE...]
#
# Designed to be sourced, not executed directly:
#   source "$SCRIPT_DIR/run_all_test_preamble_lib.sh"

# Source guard — prevent double-sourcing.
if [ "${_REIFY_RUN_ALL_TEST_PREAMBLE_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_RUN_ALL_TEST_PREAMBLE_LIB_SOURCED=1

_RUN_ALL_TEST_PREAMBLE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# classification_stamp_bucket, the bucket pragma's one writer, for mk_test_mock
# and the suites' heredoc members. Guarded so a tree missing it still reaches
# run_all_test_require_inputs; a stamp then fails loudly as an unknown command.
if [ -f "$_RUN_ALL_TEST_PREAMBLE_DIR/run-all-classification-lib.sh" ]; then
    # shellcheck source=run-all-classification-lib.sh
    source "$_RUN_ALL_TEST_PREAMBLE_DIR/run-all-classification-lib.sh"
fi

RUN_ALL="$_RUN_ALL_TEST_PREAMBLE_DIR/run_all.sh"
LOAD_TOLERANCE_LIB="$_RUN_ALL_TEST_PREAMBLE_DIR/load_tolerance_lib.sh"
VERIFY_EVENTS="$_RUN_ALL_TEST_PREAMBLE_DIR/verify_events.py"

_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }
trap cleanup EXIT

# Harness-global default (task #5142 review remediation): isolate the ENTIRE
# suite from the real git-ignored default ledger
# (data/verify-logs/flaky-ledger.jsonl). Any $RUN_ALL invocation that triggers
# a genuine FLAKY reclassification must never append to production state. A
# member that sets its own inline REIFY_RUN_ALL_FLAKY_LEDGER= prefix still
# wins over this export; this default covers every fixture that forgets
# isolation, by construction.
_SUITE_LEDGER_DIR="$(mktemp -d)"
_TMPDIRS+=("$_SUITE_LEDGER_DIR")
export REIFY_RUN_ALL_FLAKY_LEDGER="$_SUITE_LEDGER_DIR/flaky-ledger.jsonl"

# run_all_test_require_inputs: refuse (exit 1, naming each missing path) a tree
# missing run_all.sh or load_tolerance_lib.sh. It never calls test_summary,
# which exits 0 when no assert has run.
run_all_test_require_inputs() {
    local _missing=0
    if [ ! -f "$RUN_ALL" ]; then
        echo "ERROR: RUN_ALL not found at $RUN_ALL"
        _missing=1
    fi
    if [ ! -f "$LOAD_TOLERANCE_LIB" ]; then
        echo "ERROR: LOAD_TOLERANCE_LIB not found at $LOAD_TOLERANCE_LIB"
        _missing=1
    fi
    if [ "$_missing" -ne 0 ]; then
        exit 1
    fi
}

# mk_test_mock <path> [exit_code] [bucket]: writes an executable test_*.sh mock exiting [exit_code] (default 0), stamped with [bucket]'s pragma via classification_stamp_bucket when given.
mk_test_mock() {
    local _path="$1" _exit_code="${2:-0}" _bucket="${3:-}"
    printf '#!/usr/bin/env bash\nexit %s\n' "$_exit_code" > "$_path"
    chmod +x "$_path"
    if [ -n "$_bucket" ]; then
        classification_stamp_bucket "$_bucket" "$_path"
    fi
}

# events_count <channel> <event> [FIELD=VALUE...]: counts matching records (tests/infra/README.md "Verify event channel").
events_count() {
    local _channel="$1" _event="$2" _where=() _clause
    shift 2
    for _clause in "$@"; do
        _where+=(--where "$_clause")
    done
    python3 -I "$VERIFY_EVENTS" query "$_channel" --event "$_event" \
        ${_where[@]+"${_where[@]}"} --count
}
