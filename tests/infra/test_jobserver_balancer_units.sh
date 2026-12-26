#!/usr/bin/env bash
# run-all-bucket: pool
# In-process unit oracle for scripts/jobserver-balancer.py.
# This wrapper is the member run_all.sh discovers (classification_discovered_set
# globs test_*.sh only); the assertions live in the sibling .py.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== test_jobserver_balancer_units ==="

assert "python3 is available" command -v python3

assert "tests/infra/test_jobserver_balancer_units.py exits 0" \
    python3 "$SCRIPT_DIR/test_jobserver_balancer_units.py"

test_summary
