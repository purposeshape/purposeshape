#!/usr/bin/env bash
# scripts/lib_lane_entry.sh — the warm-lane entry helpers, SPOT.
#
# Two questions a warm-lane script asks about one entry of a worktrees dir:
#   lane_entry_matches_glob <value> <comma-separated-globs>
#       Does <value> match any of the globs? Returns 0 on a match, 1 otherwise;
#       prints nothing.
#   lane_entry_is_git_worktree <dir>
#       Is <dir> an existing directory git resolves as a work tree (or a git
#       dir)? Returns 0 or 1, never git's own status; prints nothing.
#
# Every input is a parameter: no caller global is read, no argv parsing, no
# `set -e` / `pipefail` / shopt side effect on a sourcing script, and every
# working name is `local`. lane_entry_is_git_worktree runs `git rev-parse` and
# nothing that writes; lane_entry_matches_glob runs no external command.
# tests/infra/test_warm_lane_audit.sh Block W pins each helper's answers and
# this purity contract at the lib's own seam.
#
# Consumer: scripts/warm-lane-audit.sh. scripts/warm-lane-gc.sh keeps its own
# copies of both helpers (_matches_glob, _is_git_worktree) under the 2026-12-17
# ruling, which leaves reify's gc rollback copy unchanged;
# tests/infra/adoption-ratchet.manifest's entry-helper-def row holds every
# other warm-lane script to none.

# lane_entry_matches_glob <value> <comma-separated-globs>
lane_entry_matches_glob() {
    local value="${1:-}" g
    local -a globs=()
    # Split with read: an unquoted list would also pathname-expand each glob
    # against the caller's CWD (tests/infra/test_warm_lane_audit.sh Block U).
    IFS=, read -r -a globs <<< "${2:-}"
    for g in "${globs[@]+"${globs[@]}"}"; do
        # shellcheck disable=SC2254
        case "$value" in
            $g) return 0 ;;
        esac
    done
    return 1
}

# lane_entry_is_git_worktree <dir>
lane_entry_is_git_worktree() {
    local dir="${1:-}"
    [ -d "$dir" ] || return 1
    # `|| return 1`: git's own failure status (128 outside a repository) is not
    # passed through, so the predicate answers exactly 0 or 1.
    git -C "$dir" rev-parse --git-dir >/dev/null 2>&1 || return 1
}
