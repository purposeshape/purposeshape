#!/usr/bin/env bash
# tests/infra/run-all-ledger-paths-lib.sh — where run_all.sh's two durable
# ledgers live: the flaky ledger (merge-gate-health W5a) and the content-skip
# state (merge-gate-riders δ / task 5276) (task 11421).
#
# Sourced by tests/infra/run_all.sh, which resolves each path once per run. The
# anchor (run_all's INFRA_DIR) and the repo root arrive as arguments, and
# nothing here reads a caller global.
#
# KNOBS (environment variables):
#   REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT
#       "1" puts both ledgers in <main checkout of the anchor>/data/verify-logs/,
#       so each verify host keeps them in its own main checkout, which survives
#       the reseed that wipes its _merge-verify lane. Any other value is off.
#       How the main checkout is derived: scripts/lib_main_checkout.sh.
#   REIFY_RUN_ALL_FLAKY_LEDGER / REIFY_RUN_ALL_SKIP_STATE
#       explicit paths; when non-empty they win over the knob. An empty value
#       is the same as unset.
#
# With neither, or when the main checkout cannot be resolved, the flaky ledger
# falls back to <repo root>/data/verify-logs/ and the skip state is empty,
# which keeps the content-skip engine inert.
#
# Imposes no shell option on its caller, sets no trap, exports nothing and
# never exits the caller's shell.

# Source guard: sourcing twice is a no-op.
if [ "${_REIFY_RUN_ALL_LEDGER_PATHS_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_RUN_ALL_LEDGER_PATHS_LIB_SOURCED=1

_RUN_ALL_LEDGER_PATHS_MAIN_CHECKOUT_LIB="$(dirname "${BASH_SOURCE[0]}")/../../scripts/lib_main_checkout.sh"
if [ -r "$_RUN_ALL_LEDGER_PATHS_MAIN_CHECKOUT_LIB" ]; then
    source "$_RUN_ALL_LEDGER_PATHS_MAIN_CHECKOUT_LIB"
fi

# _run_all_ledger_path <explicit> <basename> <anchor> [<fallback-root>]
_run_all_ledger_path() {
    local explicit="$1" basename="$2" anchor="$3" fallback_root="${4:-}"
    local main
    if [ -n "$explicit" ]; then
        printf '%s\n' "$explicit"
    elif [ "${REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT:-}" = "1" ] \
        && declare -F reify_main_checkout >/dev/null \
        && main="$(reify_main_checkout "$anchor" 2>/dev/null)" \
        && [ -n "$main" ]; then
        printf '%s\n' "$main/data/verify-logs/$basename"
    elif [ -n "$fallback_root" ]; then
        printf '%s\n' "$fallback_root/data/verify-logs/$basename"
    fi
    return 0
}

# run_all_flaky_ledger_path <anchor> <repo-root>: the flaky ledger's path.
run_all_flaky_ledger_path() {
    _run_all_ledger_path "${REIFY_RUN_ALL_FLAKY_LEDGER:-}" flaky-ledger.jsonl "$1" "$2"
}

# run_all_skip_state_path <anchor>: the content-skip state's path, or nothing.
run_all_skip_state_path() {
    _run_all_ledger_path "${REIFY_RUN_ALL_SKIP_STATE:-}" run-all-skip-state.json "$1"
}
