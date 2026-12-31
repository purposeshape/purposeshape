#!/usr/bin/env bash
# tests/infra/verify_semaphore_e2e_lib.sh — hermetic verify harness of the
# semaphore e2e members (task 9114, S18 ο)
#
# Drives the REAL scripts/verify.sh in execute mode with only the heavy external
# tools stubbed (make_stub_bin + apply_hermetic_env), holds the test-run slot
# from outside with flock holders, checks read-only that the lane's preflight
# outputs are ready (require_lane_preflight_outputs) and carries the helpers more
# than one member needs. Sourced by test_verify_semaphore_e2e.sh,
# test_verify_semaphore_e2e_slot.sh and test_tree_sitter_freshness.sh's
# apply_hermetic_env probe; not a run_all member itself.
#
# Source contract: sourcing sources test_helpers.sh and load_tolerance_lib.sh
# from this lib's own directory, derives its own repo root (no helper reads a
# caller's SCRIPT_DIR or REPO_ROOT), defines every helper and initialises
# _TMPDIRS. It installs no trap, makes no temp dir, opens no fd and changes no
# shell option, so a member runs `set -euo pipefail` before sourcing, then
# `trap cleanup EXIT` and open_keepalive_fd itself. Pinned by
# tests/infra/test_verify_semaphore_e2e_lib.py.
#
# Public helpers (output globals in brackets):
#   open_keepalive_fd                      fd 3 + REIFY_KEEPALIVE_FD=3
#   cleanup                                removes every _TMPDIRS entry
#   make_stub_bin <dir>                    stub cargo / npm / tree-sitter
#   apply_hermetic_env <stubdir> <lock_base> [wait_secs]
#   drive_two_concurrent_task_runs         [RC1 RC2 MS A_EVENTLOG A_ERR1 A_ERR2]
#   run_merge_while_task_slot_held <hold_s> <merge_wait>
#                                          [MERGE_RC MERGE_S MERGE_ERR B_RUN_ROOT]
#   run_task_with_slot_held                [C_RC C_S C_ERR]
#   require_lane_preflight_outputs <root>  [_LANE_READY]
#   _assert_serialized_events <acq> <rel> <max_acq> <min_rel>
#   _wait_for_holder_ready <marker> <deadline_s>
#   _wait_for_marker <file> <pattern> <deadline_s>
#   _load_scaled_deadline <base> [max]
#   _dump_captured_stderr <label> <errfile>
#   _run_capturing <outfile> <cmd...>
#   assert_marker <label> <file> <token>
# A caller may initialise an output global before the call; only the helper that
# lists it sets its result. The run results are read right after the call;
# _LANE_READY is read for the rest of the member's run.
#
# Usage:
#   [ -f "$SCRIPT_DIR/verify_semaphore_e2e_lib.sh" ] || { echo "ERROR: verify_semaphore_e2e_lib.sh not found"; exit 1; }
#   source "$SCRIPT_DIR/verify_semaphore_e2e_lib.sh"

# Source guard — prevent double-sourcing.
if [ "${_REIFY_VERIFY_SEMAPHORE_E2E_LIB_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_VERIFY_SEMAPHORE_E2E_LIB_SH_SOURCED=1

# The lib's own location, so no helper reads a caller's SCRIPT_DIR or REPO_ROOT.
_VSE_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_VSE_REPO_ROOT="$(cd "$_VSE_LIB_DIR/../.." && pwd)"

[ -f "$_VSE_LIB_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $_VSE_LIB_DIR/test_helpers.sh" >&2; return 1; }
source "$_VSE_LIB_DIR/test_helpers.sh"

[ -f "$_VSE_LIB_DIR/load_tolerance_lib.sh" ] || { echo "ERROR: load_tolerance_lib.sh not found at $_VSE_LIB_DIR/load_tolerance_lib.sh" >&2; return 1; }
source "$_VSE_LIB_DIR/load_tolerance_lib.sh"

_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }

# open_keepalive_fd
# Preserve a keepalive fd (task 4931 / esc-3002-145 FIX #2): _wait_for_marker's
# up-to-600s poll (Section F) and _wait_for_holder_ready's poll both run with
# zero interim output, which could otherwise trip dark-factory's clock-stop
# heartbeat-idle backstop (180s) into a false 'wedged' kill of a genuinely-alive
# poll. fd 3 is duplicated from the ORIGINAL stderr here; each member calls this
# once, after sourcing and before any assertion runs, so a keepalive emitted
# from inside either poll loop reaches the real stream even if some future
# caller wraps them in output suppression. Kept distinct from
# $F_ERR/$C_ERR/$MERGE_ERR (the files the members grep for child-verify markers,
# esc-4789-63) so the keepalive can never pollute those marker assertions.
open_keepalive_fd() {
    exec 3>&2
    export REIFY_KEEPALIVE_FD=3
}

