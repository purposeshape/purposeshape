#!/usr/bin/env bash
# tests/infra/harness-layout-lib.sh — the consolidatable-crate set.
#
# SINGLE SOURCE OF TRUTH for the 5 crates subject to the harness-layout
# contract (docs/contributor/harness-layout-contract.md). Readers:
# scripts/reify_verify/selection.py's CONSOLIDATABLE_CRATES, the task-tier
# selector's crate set; and scripts/harness_layout.py's `check`, which reds a
# crate on which this set and `autotests = false` disagree. Which test files are cargo
# targets, the standalone set, the code-line cap and undeclared members are
# scripts/harness_layout.py's, not this lib's.
#
# Designed to be sourced, not executed directly:
#   source "$(dirname "${BASH_SOURCE[0]}")/harness-layout-lib.sh"
#
# Provides:
#   harness_layout_consolidatable_crates   the 5 consolidatable crates, one
#                                          per line.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_HARNESS_LAYOUT_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_HARNESS_LAYOUT_LIB_SOURCED=1

# _HL_CRATES — THE single definition (G7) of the 5 crates whose top-level
# tests/*.rs are subject to the C1 layout contract. reify-solver-elastic /
# reify-eval-fea-tests are deliberately NOT here (they host only override +
# permanently-standalone binaries — out of the consolidation contract's
# scope). harness_layout_consolidatable_crates (below) prints it verbatim.
declare -ga _HL_CRATES=(reify-cli reify-syntax reify-kernel-occt reify-eval reify-compiler)

# harness_layout_consolidatable_crates — see _HL_CRATES above.
harness_layout_consolidatable_crates() {
    printf '%s\n' "${_HL_CRATES[@]}"
}
