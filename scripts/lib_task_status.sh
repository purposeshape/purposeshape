#!/usr/bin/env bash
# scripts/lib_task_status.sh — the warm-lane status-oracle consumer contract, SPOT.
#
# A status oracle is an executable invoked as `<cmd> <task_id>` that prints the
# task's stored status on stdout. How a consumer READS that answer, and which
# answers count as terminal, is defined ONCE, here. The first-party oracle is
# scripts/lane-task-status.sh; its own side of the contract (what it prints,
# that it always exits 0) lives in its header.
#
# Consumers (each sources this file; none may re-inline the pipeline or the
# done|cancelled predicate — tests/infra/adoption-ratchet.manifest holds both
# at zero across scripts/warm-lane-*.sh):
#   scripts/warm-lane-audit.sh                  — --status-cmd: backing and pin
#                                                 status columns
#   scripts/warm-lane-preflight.sh              — Check 6, the advisory
#                                                 terminal-task lane-leak scan
#   scripts/warm-lane-degenerate-ref-check.sh   — --audit's --status-cmd
# scripts/warm-lane-gc.sh is NOT a consumer: it no longer consults an oracle.
#
# The contract, exactly as the functions below implement it:
#   * The RAW status is the oracle's stdout with EVERY whitespace character
#     deleted (surrounding and embedded alike). The oracle's stderr is
#     discarded.
#   * The oracle's exit status does not void what it printed: the pipeline's
#     status is ignored and its output is used as is. An oracle that prints
#     nothing — whatever its exit status — reads as empty.
#   * An empty cmd, an empty id (the oracle is then never invoked), or a cmd
#     that cannot be executed all read as empty.
#   * Empty means UNKNOWN. Only `done` and `cancelled` (case-sensitive) are
#     TERMINAL; every other non-empty status is NON-TERMINAL.
#
# Purity contract — every function here takes all of its input as explicit
# parameters. No caller global is read (the consumer passes its own oracle
# command in), no git invocation, no argv parsing, no `set -e` / `pipefail` /
# shopt side effect on a sourcing script, no variable left behind (every
# working name is `local`), and no stdout beyond each function's documented
# result. Every function returns 0. That is what makes this file safe to
# `source` from a script running under `set -euo pipefail`.
# tests/infra/test_lib_task_status.sh pins each function's answers and this
# purity contract, and checks that the three consumers agree end to end.

# task_status_raw <cmd> <id>
# Prints the RAW status the oracle <cmd> answers for task <id>, or nothing.
task_status_raw() {
    local cmd="${1:-}" id="${2:-}"
    [ -n "$cmd" ] && [ -n "$id" ] || return 0
    # `|| true` covers the whole pipeline: under the caller's pipefail a
    # non-zero oracle exit would otherwise fail it even though `tr` succeeds.
    "$cmd" "$id" 2>/dev/null | tr -d '[:space:]' || true
    return 0
}

# task_status_bucket <raw>
# Prints `terminal`, `unknown` or `non-terminal` for a RAW status.
task_status_bucket() {
    case "${1:-}" in
        done|cancelled) printf 'terminal' ;;
        '')             printf 'unknown' ;;
        *)              printf 'non-terminal' ;;
    esac
    return 0
}

# task_branch_id <branch>
# Prints NNNN for a branch named exactly task/NNNN (NNNN all digits), or nothing.
task_branch_id() {
    case "${1:-}" in
        task/*)
            local id="${1#task/}"
            case "$id" in
                ''|*[!0-9]*) ;;
                *) printf '%s' "$id" ;;
            esac
            ;;
    esac
    return 0
}