# _load_scaled_deadline BASE [MAX]
# Echo a load-scaled deadline: BASE × load_tolerance_factor (from load_tolerance_lib.sh),
# clamped to MAX (if provided) so anti-hang guards never balloon to mask a genuine hang.
# On idle hosts (factor=1) the result equals BASE byte-for-byte (no regression).
# The MAX cap is the genuinely-testable behavior that anchors the Part B unit tests:
#   BASE=30  factor=4 → 120 (no cap)
#   BASE=180 factor=8 → 1440, cap 600 → 600
#   BASE=60  factor=1 → 60  (floor = BASE)
_load_scaled_deadline() {
    local _base="$1"
    local _max="${2:-}"
    local _scaled
    _scaled="$(load_tolerant_attempts "$_base")"
    if [ -n "$_max" ] && [ "$_scaled" -gt "$_max" ] 2>/dev/null; then
        _scaled="$_max"
    fi
    echo "$_scaled"
}

# ===========================================================================
# Hermetic harness fixtures
# ===========================================================================

# make_stub_bin <dir>
# Write three executable stubs into <dir>:
#   cargo       — sleeps $REIFY_E2E_CARGO_SLEEP seconds (default 0), exits 0.
#                 The stub HOLDS the outer semaphore slot while it sleeps:
#                 verify.sh acquires the slot (@@SEMAPHORE_ACQUIRE@@), runs
#                 `timeout … cargo nextest run … 9<&-` (= stub cargo), then
#                 releases (@@SEMAPHORE_RELEASE@@) — so the slot is held for
#                 the stub sleep duration.  This is the serialization signal.
#                 `cargo metadata` and `cargo nextest list` instead answer at
#                 once through cargo-answer.py (below): each test pass's REAL
#                 naming, build and check-dep-info steps (task 12926) read
#                 them, and only the run sleeps inside the slot.
#   npm        — instant exit 0: neutralizes the GUI node lane
#                 (`npm ci && npm run typecheck && ../scripts/gui-vitest-run.sh`) without any
#                 network/install/build activity.
#   tree-sitter — satisfies tree-sitter-generate.sh's `command -v` guard.
#                 The require_lane_preflight_outputs gate a member calls
#                 once, at suite start, only READS the lane's
#                 tree-sitter-reify/src/; execute-mode sections run only when
#                 it is current, so the staleness fast-path exits 0 before
#                 calling tree-sitter in every hermetic subshell. The
#                 'generate' branch here redirects output to a hermetic tmpdir
#                 (not tree-sitter-reify/src/) as a fail-fast fallback.
# This neutralizes ONLY the heavy external build tools; the REAL semaphore
# acquire/hold/release wiring in lib_test_semaphore.sh / verify.sh is left
# completely intact.
make_stub_bin() {
    local dir="$1"
    # stub cargo: sleeps $REIFY_E2E_CARGO_SLEEP seconds, exits 0.
    # Task 4862 revert: build+test are one unbroken slot-held block; there is no
    # --no-run compile pass outside the slot. The stub holds the slot for the full
    # sleep duration, modeling the unified build+exec pass.
    # Keeps Section A's >=3000ms hold-serialization discriminator valid:
    #   serialized  ≈ preamble + 2×2s (second run waits behind first's slot-hold)
    #   non-held    ≈ preamble + 2s   (both overlapping)
    # Since task 12926 every test pass runs the REAL naming
    # (scripts/name-test-programs.py: `cargo metadata`) and build
    # (scripts/build-test-programs.py: `cargo nextest list --list-type
    # binaries-only`, then `cargo metadata` through canon_run.py exec) steps
    # inside the slot, then a listing (`cargo nextest list`) and the run. So
    # `cargo metadata` and every `cargo nextest list` answer at once through
    # cargo-answer.py, and only the other calls sleep: the slot is held for
    # one sleep per pass's run, as before the split.
    # cargo-answer.py's metadata is the workspace's members, read from the
    # Cargo.toml files, each with one tested lib target and its [features]
    # table, rooted at a target dir under the stub dir. Naming then names one
    # lib program per selected package, the build's binaries metadata names
    # every member's lib with the same package ids (the build's consistency
    # check passes) and one target platform (the triple the build filters its
    # `cargo metadata` to), and `harness_layout.py check-dep-info` finds no
    # integration-test target, so it checks zero units, never reading the
    # lane's real target/.
    cat > "$dir/cargo" <<'STUB_CARGO'
#!/usr/bin/env bash
case "${1-} ${2-}" in
    "metadata "* | "nextest list") exec /usr/bin/python3 -I "${0%/*}/cargo-answer.py" "$@" ;;
esac
sleep "${REIFY_E2E_CARGO_SLEEP:-0}"
exit 0
STUB_CARGO
    chmod +x "$dir/cargo"
    cat > "$dir/cargo-answer.py" <<'STUB_CARGO_ANSWER'
import glob
import json
import os
import sys
import tomllib

root = os.getcwd()
target_directory = os.path.join(os.path.dirname(os.path.abspath(__file__)), "cargo-target")


def member_packages():
    with open(os.path.join(root, "Cargo.toml"), "rb") as handle:
        workspace = tomllib.load(handle)["workspace"]
    excluded = {os.path.normpath(os.path.join(root, path)) for path in workspace.get("exclude", ())}
    found = {
        os.path.normpath(path)
        for pattern in workspace["members"]
        for path in glob.glob(os.path.join(root, pattern))
        if os.path.isfile(os.path.join(path, "Cargo.toml"))
    }
    for path in sorted(found - excluded):
        with open(os.path.join(path, "Cargo.toml"), "rb") as handle:
            manifest = tomllib.load(handle)
        name = manifest["package"]["name"]
        yield {
            "name": name,
            "version": "0.0.0",
            "id": f"path+file://{path}#{name}@0.0.0",
            "manifest_path": os.path.join(path, "Cargo.toml"),
            "dependencies": [],
            "features": manifest.get("features", {}),
            "targets": [
                {
                    "name": name.replace("-", "_"),
                    "kind": ["lib"],
                    "crate_types": ["lib"],
                    "required-features": [],
                    "src_path": os.path.join(path, "src", "lib.rs"),
                    "test": True,
                    "doctest": False,
                }
            ],
        }


