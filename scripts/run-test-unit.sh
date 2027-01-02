#!/bin/bash
# run-test-unit.sh — starts one test unit's command: through dark-factory's test-unit cache client when verify
# handed over a session, and by itself otherwise.
#
# Usage: run-test-unit.sh --class <class> --unit <id> --attempt <n> --limit <secs> -- <command> [<arg>...]
#
# verify's plan starts its selected infra leaves and static checks with it (scripts/reify_verify/render.py), and
# tests/infra/run_all.sh its members while a session is open. The options are the client's own `run` options, and
# its policy is added here. Why, and what the client does: docs/prds/v0_6/skip-unchanged-tests.md, "One prefix".
# A cargo test's prefix is .cargo/run-with-occt.sh's.
#
# Every name below starts with _units_, so none changes a variable the command inherits.
_units_words=() _units_class="" _units_id="" _units_last=""
while [ "$#" -gt 0 ] && [ "$1" != -- ]; do
    case "$_units_last" in
        --class) _units_class="$1" ;;
        --unit) _units_id="$1" ;;
    esac
    _units_last="$1"
    _units_words+=("$1")
    shift
done
if [ "$#" -lt 2 ]; then
    echo "run-test-unit.sh: usage: [<option> <value>]... -- <command> [<arg>...]" >&2
    exit 64
fi
shift

# _units_is_infra_for_the_client <id> — whether the client may start infra script <id>. A host-exclusive script
# never goes through it (the PRD's decision 5), and neither does one whose bucket cannot be read: no file, or a
# pragma that is unknown or repeated. One without a pragma does, because a static check declares no bucket.
_units_is_infra_for_the_client() {
    local root file bucket
    root="$(dirname "${BASH_SOURCE[0]}")/.."
    case "$1" in
        /*) file="$1" ;;
        *) file="$root/$1" ;;
    esac
    bucket="$(
        # shellcheck source=tests/infra/run-all-classification-lib.sh
        source "$root/tests/infra/run-all-classification-lib.sh" && classification_member_bucket "$file"
    )" || return 1
    [ "$bucket" != host-exclusive ]
}

_units_policy="${REIFY_TEST_UNITS_POLICY:-}"
unset REIFY_TEST_UNITS_POLICY
if [ -n "${DF_VERIFY_UNITS:-}" ] && [ -n "$_units_policy" ] &&
    { [ "$_units_class" != infra ] || _units_is_infra_for_the_client "$_units_id"; }; then
    # A client that starts replaces this shell, so its status is never a reason to start the command again; with
    # execfail, one that cannot start returns here and the command runs without it.
    shopt -s execfail
    exec "$DF_VERIFY_UNITS" run "${_units_words[@]}" --policy "$_units_policy" -- "$@"
    shopt -u execfail
fi
unset DF_VERIFY_UNITS DF_VERIFY_UNITS_SESSION DF_VERIFY_UNITS_ON
exec "$@"
