#!/usr/bin/env bash
# tests/infra/land_fixture_lib.sh — install the REAL scripts/land.sh, and every
# file it runs before the merge gate, into a throwaway fixture repo.
#
# Consumers: tests/infra/test_land_script.sh (make_repo) and
# tests/infra/test_verify_semaphore_wiring.sh (Section 3b, make_land_repo).
# Both run the real land.sh, which fails closed when a file it runs is absent,
# so a file land.sh starts to run is added here, once, for both.
#
# Copies files only: no git calls, and no pre-merge-commit, since each consumer
# writes its own stub gate.
#
# Not test_*-named, so run_all.sh does not discover it as a member.
#
# Usage:
#   [ -f "$SCRIPT_DIR/land_fixture_lib.sh" ] || { echo "ERROR: land_fixture_lib.sh not found at $SCRIPT_DIR/land_fixture_lib.sh"; exit 1; }
#   source "$SCRIPT_DIR/land_fixture_lib.sh"

# install_land_runtime <dir>: copy land.sh's runtime closure from this
# checkout into <dir>/scripts and <dir>/hooks, marking the executed files
# executable. Returns non-zero on the first failed copy.
install_land_runtime() {
    local dir=$1 src f
    local -a executed=(
        scripts/land.sh
        scripts/hooks-armed-guard.sh
        scripts/setup-main-gate-worktree-config.sh
        hooks/reference-transaction
    )
    local -a sourced=(
        scripts/lib_worktree_hooks_pin.sh
        scripts/lib_git_env_scrub.sh
        hooks/main-gate-lib.sh
    )
    src="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)" || return 1
    mkdir -p "$dir/scripts" "$dir/hooks" || return 1
    for f in "${executed[@]}" "${sourced[@]}"; do
        cp "$src/$f" "$dir/$f" || return 1
    done
    for f in "${executed[@]}"; do
        chmod +x "$dir/$f" || return 1
    done
}