packages = list(member_packages())
args = sys.argv[1:]
if args[:1] == ["metadata"]:
    answer = {
        "packages": packages,
        "workspace_members": [package["id"] for package in packages],
        "resolve": None,
        "target_directory": target_directory,
        "workspace_root": root,
        "version": 1,
    }
elif "binaries-only" in args:
    answer = {
        "rust-build-meta": {
            "target-platforms": [{"triple": "x86_64-unknown-linux-gnu", "target-features": "unknown"}]
        },
        "rust-binaries": {
            package["name"]: {"binary-id": package["name"], "package-id": package["id"], "kind": "lib"}
            for package in packages
        },
    }
else:
    answer = {"rust-suites": {}}
json.dump(answer, sys.stdout)
sys.stdout.write("\n")
STUB_CARGO_ANSWER

    # stub npm: instant exit 0 — neutralizes gui node lane.
    cat > "$dir/npm" <<'STUB_NPM'
#!/usr/bin/env bash
exit 0
STUB_NPM
    chmod +x "$dir/npm"

    # stub tree-sitter: satisfies `command -v` guard.
    # Execute-mode sections run only when the suite-start
    # require_lane_preflight_outputs gate read the lane's tree-sitter-reify/src/
    # as current, so each nested run takes the generator's up-to-date fast path
    # and never reaches this stub's 'generate' branch: that suite-start gate is
    # what keeps the slow path unreachable. If it IS somehow reached, the stub
    # writes to a hermetic tmpdir, never $PWD/src/ (= tree-sitter-reify/src/).
    # That fallback is safe only when an output is MISSING:
    # tree-sitter-generate.sh's post-check then fails, propagating as verify.sh
    # non-zero → caught by the relevant section's exit-code assertion
    # (fail-fast). When every output exists but reads stale (say grammar.js
    # changed mid-suite), the post-check passes and the script's _write_stamps
    # attests the lane's untouched, stale outputs as current: a lane write that
    # falsifies `--check` for every other run_all member.
    local _ts_hermetic_out="$dir/ts-output"
    cat > "$dir/tree-sitter" <<STUB_TREESITTER
#!/usr/bin/env bash
if [ "\${1:-}" = "generate" ]; then
    mkdir -p "${_ts_hermetic_out}"
    touch "${_ts_hermetic_out}/parser.c" "${_ts_hermetic_out}/grammar.json" "${_ts_hermetic_out}/node-types.json"
fi
exit 0
STUB_TREESITTER
    chmod +x "$dir/tree-sitter"
}

# _path_without_canon_trampolines: $PATH less every directory whose `cargo`
# carries canon_run.py's TRAMPOLINE_MARKER in its first bytes.
_path_without_canon_trampolines() {
    local _kept="" _dir
    local IFS=:
    for _dir in $PATH; do
        # grep -c reads all of head's output, so no SIGPIPE reaches head under pipefail.
        if [ -f "$_dir/cargo" ] \
            && head -c 4096 "$_dir/cargo" 2>/dev/null | grep -c -a -F reify-canon-trampoline >/dev/null; then
            continue
        fi
        _kept="${_kept:+$_kept:}$_dir"
    done
    printf '%s' "$_kept"
}

