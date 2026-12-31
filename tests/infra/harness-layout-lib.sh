#!/usr/bin/env bash
# tests/infra/harness-layout-lib.sh — the consolidatable-crate set.
#
# The crates subject to the harness-layout contract
# (docs/contributor/harness-layout-contract.md) are the ones that declare
# `harness_consolidatable = true` under [package.metadata.reify-scope] in their
# Cargo.toml. scripts/harness_layout.py's `check` holds each declaration equal
# to that crate's `autotests = false`. Reader:
# scripts/reify_verify/selection.py's CONSOLIDATABLE_CRATES, the task-tier
# selector's crate set. Which test files are cargo targets, the standalone set,
# the code-line cap and undeclared members are scripts/harness_layout.py's, not
# this lib's.
#
# Designed to be sourced, not executed directly:
#   source "$(dirname "${BASH_SOURCE[0]}")/harness-layout-lib.sh"
#
# Provides:
#   harness_layout_consolidatable_crates   the declaring crates, sorted, one
#                                          per line. Non-zero with the reason on
#                                          stderr when a manifest or a
#                                          declaration cannot be read, or when
#                                          no crate declares the key.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_HARNESS_LAYOUT_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_HARNESS_LAYOUT_LIB_SOURCED=1

_HARNESS_LAYOUT_LIB_REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

harness_layout_consolidatable_crates() {
    python3 -S "$_HARNESS_LAYOUT_LIB_REPO_ROOT/scripts/reify_path_attribution.py" scope-members harness_consolidatable
}
