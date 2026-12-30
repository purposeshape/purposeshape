#!/bin/bash
# The cargo target runner (.cargo/config.toml), also honoured by nextest for
# every test process: prepends the cargo-target loader dirs, then execs. Why the
# deps dir is still load-bearing although RUNPATH is baked into most binaries:
# docs/notes/native-dep-loader-path.md
# Under dark-factory's test-unit cache it execs a verify's test through that cache's client instead:
# docs/prds/v0_6/skip-unchanged-tests.md, "One prefix".
case "${BASH_SOURCE[0]}" in
    */*) _occt_runner_dir="${BASH_SOURCE[0]%/*}" ;;
    *) _occt_runner_dir=. ;;
esac
# shellcheck source=scripts/lib_native_ld_path.sh
source "$_occt_runner_dir/../scripts/lib_native_ld_path.sh" || {
    echo "run-with-occt.sh: cannot source $_occt_runner_dir/../scripts/lib_native_ld_path.sh" >&2
    exit 1
}
native_ld_path_prepend cargo-target || exit 1
# nextest sets NEXTEST_ATTEMPT_ID only while it runs a test, and verify sets REIFY_TEST_UNITS_* only on its
# own run steps (scripts/reify_verify/testunits.py), so a listing or a nested nextest makes no call.
if [ -n "${NEXTEST_ATTEMPT_ID:-}" ] && [ -n "${DF_VERIFY_UNITS:-}" ] && [ -n "${REIFY_TEST_UNITS_PASS:-}" ]; then
    _units_run=("$DF_VERIFY_UNITS" run --class rust
        --unit "$NEXTEST_BINARY_ID@$REIFY_TEST_UNITS_PASS\$$NEXTEST_TEST_NAME"
        --attempt "$NEXTEST_ATTEMPT" --policy "$REIFY_TEST_UNITS_POLICY")
    if [ -n "${REIFY_TEST_UNITS_LIMIT_SECS:-}" ]; then
        _units_run+=(--limit "$REIFY_TEST_UNITS_LIMIT_SECS")
    fi
    unset REIFY_TEST_UNITS_PASS REIFY_TEST_UNITS_LIMIT_SECS REIFY_TEST_UNITS_POLICY
    # A client that starts replaces this shell, so its status is never a reason to start the test again;
    # with execfail, one that cannot start returns here and the test runs without it.
    shopt -s execfail
    exec "${_units_run[@]}" -- "$@"
    shopt -u execfail
    unset DF_VERIFY_UNITS DF_VERIFY_UNITS_SESSION DF_VERIFY_UNITS_ON
fi
exec "$@"