# apply_hermetic_env <stubdir> <lock_base> [wait_secs]
# Export the hermetic verify.sh env into the calling (sub)shell.
# MUST be called inside a subshell ( ... ) so exports do not leak to the outer
# shell and affect subsequent test sections.
#
# PATH ordering: stub dir FIRST, then ~/.cargo/bin.  verify.sh apply_env
# sources ~/.cargo/env, whose guard prepends ~/.cargo/bin ONLY when not already
# present.  By placing ~/.cargo/bin in PATH here, the guard is a no-op and
# the stub cargo (in $stubdir) stays first on PATH.  (PATH ORDERING GOTCHA
# documented in task 4505 analysis.)
#
# REIFY_PSI_GATE_DISABLE=1: skip the ./scripts/verify.sh psi-gate subprocess
# (CPU-pressure wait) — safe and correct in a hermetic test harness with no
# real compute load.
#
# REIFY_TS_FRESHNESS_TARGET_DIR: a per-run throwaway target tree, so the
# tree-sitter freshness guard's ensure/check leaves are clean no-ops under a
# stubbed cargo and never read or mutate the lane's real ./target (see the
# rationale at the export below).
#
# REIFY_VERIFY_ATTEMPT_SIDECAR and PYTHONDONTWRITEBYTECODE=1 keep the nested
# runs' attempt stamp and bytecode out of the lane.
apply_hermetic_env() {
    local stubdir="$1"
    local lock_base="$2"
    local wait="${3:-1800}"
    export PATH="$stubdir:$HOME/.cargo/bin:$PATH"
    # Skip the PSI gate subprocess (CPU-pressure wait) — safe and correct in a
    # hermetic test harness with no real compute load.
    export REIFY_PSI_GATE_DISABLE=1
    # Skip the compile-gate subprocess (CPU-pressure admission, task 4853).
    # Rationale: the compile-gate runs on the test path (verify.sh add_test_passes)
    # as role=task under run_all.sh, and under load (avg10>=85) waits up to 300s
    # (admit-on-timeout) in the execute-mode preamble.  That wait races the
    # fixed-duration slot holders — flipping Section C exit-75→0, dropping
    # Section F1 clock markers, and ballooning Section A toward the suite timeout
    # (esc-4288-206 recurrence class).  Like the PSI gate, the compile-gate is
    # CPU-pressure admission noise with no real compute load in a stubbed hermetic
    # harness; disabling it is safe and correct here.
    export REIFY_COMPILE_GATE_DISABLE=1
    # Redirect the tree-sitter freshness guard (task 5629) at a throwaway,
    # per-run target tree instead of this lane's real ./target.
    #
    # WHY: verify.sh runs ./scripts/tree-sitter-freshness.sh `ensure` before the
    # cargo wave and `check` after it, and `check`'s post-condition is "every
    # archive rebuilt inside this run's window matches the sources on disk".
    # Here cargo is STUBBED, so nothing is ever compiled and the real target/'s
    # archives keep whatever provenance the last genuine build left behind — a
    # post-condition asserted against archives this run never touched.  In a lane
    # whose archive is legitimately stale (or merely unattested) that is an
    # unconditional RED with no relation to the semaphore behaviour under test.
    #
    # Pointing the knob at an empty per-run dir makes BOTH leaves clean no-ops
    # ("no built archive under <dir>; nothing to force/check", exit 0).  It also
    # keeps `ensure`'s repair path from bumping mtimes on the worktree's tracked
    # tree-sitter sources — in a CoW-seeded warm lane those mtimes are exactly
    # the signal that mechanism reads.  Both halves are pinned by
    # test_freshness_target_dir_override_is_a_clean_noop and
    # test_semaphore_e2e_harness_isolates_the_freshness_guard in
    # tests/infra/test_tree_sitter_freshness.sh.
    #
    # Harness-side, not gate-side: verify.sh cannot distinguish a stubbed cargo
    # from a real one, so any relaxation inside the guard would weaken the real
    # merge gate — precisely the post-condition that closes this defect class.
    # Mirrors how this helper already neutralizes the PSI and compile gates.
    #
    # Derived from $stubdir (which every call site places inside its own
    # `mktemp -d`), so the path is per-run and is reclaimed by _TMPDIRS cleanup.
    # The guard mkdir -p's it on demand; this helper stays exports-only.
    export REIFY_TS_FRESHNESS_TARGET_DIR="$stubdir.ts-freshness-target"
    # Keep the build step's `canon_run.py exec -- cargo metadata` on the stub
    # cargo (task 12926). canon_run.py routes a stamped build directory to
    # CANON and a fresh one on an enabled host there too, and resolves cargo
    # by its caller-order rule (the first cargo after the first reify-canon
    # trampoline on PATH), which on a host with the trampoline installed is
    # the real cargo. So: a fresh per-run build directory, a host config that
    # does not exist (canonical builds disabled), and a PATH without
    # trampoline dirs. Measured 2026-12-26 on a stamped lane with the
    # trampoline on PATH: without these the stub was bypassed and real
    # `cargo metadata` answered, whose package ids the stub's binaries
    # metadata cannot match.
    export CARGO_TARGET_DIR="$stubdir/cargo-target"
    export REIFY_CANON_HOST_CONFIG="$stubdir.no-canon-host.toml"
    PATH="$(_path_without_canon_trampolines)"
    export PATH
    # A merge-role run (Section B) writes its attempt stamp to verify's own
    # knob (scripts/reify_verify/knobs.py ATTEMPT_SIDECAR); its default, the
    # lane's target/reify-verify-attempt.json, is read by dark-factory's retry
    # verify and by scripts/refresh-warm-base.sh, so a stubbed run must not
    # write it. Per-run, like the freshness dir above.
    export REIFY_VERIFY_ATTEMPT_SIDECAR="$stubdir.verify-attempt.json"
    # A top-level run's ledger tool (journal.py's LedgerTool) is plain python3
    # scripts/verify-ledger.py, which would write scripts/**/__pycache__ in the lane.
    export PYTHONDONTWRITEBYTECODE=1
    export REIFY_TEST_SEMAPHORE_CONCURRENCY=1
    export REIFY_TEST_SEMAPHORE_LOCK="$lock_base"
    export REIFY_TEST_SEMAPHORE_WAIT="$wait"
}

