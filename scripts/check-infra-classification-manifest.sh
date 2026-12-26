#!/usr/bin/env bash
# scripts/check-infra-classification-manifest.sh [infra-dir] — the bucket
# pragma validator, verify's first plan entry (tasks 5252, 9303).
#
# Every tests/infra member (a test_*.sh other than test_helpers.sh) declares
# its run_all.sh bucket with exactly one `# run-all-bucket: <bucket>` line in
# its first 20 lines (tests/infra/README.md "Member header"). This gate names
# every member without one, with the reason, and exits 1; run_all.sh would
# otherwise record each as a FAIL without running it. The grammar, discovery
# and accessors are tests/infra/run-all-classification-lib.sh's; this script
# only reports them.
#
# Once every member is classified, it also checks that every well-formed row
# of [infra-dir]/run-all-spawn-weights.manifest (as
# tests/infra/run-all-spawn-order-lib.sh parses it; an absent file has none)
# names a pool member. That is task 11180's rule, which
# tests/infra/test_run_all_spawn_order.py checks over the real tree in the
# full run_all. A reclassification edits the member's own pragma, and
# scripts/verify-pipeline-infra-tests.txt routes only exact paths, so this
# gate is the rule's branch-scope arm.
#
# [infra-dir] defaults to tests/infra. A missing directory, or one with no
# members, is refused rather than passed vacuously. On success the per-bucket
# counts, derived from the pragmas, go to stdout; nothing stores them.
#
# Exit 0 clean; 1 on any unclassified member, a spawn-weights row naming no
# pool member, or a vacuous dir; 64 on usage.
set -euo pipefail

err() { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; }

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LIB="$REPO_ROOT/tests/infra/run-all-classification-lib.sh"
SPAWN_ORDER_LIB="$REPO_ROOT/tests/infra/run-all-spawn-order-lib.sh"

if [ "$#" -gt 1 ]; then
    err "usage: $(basename "$0") [infra-dir]"
    exit 64
fi
dir="${1:-$REPO_ROOT/tests/infra}"
label="${1:-tests/infra}"

if [ ! -f "$LIB" ]; then
    err "infra-classification gate: classification lib not found at $LIB"
    exit 1
fi
# shellcheck source=tests/infra/run-all-classification-lib.sh
source "$LIB"
if [ ! -f "$SPAWN_ORDER_LIB" ]; then
    err "infra-classification gate: spawn-order lib not found at $SPAWN_ORDER_LIB"
    exit 1
fi
# shellcheck source=tests/infra/run-all-spawn-order-lib.sh
source "$SPAWN_ORDER_LIB"

if [ ! -d "$dir" ]; then
    err "infra-classification gate: $label is not a directory"
    exit 1
fi
members="$(classification_discovered_set "$dir")"
if [ -z "$members" ]; then
    err "infra-classification gate: $label has no test_*.sh members; refusing a vacuous pass"
    exit 1
fi

unclassified="$(classification_unclassified "$dir")"
if [ -n "$unclassified" ]; then
    while IFS=$'\t' read -r name reason; do
        err "$label/$name: $reason"
    done <<< "$unclassified"
    err "  -> $(classification_pragma_remedy)"
    exit 1
fi

# Every spawn-weights row names a pool member (see the header). Captured, not
# read through a pipe, so a failing accessor stops the gate under set -e.
pool="$(classification_bucket pool "$dir")"
weights="$(spawn_weights "$dir")"
weights_file="$label/$(basename -- "$(_spawn_weights_file "$dir")")"
not_pool=0
while read -r name _; do
    [ -n "$name" ] || continue
    if ! grep -qxF -- "$name" <<< "$pool"; then
        err "$weights_file: row '$name' names no pool member"
        not_pool=$((not_pool + 1))
    fi
done <<< "$weights"
if [ "$not_pool" -gt 0 ]; then
    err "  -> a weights row only orders the pool's starts: drop the row, or give the member a pool pragma"
    exit 1
fi

counts=""
while IFS= read -r bucket; do
    n="$(classification_bucket "$bucket" "$dir" | grep -c . || true)"
    counts+="$bucket=$n "
done < <(classification_all_buckets)
echo "infra-classification gate: $label clean: ${counts% }"
