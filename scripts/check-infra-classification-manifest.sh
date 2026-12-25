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
# [infra-dir] defaults to tests/infra. A missing directory, or one with no
# members, is refused rather than passed vacuously. On success the per-bucket
# counts, derived from the pragmas, go to stdout; nothing stores them.
#
# Exit 0 clean; 1 on any unclassified member or a vacuous dir; 64 on usage.
set -euo pipefail

err() { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; }

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LIB="$REPO_ROOT/tests/infra/run-all-classification-lib.sh"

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
    err "  -> give each one exactly one '# run-all-bucket: <bucket>' line on line 2, after the shebang (bucket: $(classification_all_buckets | tr '\n' ' ' | sed 's/ $//' | sed 's/ / | /g'))"
    exit 1
fi

counts=""
while IFS= read -r bucket; do
    n="$(classification_bucket "$bucket" "$dir" | grep -c . || true)"
    counts+="$bucket=$n "
done < <(classification_all_buckets)
echo "infra-classification gate: $label clean: ${counts% }"