# drive_two_concurrent_task_runs
# Spawn two concurrent DF_VERIFY_ROLE=task verify.sh runs with REIFY_E2E_CARGO_SLEEP=2
# and N=1 (shared slot), wait for both, and set MS to the total elapsed milliseconds.
# The slot is held for the full stub-cargo sleep duration on each run, so the second
# run's slot-acquire blocks until the first releases — i.e. true HOLD-serialization.
drive_two_concurrent_task_runs() {
    local _tmpdir _stubdir _lock
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")
    _stubdir="$_tmpdir/stubs"
    _lock="$_tmpdir/sem.lock"
    mkdir -p "$_stubdir"
    make_stub_bin "$_stubdir"

    # Create shared event log for R-technique causal proof (Section A).
    # Both concurrent subshells append ACQUIRE/RELEASE lines to the same file.
    # REIFY_SLOT_EVENT_LOG is exported so it is inherited by the subshells;
    # unset after wait so it does not leak into Section B/C.
    local _eventlog
    _eventlog="$_tmpdir/events.log"
    : > "$_eventlog"
    A_EVENTLOG="$_eventlog"  # global: Section A assertions parse this after function returns
    export REIFY_SLOT_EVENT_LOG="$_eventlog"

    local _start_ns _end_ns
    _start_ns="$(date +%s%N)"

    # Capture each concurrent run's stderr to a file (NOT the test's stderr).
    # These task-role runs HOLD-serialize on the slot and therefore emit
    # @@REIFY_CLOCK_{STOP,HEARTBEAT,START}@@ markers. If those leaked to the
    # outer verify's stderr, the orchestrator's clock-stop heartbeat-idle
    # backstop (dark_factory:1916) would mistake a TEST subprocess's wait for
    # the real verify's wait and kill the run mid-nextest (esc-4802-228).
    # Section A asserts only on the event log + timing, never on stderr, so
    # capturing here is loss-free (matches Sections B/C/E/F's 2>"$*_ERR").
    # A_ERR1/A_ERR2 (task 5144 F2 mode-4): globals exposing each run's errfile
    # so a failing exit-code assertion can dump the reason via
    # _dump_captured_stderr, mirroring $MERGE_ERR/$C_ERR/$F_ERR.
    A_ERR1="$_tmpdir/runA1.err"
    A_ERR2="$_tmpdir/runA2.err"
    local _pid1 _pid2
    # First concurrent task run.
    (
        apply_hermetic_env "$_stubdir" "$_lock"
        export REIFY_E2E_CARGO_SLEEP=2
        DF_VERIFY_ROLE=task bash "$_VSE_REPO_ROOT/scripts/verify.sh" test --scope all
    ) 2>"$A_ERR1" &
    _pid1=$!

    # Second concurrent task run — same lock base so both compete for the single slot.
    (
        apply_hermetic_env "$_stubdir" "$_lock"
        export REIFY_E2E_CARGO_SLEEP=2
        DF_VERIFY_ROLE=task bash "$_VSE_REPO_ROOT/scripts/verify.sh" test --scope all
    ) 2>"$A_ERR2" &
    _pid2=$!

    # Capture exit codes without letting set -e abort on non-zero child.
    local _rc1=0 _rc2=0
    wait "$_pid1" || _rc1=$?
    wait "$_pid2" || _rc2=$?
    unset REIFY_SLOT_EVENT_LOG  # don't leak event log path into Section B/C
    # Export globals so Section A can assert both runs completed successfully.
    # A failed run could still consume ~2s (if it errors mid-slot-hold) and
    # satisfy the timing lower bound, giving a false green for serialization.
    RC1=$_rc1
    RC2=$_rc2

    _end_ns="$(date +%s%N)"
    MS=$(( (_end_ns - _start_ns) / 1000000 ))
    echo "  [A] two concurrent task runs elapsed: ${MS}ms (rc1=$_rc1 rc2=$_rc2)" >&2

    # Clean up slot file left by the semaphore.
    rm -f "${_lock}.slot-1"
}

