#!/usr/bin/env bash
# scripts/lib_warm_lane_worktrees.sh — Owns the warm-lane WORKTREES-dir input
# contract, in one place, for the five scripts that take that dir as input:
# warm-lane-lock-guard.sh, warm-lane-audit.sh, warm-lane-gc.sh,
# warm-lane-gc-sweep.sh and warm-lane-preflight.sh (Check 6).
#
# The contract (PRD docs/prds/v0_6/warm-lane-scripts-one-lock-one-env-one-oracle.md
# L2, D4/D5; task 8635):
#   - REIFY_WARM_LANE_WORKTREES names the worktrees dir (the dir holding the
#     lanes and their `<lane>.lock` siblings).
#   - REIFY_WARM_LANE_MOUNT keeps its one meaning: the XFS mount, which holds
#     base/ and worktrees/. With only the mount set, the worktrees dir is
#     <mount>/worktrees.
#   - An explicit flag beats both; the caller applies that, since only it parses
#     its own argv.
#   - Four alias names are retired, and setting any of them is a wiring error.
#
# Each consumer reads the env names ITSELF and passes the values in, so this
# lib reads no globals but its own retired-name list.
#
# FUNCTIONS (defined when sourced):
#   warm_lane_worktrees_resolve <worktrees_value> <xfs_mount>
#       Prints <worktrees_value> unchanged when it is non-empty; otherwise
#       `${xfs_mount%/}/worktrees` when <xfs_mount> is non-empty; otherwise
#       nothing. Always returns 0. Runs no commands.
#
#   warm_lane_worktrees_refuse_retired
#       For each name in WARM_LANE_WORKTREES_RETIRED that is set non-empty,
#       writes one stderr line naming it and REIFY_WARM_LANE_WORKTREES. Returns
#       2 if any fired, else 0. Callers: `warm_lane_worktrees_refuse_retired ||
#       exit 2`, right after argument parsing and before acting.
#
#   warm_lane_worktrees_warn_if_mount <dir>
#       When <dir> has a worktrees/ child and no lane lock among its entries —
#       the shape of the XFS mount, not of a worktrees dir — prints a one-line
#       note on STDOUT and returns 0, so the caller routes it through its own
#       stderr helper. Otherwise prints nothing and returns 1. A predicate, not
#       a refusal (D5): the caller still uses <dir> as given.
#       The lane-lock glob is BUILT by lane_lock_path (scripts/lib_lane_lock.sh)
#       applied to `<dir>/*`, so the lock suffix keeps its one home there and
#       this check follows any change to it. PRECONDITION: the caller has
#       sourced scripts/lib_lane_lock.sh (both callers, warm-lane-lock-guard.sh
#       and warm-lane-audit.sh, do). Without it the predicate writes one stderr
#       line naming the missing function and returns 2, printing no note.
#
# Sourced, never executed: no `set -e`, no `exit`.

# The ONE list of retired worktrees-dir alias names. Each was a script-private
# spelling of the worktrees dir; REIFY_WARM_LANE_WORKTREES replaces all four.
WARM_LANE_WORKTREES_RETIRED=(
    REIFY_WARM_LANE_GC_MOUNT
    REIFY_WARM_LANE_GC_WORKTREES_DIR
    REIFY_WARM_LANE_GC_SWEEP_MOUNT
    REIFY_LANE_LEAK_WORKTREES
)

warm_lane_worktrees_resolve() {
    local worktrees="${1:-}" mount="${2:-}"
    if [ -n "$worktrees" ]; then
        printf '%s\n' "$worktrees"
    elif [ -n "$mount" ]; then
        printf '%s\n' "${mount%/}/worktrees"
    fi
    return 0
}

warm_lane_worktrees_refuse_retired() {
    local name fired=0
    for name in "${WARM_LANE_WORKTREES_RETIRED[@]}"; do
        if [ -n "${!name:-}" ]; then
            printf 'ERROR: %s is retired; set REIFY_WARM_LANE_WORKTREES (the warm-lane worktrees dir; default $REIFY_WARM_LANE_MOUNT/worktrees) and unset %s\n' \
                "$name" "$name" >&2
            fired=1
        fi
    done
    [ "$fired" -eq 0 ] || return 2
    return 0
}

warm_lane_worktrees_warn_if_mount() {
    local dir="${1:-}" lock_glob
    [ -n "$dir" ] || return 1
    [ -d "$dir/worktrees" ] || return 1
    if ! declare -F lane_lock_path >/dev/null; then
        printf 'warm_lane_worktrees_warn_if_mount: lane_lock_path is not defined; source scripts/lib_lane_lock.sh first\n' >&2
        return 2
    fi
    # The glob of every lane lock directly under <dir>: lane_lock_path names the
    # lock of a lane called `*`, which is the lock of any lane.
    lock_glob="$(lane_lock_path "${dir%/}/*")"
    if compgen -G "$lock_glob" >/dev/null; then
        return 1
    fi
    printf '%s looks like the XFS mount (a worktrees/ child, no lane locks); pass the worktrees dir: --mount %s/worktrees or REIFY_WARM_LANE_WORKTREES\n' \
        "$dir" "${dir%/}"
    return 0
}