# run_merge_while_task_slot_held <hold_s> <merge_wait>
# Pins the single slot via an external flock holder for <hold_s> seconds, then runs a
# DF_VERIFY_ROLE=merge verify.sh run with REIFY_TEST_SEMAPHORE_WAIT=<merge_wait> (so a
# non-exempt run would block, not exit-75 quickly).  Sets MERGE_RC, MERGE_S, MERGE_ERR.
# Mirrors test_occt_flock_gate.sh Test 14: `( flock -x 9; sleep N ) 9>>"${LOCK}.slot-1" &`.
# Also sets B_RUN_ROOT, the run's own mktemp root.
run_merge_while_task_slot_held() {
    local _hold_s="$1" _merge_wait="$2"
    local _tmpdir _stubdir _lock
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")
    B_RUN_ROOT="$_tmpdir"  # global: Section B's lane-isolation assert searches it
    _stubdir="$_tmpdir/stubs"
    _lock="$_tmpdir/sem.lock"
    mkdir -p "$_stubdir"
    # Stub cargo with SLEEP=0: merge run should be fast (instant nextest pass).
    REIFY_E2E_CARGO_SLEEP=0 make_stub_bin "$_stubdir"

    # Spawn background external holder that pins slot-1 for <hold_s> seconds.
    # A non-exempt task run would block here for up to REIFY_TEST_SEMAPHORE_WAIT=<merge_wait>s.
    local _holder_pid _ready
    _ready="$_tmpdir/holder-ready"
    ( flock -x 9; touch "$_ready"; sleep "$_hold_s" ) 9>>"${_lock}.slot-1" &
    _holder_pid=$!
    _wait_for_holder_ready "$_ready" "$(_load_scaled_deadline 30 180)"  # R-technique: causally guarantees holder holds flock -x

    local _start_s _end_s
    _start_s="$(date +%s)"

    # Capture stderr for the bypass-marker assertion (Section B S-technique).
    MERGE_ERR="$_tmpdir/merge_err.txt"
    touch "$MERGE_ERR"

    # REIFY_TEST_SEMAPHORE_WAIT=<merge_wait> (> <hold_s>): a non-exempt run would block
    # rather than exit-75, contrasting the merge bypass with the task-blocked path.
    MERGE_RC=0
    (
        apply_hermetic_env "$_stubdir" "$_lock" "$_merge_wait"
        # REIFY_INFRA_SUITE_ACTIVE=1 (task 5125 re-entrancy guard): this Section-B
        # merge-role verify runs INSIDE the run_all.sh infra pool (run_all
        # executes this very test). A merge-role verify re-emits the wholesale
        # run_all.sh plan line, so without this sentinel it recurses:
        # run_all -> this test -> merge verify -> run_all -> ... (unbounded
        # fork-bomb, SIGKILLed at the 30m wall). The sentinel trips verify.sh's
        # re-entrancy guard so the nested verify emits no infra suite. Scoped to
        # THIS spawn (not broadcast on run_all's plan line) so it never leaks as
        # an ambient export into the other ~102 pool tests (cf.
        # test_run_all_ambient_isolation.sh). The bypass assertions below are
        # unaffected — the merge verify still bypasses the held slot and exits 0.
        REIFY_INFRA_SUITE_ACTIVE=1 DF_VERIFY_ROLE=merge bash "$_VSE_REPO_ROOT/scripts/verify.sh" test --scope all
    ) 2>"$MERGE_ERR" || MERGE_RC=$?

    _end_s="$(date +%s)"
    MERGE_S=$(( _end_s - _start_s ))
    echo "  [B] merge-role run: rc=$MERGE_RC elapsed=${MERGE_S}s (holder holds ${_hold_s}s)" >&2

    kill "$_holder_pid" 2>/dev/null || true
    wait "$_holder_pid" 2>/dev/null || true
    rm -f "${_lock}.slot-1"
}

# run_task_with_slot_held
# Pins the single slot via an external flock holder for C_HOLD_S seconds (fixed,
# > REIFY_TEST_SEMAPHORE_WAIT=1 so the deadline fires while the slot is held), then
# runs a DF_VERIFY_ROLE=task verify.sh with `timeout C_TIMEOUT` as a generous
# anti-hang guard (never the discriminator — exit 75 fires ~1s after WAIT=1).
# Sets C_RC, C_S, C_ERR.
# Task 4862 revert: build+exec are one slot-held block. The stub cargo is never
# reached because the semaphore acquire fails first — confirming C_RC=75 came from
# the acquire path, not a stubbed cargo step.
run_task_with_slot_held() {
    # C_HOLD_S: hold-until-killed: holder never self-releases before verify.sh returns
    # (> max scaled C_TIMEOUT of 200).  Explicitly killed after the verify.sh `wait`, so
    # the WAIT=1 acquire ALWAYS times out → exit 75, independent of preamble duration
    # (Fix 2, task 4864).
    # C_TIMEOUT: generous anti-hang guard; exit 75 fires ~1s after WAIT=1, never the
    # discriminator.
    local C_HOLD_S=300 C_TIMEOUT
    C_TIMEOUT="$(_load_scaled_deadline 120 200)"
    local _tmpdir _stubdir _lock
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")
    _stubdir="$_tmpdir/stubs"
    _lock="$_tmpdir/sem.lock"
    mkdir -p "$_stubdir"
    make_stub_bin "$_stubdir"

    C_ERR="$_tmpdir/c_err.txt"
    touch "$C_ERR"

    # External holder pins slot-1 for C_HOLD_S seconds (hold-until-killed: > load-scaled C_TIMEOUT)
    # so the acquire deadline ALWAYS fires before the holder self-releases.
    local _holder_pid _ready
    _ready="$_tmpdir/holder-ready"
    ( flock -x 9; touch "$_ready"; sleep "$C_HOLD_S" ) 9>>"${_lock}.slot-1" &
    _holder_pid=$!
    _wait_for_holder_ready "$_ready" "$(_load_scaled_deadline 30 180)"  # R-technique: causally guarantees holder holds flock -x

    local _start_s _end_s
    _start_s="$(date +%s)"

    # REIFY_TEST_SEMAPHORE_WAIT=1: acquire deadline fires after 1s → returns 75.
    # verify.sh executor: `exit $_rc` propagates 75 out of the verify.sh process.
    # `timeout $C_TIMEOUT` outer guard (generous anti-hang; never the discriminator).
    C_RC=0
    (
        apply_hermetic_env "$_stubdir" "$_lock" 1
        DF_VERIFY_ROLE=task timeout "$C_TIMEOUT" bash "$_VSE_REPO_ROOT/scripts/verify.sh" test --scope all
    ) 2>"$C_ERR" || C_RC=$?

    _end_s="$(date +%s)"
    C_S=$(( _end_s - _start_s ))
    echo "  [C] task run with held slot: rc=$C_RC elapsed=${C_S}s (WAIT=1s)" >&2

    kill "$_holder_pid" 2>/dev/null || true
    wait "$_holder_pid" 2>/dev/null || true
    rm -f "${_lock}.slot-1"
}

# _wait_for_holder_ready <marker> <deadline-seconds>
# Causal ordering (R-technique) for flock-holder readiness: polls for the READY
# marker file in 0.05s ticks, returning 0 as soon as it appears, or non-zero
# once the generous deadline elapses (T-technique anti-hang guard).
# The READY marker is touched by the holder subshell AFTER acquiring flock -x,
# so returning 0 causally guarantees the holder holds flock -x at the caller's
# next statement.  Replaces the load-fragile `sleep 0.2` assumption at all three
# holder sites (B, C, F1).  Mirrors _wait_for_reader_lock from task #4847.
_wait_for_holder_ready() {
    local marker="$1"
    local deadline_s="$2"
    local max_ticks=$(( deadline_s * 20 ))
    local tick=0
    while [ "$tick" -lt "$max_ticks" ]; do
        [ -f "$marker" ] && return 0
        sleep 0.05
        # Keepalive tick (task 4931 / esc-3002-145 FIX #2): keeps the 0.05s
        # cadence intact; load_tolerant_keepalive itself throttles to at most
        # one @@REIFY_CLOCK_HEARTBEAT@@ per REIFY_CLOCK_HEARTBEAT_SECS, so this
        # adds negligible overhead per tick.
        load_tolerant_keepalive
        tick=$(( tick + 1 ))
    done
    return 1
}

# _wait_for_marker <file> <pattern> <deadline-seconds>
# Polls <file> for a line containing <pattern> (fixed-string grep) in 0.05s ticks.
# Returns 0 as soon as the marker appears, or non-zero once the generous deadline
# elapses.  Used for causal ordering on @@REIFY_CLOCK_*@@ markers in Section F
# (R-technique: proves verify.sh entered the contended wait while holder still holds).
_wait_for_marker() {
    local file="$1"
    local pattern="$2"
    local deadline_s="$3"
    local max_ticks=$(( deadline_s * 20 ))
    local tick=0
    while [ "$tick" -lt "$max_ticks" ]; do
        grep -qF "$pattern" "$file" 2>/dev/null && return 0
        sleep 0.05
        # Keepalive tick (task 4931 / esc-3002-145 FIX #2): this poll can run
        # up to ~600s under load (_load_scaled_deadline 120 600 in Section F),
        # entirely on the caller's own stderr with zero interim output.
        # load_tolerant_keepalive throttles to REIFY_CLOCK_HEARTBEAT_SECS, so
        # the 0.05s cadence is unaffected.
        load_tolerant_keepalive
        tick=$(( tick + 1 ))
    done
    return 1
}

# assert_marker <label> <file> <token>
# Checks that <file> contains the literal <token> string (fixed-string grep).
# The token argument rides ONLY in the suppressed grep-command argument — it
# never appears in the echoed PASS/FAIL description — so @@REIFY_CLOCK_*@@
# tokens cannot leak into the parent verify stream via assert()'s stdout echo
# (esc-4789-63 / feedback_heartbeat_idle_backstop_false_kill_leaked_markers).
# Use this helper for ANY assertion whose pattern is an orchestrator-parsed
# marker (@@REIFY_CLOCK_*@@, @@SEMAPHORE_ACQUIRE@@, @@SEMAPHORE_RELEASE@@, …).
assert_marker() {
    local label="$1"
    local file="$2"
    local token="$3"
    assert "$label" grep -qF "$token" "$file"
}

# ===========================================================================
# Lane preflight readiness gate
# ===========================================================================
# require_lane_preflight_outputs <root>
# The members' nested verify.sh runs read two gitignored lane outputs: the
# generated tree-sitter-reify/src/ (scripts/tree-sitter-generate.sh) and the
# GUI sidecar placeholder (scripts/ensure-gui-sidecar-placeholder.sh). Every
# verify plan that runs an infra member makes both first, in
# scripts/reify_verify/build.py STATIC_GATES. This gate
# asks each owning script's read-only `--check` and never makes either output,
# because this suite shares the lane with other run_all members. Sets the
# GLOBAL _LANE_READY to "1" (rc 0), or to "0" (rc 1) with one stderr line
# naming each output that is not ready and the command that makes it.
require_lane_preflight_outputs() {
    if [ "$#" -ne 1 ]; then
        echo "require_lane_preflight_outputs: usage: require_lane_preflight_outputs <root>" >&2
        _LANE_READY=0
        return 1
    fi
    local _root="$1"
    local -a _missing=()
    bash "$_root/scripts/tree-sitter-generate.sh" --check >/dev/null \
        || _missing+=("tree-sitter-reify/src/ is stale or missing (run scripts/tree-sitter-generate.sh)")
    bash "$_root/scripts/ensure-gui-sidecar-placeholder.sh" --check >/dev/null \
        || _missing+=("the GUI sidecar placeholder is missing (run scripts/ensure-gui-sidecar-placeholder.sh)")
    if [ "${#_missing[@]}" -eq 0 ]; then
        _LANE_READY=1
        return 0
    fi
    _LANE_READY=0
    local _list
    _list="$(printf '%s; ' "${_missing[@]}")"
    echo "require_lane_preflight_outputs: lane preflight outputs under '$_root' are not ready: ${_list%; }. Every verify plan that runs an infra member runs both scripts first, in scripts/reify_verify/build.py STATIC_GATES (pinned by tests/infra/test_verify_plan_cases.py TestInfraAfterPreflight); this suite never makes the outputs itself, because it shares the lane with other run_all members." >&2
    return 1
}

# ===========================================================================
# _assert_serialized_events helper (task 5144 F2)
# ===========================================================================
# _assert_serialized_events <acq> <rel> <max_acq> <min_rel>
# Guarded replacement for a raw `test "$max_acq" -ge "$min_rel"` causal check
# (Section A). Validates all four operands are non-empty integers
# (the same ''|*[!0-9]*-case idiom load_tolerance_lib.sh uses) BEFORE any
# -eq/-ge comparison touches them, so an empty/non-numeric operand — the
# exact symptom left by an empty REIFY_SLOT_EVENT_LOG (task 5144 cause 1:
# both nested verify runs exiting before ever acquiring the slot) — never
# reaches a bare `test` and produces "test: : integer expression expected".
# That message was a SYMPTOM of the empty log surfacing through
# test_helpers.sh's assert() `if "$@"` line, not a test_helpers.sh bug.
#
# Returns 0 iff acq==2, rel==2, AND max(ACQUIRE_ts) >= min(RELEASE_ts) — i.e.
# both runs traversed the gated region and the second critical section began
# only after the first ended (true hold-serialization at N=1). Returns 1
# with a diagnostic on stderr otherwise: naming the empty/incomplete event
# log when any operand is non-numeric or when acq/rel==0 (no ACQUIRE/RELEASE
# events recorded at all), or a descriptive not-serialized message when the
# counts/ordering simply don't satisfy serialization. Pure — never mutates
# anything, safe to call directly under set -euo pipefail via `assert`.
_assert_serialized_events() {
    local _acq="$1" _rel="$2" _max_acq="$3" _min_rel="$4"
    local _v

    for _v in "$_acq" "$_rel" "$_max_acq" "$_min_rel"; do
        case "$_v" in
            ''|*[!0-9]*)
                echo "ERROR: _assert_serialized_events: event log is empty or incomplete — no ACQUIRE/RELEASE events recorded (acq='${_acq}' rel='${_rel}' max_acq='${_max_acq}' min_rel='${_min_rel}'); cannot assert causal serialization" >&2
                return 1
                ;;
        esac
    done

    # All four operands are confirmed non-empty integers below this point —
    # bare -eq/-ge comparisons are now safe.
    if [ "$_acq" -eq 0 ] || [ "$_rel" -eq 0 ]; then
        echo "ERROR: _assert_serialized_events: event log is empty — no ACQUIRE/RELEASE events recorded (acq=${_acq} rel=${_rel})" >&2
        return 1
    fi

    if [ "$_acq" -eq 2 ] && [ "$_rel" -eq 2 ] && [ "$_max_acq" -ge "$_min_rel" ]; then
        return 0
    fi

    echo "ERROR: _assert_serialized_events: events NOT serialized (acq=${_acq} rel=${_rel} max_acq=${_max_acq} min_rel=${_min_rel}; expected exactly 2 ACQUIRE + 2 RELEASE events with max(ACQUIRE_ts) >= min(RELEASE_ts))" >&2
    return 1
}

# ===========================================================================
# _dump_captured_stderr helper (task 5144 F2 mode-4)
# ===========================================================================
# _dump_captured_stderr <label> <errfile>
# Observability helper for the 5111 "silent FAIL" mode: dumps a nested run's
# captured stderr (tail -50, matching assert()'s own captured-output dump in
# test_helpers.sh) under a clear bracketed header naming <label>, so a
# failing exit-code assertion (Sections A/B/C/F) or a failed Section F2
# print-plan capture has a diagnosable reason in the log instead of silence.
# <errfile> missing or empty (0 bytes) prints a graceful "(no stderr
# captured)" note rather than an empty/confusing header.
#
# MUST NEVER abort its caller under set -euo pipefail: always returns 0
# regardless of <errfile>'s state, because it is invoked as a bare
# diagnostic statement (not wrapped in a guarded assert). Complements, not
# replaces, assert()'s own dump-on-FAIL (which dumps the CHECKER's captured
# output — empty for a numeric `test $RC -eq 0` checker); this dumps the
# SEPARATE nested-run errfile that holds the actual reason.
_dump_captured_stderr() {
    local _label="$1"
    local _errfile="$2"
    echo "  ---- [${_label}] captured stderr ----"
    if [ -s "$_errfile" ]; then
        tail -n 50 "$_errfile" | sed 's/^/  | /'
    else
        echo "  (no stderr captured)"
    fi
    echo "  ---- [${_label}] end captured stderr ----"
    return 0
}

# _run_capturing <outfile> <cmd...>
# Run <cmd...> with combined stdout+stderr redirected to <outfile>; returns
# <cmd...>'s own exit code so callers can assert on BOTH the captured text
# (substring checks) and the numeric result, e.g.:
#   _rc=0; _run_capturing "$out" some_helper args || _rc=$?
# set -e-safe ONLY when callers use that `|| _rc=$?` idiom (matching this
# file's existing `wait "$_pid" || _rc=$?` pattern) — this helper's own
# non-zero return would otherwise abort the suite under set -euo pipefail.
_run_capturing() {
    local _outfile="$1"
    shift
    local _rc=0
    "$@" >"$_outfile" 2>&1 || _rc=$?
    return "$_rc"
}
