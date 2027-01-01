#!/usr/bin/env bash
# run-all-bucket: pool
# pool: its fixtures live in its mktemp dirs, and the one thing it runs from the
# lane, `verify.sh compile-gate`, writes nothing there.
# Integration gate (PRD task ε): the semaphore e2e family's helper contracts
# and compile-gate sections:
#   - contract tests of verify_semaphore_e2e_lib.sh's helpers: Part B
#     _load_scaled_deadline, Part D require_lane_preflight_outputs, Part E
#     _assert_serialized_events, Part F _dump_captured_stderr, and
#     apply_hermetic_env's lane-isolation exports;
#   - Section E (compile-gate neutralized in the hermetic env), G0 (G2's
#     harness/updater contracts, with T1's _clear_psi_fixture_on_marker) and G
#     (PSI hold + admit-on-drop), which drive the REAL `verify.sh compile-gate`;
#   - Section I, the marker-isolation scan of every family file.
# Siblings (task 9114): test_verify_semaphore_e2e_slot.sh (Sections A/B/C/F/H)
# and test_verify_semaphore_e2e_plan.sh (Section D).
#
# Task 5144 residual failure-mode stabilization (07-07/08 survey; this suite was
# the top infra flakiness offender). Four residual live modes, each root-caused
# and resolved below; all four are covered by the family's assertions (this
# file's unit-test blocks Part D/E/F for the mechanism, the slot member's
# Sections A/B/C/F1/F2 for the execute-mode acceptance signal, load-accepted per
# step-9 — see below):
#
#   mode-1 (5077) — nested verify.sh exit 127 + "test_helpers.sh:42 integer
#     expression expected" + "tree-sitter pre-generation failed". Two causes:
#     (a) the OLD per-section REAL tree-sitter pre-gen inside make_stub_bin was
#         load-fragile — an interrupted regen left partial/0-byte outputs that
#         cascaded into the next section's nested-verify post-check. Now a
#         ONE-TIME, read-only suite-start gate (require_lane_preflight_outputs,
#         in verify_semaphore_e2e_lib.sh, called by the slot member) asks each
#         lane preflight output's owning script for its `--check`, and the
#         execute-mode sections run only when both are ready, so every nested
#         verify hits the up-to-date fast-path. The suite never generates:
#         every verify plan that runs an infra member makes both outputs
#         first, in scripts/reify_verify/build.py STATIC_GATES.
#     (b) an empty REIFY_SLOT_EVENT_LOG (both nested runs exiting before ever
#         acquiring the slot) fed an empty operand into the slot member's
#         Section A's raw `test -ge` causal check, surfacing as "integer
#         expression expected" via test_helpers.sh assert()'s `if "$@"` line.
#         test_helpers.sh:42 (task 4968) is already guarded — the failing
#         "line 42" copy in the 5077 log was a STALE branch's nested
#         test_helpers.sh from an earlier era. Fixed at THIS suite's level (not
#         by editing test_helpers.sh) via _assert_serialized_events, which
#         validates all four causal operands as non-empty integers before any
#         -eq/-ge comparison touches them.
#   mode-2 (5125) — the slot member's Section B rc=2: a merge-role nested verify
#     re-emitted run_all.sh's plan and recursed (run_all -> this suite -> merge
#     verify -> run_all -> ...), SIGKILLed at the 30m wall. Already fixed ON
#     MAIN by the REIFY_INFRA_SUITE_ACTIVE re-entrancy sentinel (commit
#     cd12443277, task 5125) and inherited by this branch — no 5144 change was
#     needed here; see the lib's run_merge_while_task_slot_held and its
#     REIFY_INFRA_SUITE_ACTIVE=1 spawn.
#   mode-3 (5127) — rc=127. The task hypothesized a hardcoded sandbox
#     copy-list; verified FALSE for this suite — it copies no scripts into any
#     sandbox, every section runs $REPO_ROOT/scripts/verify.sh directly
#     (make_stub_bin only stubs cargo/npm/tree-sitter onto PATH). rc=127 is
#     therefore the same recursion class as mode-2 (a nested run_all hitting a
#     not-yet-present command on a stale branch): eliminated by the inherited
#     mode-2 guard and now diagnosable via _dump_captured_stderr if it recurs.
#     No copy-list-derivation code was added — it would be dead code against a
#     non-existent list.
#   mode-4 (5111) — silent FAIL with no captured reason: the slot member's
#     exit-code assertions (Sections A/B/C/F1/F2) dumped only the numeric
#     checker's (empty) output, never the nested run's own stderr. Fixed by
#     _dump_captured_stderr, wired into every execute-mode section on failure.
#
# Acceptance (task 5144 step-9): the full suite (unit-test blocks + Sections
# A-I, then one file) is green both at idle and under
# tests/infra/cpu_load_fixture.sh-induced load. Every wall-clock DEADLINE in the
# acceptance path is already _load_scaled_deadline-scaled
# (REIFY_LOAD_TOLERANCE_FACTOR-scaled); the slot member's HOLD_S / MERGE_WAIT
# and run_task_with_slot_held's C_HOLD_S stay intentionally FIXED — they are
# external-holder hold durations, not anti-hang deadlines, and scaling them
# would only lengthen the acceptance run without changing what is proven. No
# assertion went flaky under load during step-9's acceptance pass, so no
# deadline required rescaling.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
# The hermetic verify harness and the helpers the e2e members share (task 9114).
[ -f "$SCRIPT_DIR/verify_semaphore_e2e_lib.sh" ] || { echo "ERROR: verify_semaphore_e2e_lib.sh not found at $SCRIPT_DIR/verify_semaphore_e2e_lib.sh"; exit 1; }
source "$SCRIPT_DIR/verify_semaphore_e2e_lib.sh"

# derive_source_closure (S18 λ, #9109): the tree-sitter readiness fixtures
# copy scripts/tree-sitter-generate.sh plus every lib it sources, derived
# rather than hand-listed (precedent: task 9318).
[ -f "$SCRIPT_DIR/copy_list_preflight_lib.sh" ] || { echo "ERROR: copy_list_preflight_lib.sh not found at $SCRIPT_DIR/copy_list_preflight_lib.sh"; exit 1; }
source "$SCRIPT_DIR/copy_list_preflight_lib.sh"

# Keepalive fd 3 for the polls' heartbeat (rationale at the lib's open_keepalive_fd).
open_keepalive_fd

echo "=== verify.sh semaphore e2e tests (task 4505, PRD task ε) ==="

trap cleanup EXIT

# ===========================================================================
# Section G2's causal PSI-fixture updater (task 5839). The hermetic harness
# (make_stub_bin, apply_hermetic_env, the slot-holder drivers), the readiness
# gate and the shared helpers live in verify_semaphore_e2e_lib.sh.
# ===========================================================================

# _clear_psi_fixture_on_marker <watch_file> <marker> <deadline_s> <fixture_path> <quiet_avg10>
# Causal replacement for a fixed `sleep N` PSI-fixture updater (task 5839).
# Blocks until the gate under test PROVES it observed pressure — i.e. until
# <marker> lands in <watch_file> — and only then clears <fixture_path> to
# <quiet_avg10>.  A wall-clock delay cannot express this: the gate's startup
# latency (bash + verify.sh's preamble, which sources lib.sh, cpu-admit.sh and
# lib_clock_stop.sh) is unbounded under load, and cpu-admit.sh admits on its
# FIRST poll when avg10 is already below threshold — taking the uncontended
# fast path with _ca_waited=0, so clock_enter_wait/clock_maybe_heartbeat are
# never reached and clock_exit_wait emits no START.  Measured at base
# HEAD=c89bac9267: rc=0 with ZERO clock markers and empty stderr.
# Returns 0 once rewritten; 1 with the fixture UNCHANGED if the deadline
# elapses, so a gate that never entered the wait fails LOUDLY downstream
# (its own `timeout` bound fires → rc 124) instead of being handed a spurious
# admit that would leave only the marker asserts red — the very signature 5839
# exists to remove.
#
# MARKER-STREAM NOTE: this helper is not marker-silent, and is not meant to be.
# _wait_for_marker calls load_tolerant_keepalive on every 0.05s tick, and that
# emits a real @@REIFY_CLOCK_HEARTBEAT@@ line to ${REIFY_KEEPALIVE_FD:-2} — fd 3
# in this suite (opened by verify_semaphore_e2e_lib.sh's open_keepalive_fd),
# i.e. the parent stream — on the FIRST tick, because the throttle's
# _REIFY_KEEPALIVE_LAST_EMIT_EPOCH starts empty and defaults to 0.
# That emission is deliberate (it is what keeps a long causal wait from tripping
# dark-factory's 180s heartbeat-idle backstop) and it can never reach the file
# being polled, since fd 3 is dup'd from the ORIGINAL stderr, kept distinct from
# every $*_ERR capture this suite greps.  What must stay marker-free is the
# helper's own DIAGNOSTIC LINE below (T1f pins exactly that, and no more).
_clear_psi_fixture_on_marker() {
    local _watch="$1" _marker="$2" _deadline_s="$3" _fixture="$4" _avg10="$5"
    if ! _wait_for_marker "$_watch" "$_marker" "$_deadline_s"; then
        # Deliberately does NOT echo "$_marker": the token would leak into the
        # parent verify stream and be parsed as a real clock-stop event by
        # dark_factory:1916 (esc-4789-63, the same hazard assert_marker
        # documents).  Describe the marker, never print it.
        echo "  [5839] _clear_psi_fixture_on_marker: gate never emitted the awaited clock marker within ${_deadline_s}s; fixture left stuck (downstream asserts will fail loudly)" >&2
        return 1
    fi
    # Atomic swap: the gate re-opens <fixture_path> on every poll, so a
    # truncate-then-write could be read mid-write.  An empty read would make
    # cpu_admit's `[ -z "$_avg10" ]` branch admit, silently converting a
    # partial write into a passing test.  Same-directory temp + mv is a
    # rename, so every poll sees either the old or the new content.
    local _tmp="${_fixture}.tmp.$$"
    printf 'some avg10=%s avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' \
        "$_avg10" > "$_tmp"
    mv -f "$_tmp" "$_fixture"
    return 0
}

# ===========================================================================
# Unit-test-only fixtures (task 5144; S18 λ #9109): checkout-shaped roots the
# REAL tree-sitter-generate.sh generates through a stub CLI. Hermetic — NEVER
# the real tree-sitter-reify/src/.
# ===========================================================================

# _write_ts_fixture_cli <dir>
# Copy the shared stub `tree-sitter` (tests/infra/fixtures/tree_sitter_stub_cli.sh,
# also test_tree_sitter_generate_without_cli.py's) into <dir>: its `generate`
# writes the outputs at the passed --abi plus the three headers into the cwd's
# src/; any other subcommand exits 0.
_write_ts_fixture_cli() {
    local _dir="$1"
    mkdir -p "$_dir" || return 1
    cp "$SCRIPT_DIR/fixtures/tree_sitter_stub_cli.sh" "$_dir/tree-sitter" || return 1
    chmod +x "$_dir/tree-sitter" || return 1
}

# _ts_fixture_generate <root>
# Run <root>'s copy of the real script (no --force) through <root>/stub-bin,
# so the script itself generates and attests <root>/tree-sitter-reify/src/.
_ts_fixture_generate() {
    local _root="$1"
    PATH="$_root/stub-bin:$PATH" bash "$_root/scripts/tree-sitter-generate.sh" >/dev/null
}

# _make_ts_fixture_root <root> <mode>
# Build checkout-shaped <root>: scripts/ holds tree-sitter-generate.sh plus
# derive_source_closure's libs (never a hand list), tree-sitter-reify/ a
# fixture grammar.js, stub-bin/ the stub CLI. The real script generates src/,
# and --check must read it current BEFORE <mode> applies, so every unhealthy
# mode mutates a tree proven current. Returns 1 with a diagnostic on failure.
# <mode>:
#   healthy            — no mutation.
#   zero_byte_parser   — src/parser.c truncated to 0 bytes (the corruption
#                         class of a killed real generate, task 5144 cause 1).
#   missing_output     — src/node-types.json removed.
#   unattested_parser  — src/parser.c gains bytes the outputs manifest does
#                         not attest (the S18 λ signal, read as ready by the
#                         deleted three-check copy of the predicate).
_make_ts_fixture_root() {
    local _root="$1" _mode="$2" _lib
    local _src="$_root/tree-sitter-reify/src"
    mkdir -p "$_root/scripts" "$_src" || return 1
    cp "$REPO_ROOT/scripts/tree-sitter-generate.sh" "$_root/scripts/" || return 1
    while IFS= read -r _lib; do
        cp "$REPO_ROOT/scripts/$_lib" "$_root/scripts/" || return 1
    done < <(derive_source_closure "$REPO_ROOT/scripts" tree-sitter-generate.sh)
    printf 'module.exports = grammar({ name: "fake_reify_fixture_5144" });\n' \
        > "$_root/tree-sitter-reify/grammar.js" || return 1
    _write_ts_fixture_cli "$_root/stub-bin" || return 1

    if ! _ts_fixture_generate "$_root"; then
        echo "_make_ts_fixture_root: the real tree-sitter-generate.sh failed to generate '$_root'" >&2
        return 1
    fi
    if ! bash "$_root/scripts/tree-sitter-generate.sh" --check >/dev/null; then
        echo "_make_ts_fixture_root: --check does not read the freshly generated '$_root' as current" >&2
        return 1
    fi

    case "$_mode" in
        healthy)
            ;;
        zero_byte_parser)
            : > "$_src/parser.c" || return 1
            ;;
        missing_output)
            rm -f "$_src/node-types.json" || return 1
            ;;
        unattested_parser)
            printf '/* bytes the outputs manifest does not attest */\n' >> "$_src/parser.c" || return 1
            ;;
        *)
            echo "_make_ts_fixture_root: unknown mode '$_mode'" >&2
            return 1
            ;;
    esac
}

# _make_lane_fixture_root <root> <ts_mode> <present|absent>
# _make_ts_fixture_root <root> <ts_mode>, plus <root>/scripts/ holding a copy
# of the real ensure-gui-sidecar-placeholder.sh. For `present` that copy runs
# in its default mode, so the real script makes <root>'s sidecar; for `absent`
# no gui/ exists. Returns 1 with a diagnostic on failure.
_make_lane_fixture_root() {
    local _root="$1" _ts_mode="$2" _sidecar="$3"
    _make_ts_fixture_root "$_root" "$_ts_mode" || return 1
    cp "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" "$_root/scripts/" || return 1
    case "$_sidecar" in
        present)
            bash "$_root/scripts/ensure-gui-sidecar-placeholder.sh" 2>/dev/null || return 1
            ;;
        absent)
            ;;
        *)
            echo "_make_lane_fixture_root: unknown sidecar mode '$_sidecar'" >&2
            return 1
            ;;
    esac
}

# _tree_digest <dir>
# A sorted `sha256sum` listing of every file under <dir> (paths relative to
# it), or the fixed token __ABSENT__ when <dir> does not exist.
_tree_digest() {
    local _dir="$1"
    if [ ! -d "$_dir" ]; then
        echo "__ABSENT__"
        return 0
    fi
    ( cd "$_dir" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum )
}

# ===========================================================================
# _load_scaled_deadline unit tests (Part B helper, task #4895 S3)
# ===========================================================================
# Deterministic: REIFY_LOAD_TOLERANCE_FACTOR env-injection overrides host load,
# exactly like test_load_tolerance_lib.sh Test 6.  Assertions are exact integer
# identities of load_tolerant_attempts (BASE x factor) plus the MAX-cap logic.
# '|| echo UNDEFINED' provides a safe fallback for any unexpected definition failure;
# _load_scaled_deadline is defined by verify_semaphore_e2e_lib.sh.
echo ""
echo "--- _load_scaled_deadline unit tests (Part B helper, task 4895) ---"

_LSD_T1="$(REIFY_LOAD_TOLERANCE_FACTOR=4 _load_scaled_deadline 30 2>/dev/null || echo UNDEFINED)"
_LSD_T2="$(REIFY_LOAD_TOLERANCE_FACTOR=8 _load_scaled_deadline 180 600 2>/dev/null || echo UNDEFINED)"
_LSD_T3="$(REIFY_LOAD_TOLERANCE_FACTOR=1 _load_scaled_deadline 60 2>/dev/null || echo UNDEFINED)"

assert "_load_scaled_deadline factor=4 base=30 == 120 (scales: 30x4)" \
    test "$_LSD_T1" = "120"
assert "_load_scaled_deadline factor=8 base=180 max=600 == 600 (MAX cap: 180x8=1440 clamped to 600)" \
    test "$_LSD_T2" = "600"
assert "_load_scaled_deadline factor=1 base=60 == 60 (idle floor: factor=1 preserves BASE)" \
    test "$_LSD_T3" = "60"

# ===========================================================================
# _clear_psi_fixture_on_marker unit tests (G2 causal updater, task 5839)
# ===========================================================================
# Pins the contract of the causal replacement for Section G2's old fixed
# `sleep 2` PSI-fixture updater: the fixture must be cleared when the gate has
# PROVEN it observed pressure (a clock marker landed in the watch file), and
# NEVER on wall-clock alone.  Every case here is hermetic — the watch file is a
# plain fixture written by this block, no verify.sh is spawned — so the whole
# block runs in ~3s and is load-independent apart from T1e's deliberate 2s
# writer delay.  Runs early (before the compile-gate sections) for fast
# feedback.  The awaited token rides only in printf/helper ARGUMENTS here,
# never in an echoed assert description (esc-4789-63; see assert_marker).
echo ""
echo "--- _clear_psi_fixture_on_marker unit tests (G2 causal updater, task 5839) ---"

_CPF_DIR="$(mktemp -d)"
_TMPDIRS+=("$_CPF_DIR")
_CPF_STUCK='some avg10=99.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n'

# --- T1a/T1b: marker ALREADY present → returns 0 and rewrites the fixture ---
_CPF_WATCH_A="$_CPF_DIR/watch_a.txt"
_CPF_PSI_A="$_CPF_DIR/psi_a"
# shellcheck disable=SC2059  # _CPF_STUCK is a literal format string, not user input
printf "$_CPF_STUCK" > "$_CPF_PSI_A"
printf '%s\n' '@@REIFY_CLOCK_HEARTBEAT@@ reason=psi_pressure waited=1' > "$_CPF_WATCH_A"

_CPF_RC_A=0
_clear_psi_fixture_on_marker "$_CPF_WATCH_A" '@@REIFY_CLOCK_HEARTBEAT@@' 5 "$_CPF_PSI_A" 10.00 \
    2>/dev/null || _CPF_RC_A=$?

assert "T1a: _clear_psi_fixture_on_marker returns 0 when the awaited marker is already present" \
    test "$_CPF_RC_A" -eq 0
assert "T1b: marker observed → fixture rewritten to the quiet avg10 (10.00 present, 99.00 gone)" \
    bash -c 'grep -qF "avg10=10.00" "$1" && ! grep -qF "avg10=99.00" "$1"' _ "$_CPF_PSI_A"

# --- T1c/T1d/T1f: deadline expiry → non-zero, fixture UNCHANGED, no token leak ---
# T1d is THE assert that encodes the 5839 fix: a wall-clock deadline must never
# be sufficient to clear the fixture.  Deadline 1 keeps this to ~1s
# (_wait_for_marker ticks at 0.05s × 20/s).
_CPF_WATCH_C="$_CPF_DIR/watch_c.txt"
_CPF_PSI_C="$_CPF_DIR/psi_c"
_CPF_DIAG_C="$_CPF_DIR/diag_c.txt"
: > "$_CPF_WATCH_C"
# shellcheck disable=SC2059
printf "$_CPF_STUCK" > "$_CPF_PSI_C"

_CPF_RC_C=0
_clear_psi_fixture_on_marker "$_CPF_WATCH_C" '@@REIFY_CLOCK_HEARTBEAT@@' 1 "$_CPF_PSI_C" 10.00 \
    2>"$_CPF_DIAG_C" || _CPF_RC_C=$?

assert "T1c: deadline elapses with no marker → returns non-zero (got ${_CPF_RC_C})" \
    test "$_CPF_RC_C" -ne 0
assert "T1d: deadline expiry leaves the fixture UNCHANGED (never clears on wall-clock alone)" \
    bash -c 'grep -qF "avg10=99.00" "$1" && ! grep -qF "avg10=10.00" "$1"' _ "$_CPF_PSI_C"
# T1f is scoped to the helper's OWN fd-2 diagnostic ($_CPF_DIAG_C) and claims
# nothing about the parent stream: _wait_for_marker's per-tick
# load_tolerant_keepalive legitimately writes a @@REIFY_CLOCK_HEARTBEAT@@ line to
# fd 3 (the suite's real stderr) on its first tick, so the run above DOES put a
# marker on the parent stream by design.  The regression this catches is a
# diagnostic that interpolates the awaited token (esc-4789-63) — see the helper's
# MARKER-STREAM NOTE for why the two streams are deliberately different.
assert "T1f: the timeout DIAGNOSTIC LINE carries no clock-marker token (the fd-3 keepalive heartbeat is separate and intentional)" \
    bash -c '! grep -qF "@@REIFY_CLOCK_" "$1"' _ "$_CPF_DIAG_C"

# --- T1e: late-arriving marker → the helper BLOCKS until it exists ---
# The elapsed bound is guaranteed by construction, not tuned: the writer sleeps
# 2s before the marker exists, so the helper cannot return before t0+2, and
# floor(t0+2) >= floor(t0)+1 makes the >= 1 integer-seconds check exact.
_CPF_WATCH_E="$_CPF_DIR/watch_e.txt"
_CPF_PSI_E="$_CPF_DIR/psi_e"
: > "$_CPF_WATCH_E"
# shellcheck disable=SC2059
printf "$_CPF_STUCK" > "$_CPF_PSI_E"
(
    sleep 2
    printf '%s\n' '@@REIFY_CLOCK_HEARTBEAT@@ reason=psi_pressure waited=1' >> "$_CPF_WATCH_E"
) &
_CPF_WRITER_E=$!

_CPF_T0="$(date +%s)"
_CPF_RC_E=0
_clear_psi_fixture_on_marker "$_CPF_WATCH_E" '@@REIFY_CLOCK_HEARTBEAT@@' \
    "$(_load_scaled_deadline 30 120)" "$_CPF_PSI_E" 10.00 2>/dev/null || _CPF_RC_E=$?
_CPF_T1="$(date +%s)"

kill "$_CPF_WRITER_E" 2>/dev/null || true
wait "$_CPF_WRITER_E" 2>/dev/null || true

_CPF_ELAPSED_E=$(( _CPF_T1 - _CPF_T0 ))
assert "T1e: late-arriving marker is observed → returns 0 (got ${_CPF_RC_E})" \
    test "$_CPF_RC_E" -eq 0
assert "T1e: late-arriving marker → fixture rewritten to the quiet avg10" \
    bash -c 'grep -qF "avg10=10.00" "$1" && ! grep -qF "avg10=99.00" "$1"' _ "$_CPF_PSI_E"
assert "T1e: helper BLOCKED until the marker existed (elapsed ${_CPF_ELAPSED_E}s >= 1; writer sleeps 2s)" \
    test "$_CPF_ELAPSED_E" -ge 1

# ===========================================================================
# require_lane_preflight_outputs unit tests (Part D helper)
# ===========================================================================
# The gate asks each lane preflight output's owning script for a read-only
# `--check` and never makes an output itself. Each case builds a
# _make_lane_fixture_root root and calls the gate with that root's working
# stub tree-sitter CLI first on PATH, so a gate that regenerated WOULD heal
# the root: "unchanged afterwards" is a real observation, not a vacuous one.
echo ""
echo "--- require_lane_preflight_outputs unit tests (Part D helper) ---"

_RLPO_DIR="$(mktemp -d)"
_TMPDIRS+=("$_RLPO_DIR")

# _rlpo_diag_names <errfile> <text>
# 0 iff the gate's own diagnostic line (prefixed with its name) names <text>.
_rlpo_diag_names() {
    local _lines
    _lines="$(grep -F 'require_lane_preflight_outputs:' "$1")" || return 1
    grep -qF -- "$2" <<<"$_lines"
}

# c1: healthy tree-sitter outputs + present sidecar -> ready.
_RLPO_ROOT1="$_RLPO_DIR/c1"
assert "require_lane_preflight_outputs c1: healthy + present fixture built by the real scripts" \
    _make_lane_fixture_root "$_RLPO_ROOT1" healthy present
_LANE_READY=""
_RLPO_RC1=0
PATH="$_RLPO_ROOT1/stub-bin:$PATH" require_lane_preflight_outputs "$_RLPO_ROOT1" 2>/dev/null || _RLPO_RC1=$?
_RLPO_READY1="${_LANE_READY:-}"
assert "require_lane_preflight_outputs: healthy + present -> _LANE_READY=1 (got '${_RLPO_READY1}')" \
    test "$_RLPO_READY1" = "1"
assert "require_lane_preflight_outputs: healthy + present -> rc 0 (got ${_RLPO_RC1})" \
    test "$_RLPO_RC1" -eq 0

# c2: zero-byte parser.c (a killed generate's corruption class) -> not ready,
# and the gate leaves src/ exactly as it found it.
_RLPO_ROOT2="$_RLPO_DIR/c2"
assert "require_lane_preflight_outputs c2: zero_byte_parser + present fixture built by the real scripts" \
    _make_lane_fixture_root "$_RLPO_ROOT2" zero_byte_parser present
_RLPO_BEFORE2="$(_tree_digest "$_RLPO_ROOT2/tree-sitter-reify/src")"
_LANE_READY=""
_RLPO_ERR2="$_RLPO_DIR/err2.txt"
_RLPO_RC2=0
PATH="$_RLPO_ROOT2/stub-bin:$PATH" _run_capturing "$_RLPO_ERR2" require_lane_preflight_outputs "$_RLPO_ROOT2" || _RLPO_RC2=$?
_RLPO_READY2="${_LANE_READY:-}"
_RLPO_AFTER2="$(_tree_digest "$_RLPO_ROOT2/tree-sitter-reify/src")"
assert "require_lane_preflight_outputs: zero-byte parser.c -> _LANE_READY=0 (got '${_RLPO_READY2}')" \
    test "$_RLPO_READY2" = "0"
assert "require_lane_preflight_outputs: zero-byte parser.c -> rc non-zero (got ${_RLPO_RC2})" \
    test "$_RLPO_RC2" -ne 0
assert "require_lane_preflight_outputs: zero-byte parser.c -> its diagnostic names tree-sitter-generate.sh" \
    _rlpo_diag_names "$_RLPO_ERR2" "tree-sitter-generate.sh"
assert "require_lane_preflight_outputs: zero-byte parser.c -> tree-sitter-reify/src/ unchanged (no regeneration)" \
    test "$_RLPO_BEFORE2" = "$_RLPO_AFTER2"

# c3: a missing output -> not ready, and the gate does not recreate it.
_RLPO_ROOT3="$_RLPO_DIR/c3"
assert "require_lane_preflight_outputs c3: missing_output + present fixture built by the real scripts" \
    _make_lane_fixture_root "$_RLPO_ROOT3" missing_output present
_LANE_READY=""
_RLPO_RC3=0
PATH="$_RLPO_ROOT3/stub-bin:$PATH" require_lane_preflight_outputs "$_RLPO_ROOT3" 2>/dev/null || _RLPO_RC3=$?
_RLPO_READY3="${_LANE_READY:-}"
assert "require_lane_preflight_outputs: missing node-types.json -> _LANE_READY=0 (got '${_RLPO_READY3}')" \
    test "$_RLPO_READY3" = "0"
assert "require_lane_preflight_outputs: missing node-types.json -> rc non-zero (got ${_RLPO_RC3})" \
    test "$_RLPO_RC3" -ne 0
assert "require_lane_preflight_outputs: missing node-types.json -> still absent afterwards (no regeneration)" \
    test ! -e "$_RLPO_ROOT3/tree-sitter-reify/src/node-types.json"

# c4: the S18 λ signal. parser.c is non-empty and the grammar unchanged, but
# parser.c carries bytes its attestation does not vouch for. The deleted
# three-check copy of the predicate (outputs non-empty + grammar hash match)
# read this root as ready; --check reads it stale, so the gate must too.
_RLPO_ROOT4="$_RLPO_DIR/c4"
assert "require_lane_preflight_outputs c4: unattested_parser + present fixture built by the real scripts" \
    _make_lane_fixture_root "$_RLPO_ROOT4" unattested_parser present
_LANE_READY=""
_RLPO_RC4=0
PATH="$_RLPO_ROOT4/stub-bin:$PATH" require_lane_preflight_outputs "$_RLPO_ROOT4" 2>/dev/null || _RLPO_RC4=$?
_RLPO_READY4="${_LANE_READY:-}"
assert "require_lane_preflight_outputs: unattested parser.c (S18 λ signal, read ready by the old copy) -> _LANE_READY=0 (got '${_RLPO_READY4}')" \
    test "$_RLPO_READY4" = "0"
assert "require_lane_preflight_outputs: unattested parser.c -> rc non-zero (got ${_RLPO_RC4})" \
    test "$_RLPO_RC4" -ne 0

# c5: healthy tree-sitter outputs but no GUI sidecar -> not ready, and the
# gate does not create the sidecar.
_RLPO_ROOT5="$_RLPO_DIR/c5"
assert "require_lane_preflight_outputs c5: healthy + absent fixture built by the real scripts" \
    _make_lane_fixture_root "$_RLPO_ROOT5" healthy absent
_LANE_READY=""
_RLPO_ERR5="$_RLPO_DIR/err5.txt"
_RLPO_RC5=0
PATH="$_RLPO_ROOT5/stub-bin:$PATH" _run_capturing "$_RLPO_ERR5" require_lane_preflight_outputs "$_RLPO_ROOT5" || _RLPO_RC5=$?
_RLPO_READY5="${_LANE_READY:-}"
assert "require_lane_preflight_outputs: absent sidecar -> _LANE_READY=0 (got '${_RLPO_READY5}')" \
    test "$_RLPO_READY5" = "0"
assert "require_lane_preflight_outputs: absent sidecar -> rc non-zero (got ${_RLPO_RC5})" \
    test "$_RLPO_RC5" -ne 0
assert "require_lane_preflight_outputs: absent sidecar -> its diagnostic names ensure-gui-sidecar-placeholder.sh" \
    _rlpo_diag_names "$_RLPO_ERR5" "ensure-gui-sidecar-placeholder.sh"
assert "require_lane_preflight_outputs: absent sidecar -> gui/ still absent afterwards (no placeholder made)" \
    test ! -e "$_RLPO_ROOT5/gui"

# ===========================================================================
# _assert_serialized_events unit tests (Part E helper, task 5144 F2)
# ===========================================================================
# Guarded replacement for Section A's raw `test "$A_MAX_ACQ" -ge "$A_MIN_REL"`
# causal check: validates ACQUIRE/RELEASE counts and both timestamps are
# non-empty integers BEFORE any `-ge` comparison, so `test` never sees an
# empty/non-numeric operand. This is the fix for the 5077 log's failure mode:
# both nested verify runs exited 127, leaving an EMPTY event log, so
# A_MAX_ACQ/A_MIN_REL came back empty and the raw `test "" -ge ""` produced
# "test_helpers.sh: line 42: test: : integer expression expected" — a SYMPTOM
# of the empty event log (test_helpers.sh's line-42 `if "$@"` merely executed
# the caller's malformed comparison), not a test_helpers.sh bug.
echo ""
echo "--- _assert_serialized_events unit tests (Part E helper, task 5144 F2) ---"

_ASE_DIR="$(mktemp -d)"
_TMPDIRS+=("$_ASE_DIR")

# Case 1: acq=2 rel=2 max_acq=200 min_rel=100 -> serialized (rc 0).
_ASE_OUT1="$_ASE_DIR/case1.txt"
_ASE_RC1=0
_run_capturing "$_ASE_OUT1" _assert_serialized_events 2 2 200 100 || _ASE_RC1=$?

assert "_assert_serialized_events: acq=2 rel=2 max_acq=200 min_rel=100 -> rc 0 (serialized, got ${_ASE_RC1})" \
    test "$_ASE_RC1" -eq 0

# Case 2: acq=2 rel=2 max_acq=100 min_rel=200 -> NOT serialized (rc non-zero, clear message).
_ASE_OUT2="$_ASE_DIR/case2.txt"
_ASE_RC2=0
_run_capturing "$_ASE_OUT2" _assert_serialized_events 2 2 100 200 || _ASE_RC2=$?

assert "_assert_serialized_events: acq=2 rel=2 max_acq=100 min_rel=200 -> rc non-zero (NOT serialized, got ${_ASE_RC2})" \
    test "$_ASE_RC2" -ne 0
assert "_assert_serialized_events: NOT-serialized case emits a non-empty diagnostic message" \
    bash -c '[ -s "$1" ]' _ "$_ASE_OUT2"

# Case 3: acq=0 rel=0 max_acq="" min_rel="" (empty event log — the 5077 case)
# -> rc non-zero, output does NOT contain "integer expression expected", DOES
# contain a clear "event log empty"/"no ACQUIRE/RELEASE events" diagnostic.
_ASE_OUT3="$_ASE_DIR/case3.txt"
_ASE_RC3=0
_run_capturing "$_ASE_OUT3" _assert_serialized_events 0 0 "" "" || _ASE_RC3=$?

assert "_assert_serialized_events: empty event log (acq=0 rel=0) -> rc non-zero (got ${_ASE_RC3})" \
    test "$_ASE_RC3" -ne 0
assert "_assert_serialized_events: empty event log -> output does NOT contain 'integer expression expected'" \
    bash -c '! grep -qF "integer expression expected" "$1"' _ "$_ASE_OUT3"
assert "_assert_serialized_events: empty event log -> output names the empty event log (event log empty / no ACQUIRE.RELEASE events)" \
    bash -c 'grep -Eqi "event log (is )?empty|no ACQUIRE.*RELEASE events" "$1"' _ "$_ASE_OUT3"

# ===========================================================================
# _dump_captured_stderr unit tests (Part F helper, task 5144 F2 mode-4)
# ===========================================================================
# _dump_captured_stderr is defined by verify_semaphore_e2e_lib.sh, sourced at
# the top of this file — no ordering/definition dependency here. Part F helper
# for mode-4 observability (5111 "silent FAIL"): a nested run's captured stderr,
# dumped under a clear bracketed header, so a failing exit-code assertion
# (test_verify_semaphore_e2e_slot.sh's Sections A/B/C/F) or a set-e-safe
# capture failure (its Section F2) leaves a diagnosable reason instead of
# silence.
# Contract: MUST NEVER abort its caller under set -euo pipefail — always
# returns rc 0 regardless of whether the errfile has content, is empty, or
# is missing — because it is invoked as a bare diagnostic statement, not
# wrapped in a guarded assert. Uses _run_capturing to capture the helper's
# OWN stdout+stderr so tests can assert on both content and rc.
echo ""
echo "--- _dump_captured_stderr unit tests (Part F helper, task 5144 F2 mode-4) ---"

_DCS_DIR="$(mktemp -d)"
_TMPDIRS+=("$_DCS_DIR")

# Case 1: non-empty errfile -> a bracketed header naming the label AND the
# errfile's own content (e.g. via tail) appear in the output.
_DCS_ERR1="$_DCS_DIR/err1.txt"
printf 'nested verify.sh: something exploded\nline 2 of stderr\n' > "$_DCS_ERR1"
_DCS_OUT1="$_DCS_DIR/out1.txt"
_DCS_RC1=0
_run_capturing "$_DCS_OUT1" _dump_captured_stderr "my-label-1" "$_DCS_ERR1" || _DCS_RC1=$?

assert "_dump_captured_stderr: non-empty errfile -> rc 0 (got ${_DCS_RC1})" \
    test "$_DCS_RC1" -eq 0
assert "_dump_captured_stderr: non-empty errfile -> output has a bracketed header naming the label" \
    bash -c 'grep -qF "[my-label-1]" "$1"' _ "$_DCS_OUT1"
assert "_dump_captured_stderr: non-empty errfile -> output contains the errfile's own content" \
    bash -c 'grep -qF "something exploded" "$1"' _ "$_DCS_OUT1"

# Case 2: empty (0-byte) errfile -> a graceful "(no stderr captured)" note, no crash.
_DCS_ERR2="$_DCS_DIR/err2.txt"
: > "$_DCS_ERR2"
_DCS_OUT2="$_DCS_DIR/out2.txt"
_DCS_RC2=0
_run_capturing "$_DCS_OUT2" _dump_captured_stderr "my-label-2" "$_DCS_ERR2" || _DCS_RC2=$?

assert "_dump_captured_stderr: empty errfile -> rc 0, does not crash (got ${_DCS_RC2})" \
    test "$_DCS_RC2" -eq 0
assert "_dump_captured_stderr: empty errfile -> output has a '(no stderr captured)' style note" \
    bash -c 'grep -qi "no stderr captured" "$1"' _ "$_DCS_OUT2"

# Case 3: missing/nonexistent errfile -> same graceful note, rc 0, caller
# survives (no set -e abort) — proven by requiring rc EXACTLY 0 (the
# strongest guarantee: a function that always returns 0 can never trip
# `set -e` regardless of whether its caller guards the call).
_DCS_ERR3="$_DCS_DIR/does-not-exist.txt"
_DCS_OUT3="$_DCS_DIR/out3.txt"
_DCS_RC3=0
_run_capturing "$_DCS_OUT3" _dump_captured_stderr "my-label-3" "$_DCS_ERR3" || _DCS_RC3=$?

assert "_dump_captured_stderr: missing errfile -> rc 0, caller survives (got ${_DCS_RC3})" \
    test "$_DCS_RC3" -eq 0
assert "_dump_captured_stderr: missing errfile -> output has a '(no stderr captured)' style note" \
    bash -c 'grep -qi "no stderr captured" "$1"' _ "$_DCS_OUT3"

# ===========================================================================
# apply_hermetic_env lane-isolation exports
# ===========================================================================
# The nested verify.sh runs must not write the lane's merge-role attempt stamp
# (target/reify-verify-attempt.json) or the ledger tool's
# scripts/**/__pycache__. Only an EXPORTED value reaches a nested verify, so a
# GRANDCHILD `bash -c` reads each knob after apply_hermetic_env ran in a
# subshell that first dropped any ambient value. Spawns no verify.sh.
echo ""
echo "--- apply_hermetic_env lane-isolation exports ---"

_HE_DIR="$(mktemp -d)"
_TMPDIRS+=("$_HE_DIR")
mkdir -p "$_HE_DIR/run/stubs"

# _path_is_under <path> <dir/>: 0 iff <path> starts with <dir/>.
_path_is_under() {
    case "$1" in
        "$2"*) return 0 ;;
    esac
    return 1
}

_HE_OUT="$(
    unset REIFY_VERIFY_ATTEMPT_SIDECAR PYTHONDONTWRITEBYTECODE
    apply_hermetic_env "$_HE_DIR/run/stubs" "$_HE_DIR/run/sem.lock" 1
    bash -c 'printf "%s\n%s\n" "${REIFY_VERIFY_ATTEMPT_SIDECAR:-__UNSET__}" "${PYTHONDONTWRITEBYTECODE:-__UNSET__}"'
)"
_HE_SIDECAR="$(sed -n 1p <<<"$_HE_OUT")"
_HE_NO_BYTECODE="$(sed -n 2p <<<"$_HE_OUT")"

assert "apply_hermetic_env: exports REIFY_VERIFY_ATTEMPT_SIDECAR under the run's own dir (got '${_HE_SIDECAR}')" \
    _path_is_under "$_HE_SIDECAR" "$_HE_DIR/run/"
assert "apply_hermetic_env: the exported attempt sidecar is not under the lane's target/ (got '${_HE_SIDECAR}')" \
    bash -c 'case "$1" in "$2"*) exit 1 ;; esac' _ "$_HE_SIDECAR" "$REPO_ROOT/target"
assert "apply_hermetic_env: exports PYTHONDONTWRITEBYTECODE=1 (got '${_HE_NO_BYTECODE}')" \
    test "$_HE_NO_BYTECODE" = "1"

# run_hermetic_compile_gate_capture
# Drives verify.sh compile-gate (execute-only entry) under apply_hermetic_env and
# captures stderr to E_ERR.  Sets E_RC (expected 0: gate disabled by hermetic env).
# Section E proves apply_hermetic_env exports REIFY_COMPILE_GATE_DISABLE=1, causing
# cpu-admit.sh to emit "verify.sh: compile-gate disabled" to stderr and return 0.
# Lighter than the full test --scope all path: no make_stub_bin (compile-gate
# dispatched at verify.sh:449-452 BEFORE cargo/npm/tree-sitter pipeline) — near-instant.
run_hermetic_compile_gate_capture() {
    local _tmpdir _stubdir _lock
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")
    _stubdir="$_tmpdir/stubs"
    _lock="$_tmpdir/sem.lock"
    mkdir -p "$_stubdir"

    E_ERR="$_tmpdir/e_err.txt"
    touch "$E_ERR"

    E_RC=0
    (
        apply_hermetic_env "$_stubdir" "$_lock"
        DF_VERIFY_ROLE=task timeout "$(_load_scaled_deadline 30 120)" bash "$REPO_ROOT/scripts/verify.sh" compile-gate
    ) 2>"$E_ERR" || E_RC=$?
}

# ===========================================================================
# Section E: compile-gate neutralized in hermetic env (load-robustness root-cause guard)
# ===========================================================================
# S-technique structural proof: apply_hermetic_env must export
# REIFY_COMPILE_GATE_DISABLE=1, causing cpu-admit.sh to emit the fixed marker
# "verify.sh: compile-gate disabled" to stderr and exit 0.  This is the
# load-independent proof that the task-4853 compile-gate is neutralized in
# every hermetic execute section — the root-cause guard against esc-4288-206.
# Uses `verify.sh compile-gate` (execute-only entry, dispatched before the
# cargo/npm/tree-sitter pipeline) so the run is near-instant; make_stub_bin
# overhead is gone.  Removing apply_hermetic_env's DISABLE export → RED (both
# marker and exit-0 assertions fail).
echo ""
echo "--- Section E: compile-gate neutralized in hermetic env (load-robustness root-cause guard) ---"

E_RC=0
E_ERR=""
run_hermetic_compile_gate_capture
assert "Section E structural: stderr contains compile-gate disabled marker (verify.sh: compile-gate disabled)" \
    grep -qF 'verify.sh: compile-gate disabled' "$E_ERR"
assert "Section E: verify.sh compile-gate exits 0 (execute-only entry, gate disabled)" \
    test "$E_RC" -eq 0

# run_compile_gate_psi_capture <psi_proc_path> <mem_proc_path> <timeout_secs> [err_path]
# Drives `verify.sh compile-gate` (execute-only entry, dispatched before the
# cargo/npm/tree-sitter pipeline — no make_stub_bin needed) under an injected
# PSI fixture.  Unlike run_hermetic_compile_gate_capture, this does NOT use
# apply_hermetic_env (which unconditionally sets REIFY_COMPILE_GATE_DISABLE=1)
# — this harness exercises the REAL gate.  Captures stderr to G_ERR; G_RC is
# the `timeout`-wrapped exit code (124 when still holding at the bound).
# Mirrors run_hermetic_compile_gate_capture's shape (task 4920: proves the
# admit-mode hold + clock-stop markers on the verify.sh compile-gate path).
# [err_path] (optional, task 5839): capture the child's stderr to exactly this
# path and set G_ERR to it, instead of to a private mktemp path.
run_compile_gate_psi_capture() {
    local _psi="$1" _mem="$2" _bound="$3" _err="${4:-}"
    local _tmpdir
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")

    # Optional explicit capture path (task 5839): Section G2's causal updater
    # must poll the SAME file the gate writes, and it forks BEFORE this
    # function runs — at which point $G_ERR still holds the PREVIOUS section's
    # capture file, which legitimately contains its own HEARTBEAT marker.
    # Letting the caller pre-create and pass the path removes that stale-marker
    # hazard.  Omitted → the original private mktemp path (G1's call site is
    # unchanged).
    if [ -n "$_err" ]; then
        G_ERR="$_err"
    else
        G_ERR="$_tmpdir/g_err.txt"
    fi
    # Idempotent on an already-created file; preserves the "capture file always
    # exists before the child starts" guarantee _wait_for_marker's
    # `grep … 2>/dev/null` relies on.
    touch "$G_ERR"

    G_RC=0
    (
        export REIFY_COMPILE_GATE_PROC_PATH="$_psi"
        export REIFY_COMPILE_GATE_MEM_PROC_PATH="$_mem"
        export REIFY_COMPILE_GATE_MAX_WAIT=2
        export REIFY_COMPILE_GATE_POLL=1
        export REIFY_CLOCK_HEARTBEAT_SECS=1
        timeout "$_bound" bash "$REPO_ROOT/scripts/verify.sh" compile-gate
    ) 2>"$G_ERR" || G_RC=$?
}

# run_g2_admit_on_drop_scenario <startup_delay_s> <mem_proc_path> <bound>
# The G2 "admit-on-drop" arrangement, made causal (task 5839).  Seeds a stuck
# avg10=99 PSI fixture, spawns an updater that clears it to avg10=10 ONLY once
# the gate has proven it observed pressure, optionally delays the gate's start
# by <startup_delay_s> to simulate load-induced startup latency, runs the gate,
# and reaps the updater.  Sets G_RC / G_ERR.  The updater's own deadline is
# <bound> + <startup_delay_s>, so it is guaranteed to outlive the gate's
# `timeout` bound however large the simulated latency gets.
#
# The old form used a FIXED `sleep 2` before clearing.  That raced a load-scaled
# deadline: under heavy load the gate's bash + verify.sh-preamble startup
# exceeded 2s, so its FIRST poll read an ALREADY-cleared fixture and
# cpu-admit.sh admitted immediately with _ca_waited=0 — rc=0 and NONE of
# @@REIFY_CLOCK_{STOP,HEARTBEAT,START}@@ (Section G0's T5a/T5b root-cause guard
# pins that behaviour directly).  Observed at task/5644 HEAD=3ae7db94f0, load
# avg 242.36 on 32 cores: 62/65, with exactly the three G2 marker asserts red
# and the neighbouring rc==0 assert green.
#
# Scaling the sleep with load_tolerance_factor would only WIDEN the window — the
# same whack-a-mole load_tolerance_lib.sh's own header exists to end.  The delay
# is a wall-clock guess about ANOTHER process's startup latency, so it can
# always be lost on a hot enough box; only a causal wait removes the race.
#
# Synchronising on @@REIFY_CLOCK_HEARTBEAT@@ (not STOP) is deliberate:
# lib_clock_stop.sh emits STOP from clock_enter_wait and only then stamps
# last_hb, so a HEARTBEAT can only ever follow a STOP on the same stream —
# observing it banks BOTH markers before the fixture is touched, leaving only
# START causally dependent on the clear.
run_g2_admit_on_drop_scenario() {
    local _startup_delay="$1" _mem="$2" _bound="$3"
    # Normalise the delay once: it feeds BOTH the updater's deadline arithmetic
    # and the sleep below, and a non-numeric value must degrade to "no delay"
    # rather than abort the suite inside $(( … )) under `set -e`.
    local _delay="${_startup_delay:-0}"
    case "$_delay" in ''|*[!0-9]*) _delay=0 ;; esac
    local _tmpdir
    _tmpdir="$(mktemp -d)"
    _TMPDIRS+=("$_tmpdir")
    local _psi="$_tmpdir/psi" _err="$_tmpdir/g2_err.txt"
    printf 'some avg10=99.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' \
        > "$_psi"
    # Pre-create so the updater's poll and the gate's capture are provably the
    # SAME file from the start — $G_ERR still holds the PREVIOUS section's
    # capture file at this point, and that file legitimately contains its own
    # HEARTBEAT marker (G1 asserts exactly that), so an updater polling $G_ERR
    # would match a stale marker and silently reinstate the race being fixed.
    : > "$_err"

    # The updater's deadline is the gate's bound PLUS the simulated startup
    # latency, because the updater's clock starts here while the gate's `timeout`
    # only starts after the sleep below.  Sharing one bound would silently shrink
    # the updater's headroom as _delay grows, and a caller passing a delay near
    # the bound would get an updater that gave up while the gate was still
    # holding — surfacing as an opaque rc=124 instead of the helper's own
    # diagnostic.  Offsetting makes the updater outlive the gate's bound by
    # construction, at ANY delay, so the invariant is enforced rather than
    # documented as a _delay << _bound precondition.
    local _updater_deadline=$(( _bound + _delay ))
    _clear_psi_fixture_on_marker "$_err" '@@REIFY_CLOCK_HEARTBEAT@@' \
        "$_updater_deadline" "$_psi" 10.00 &
    local _updater=$!

    # Simulated gate-startup latency (0 in production use).  It cannot affect
    # correctness: the updater cannot clear before the gate emits a heartbeat,
    # and the gate cannot emit one before it starts — so the arrangement holds
    # at ANY startup latency, which is the whole point of the fix.  Written as
    # an explicit `if` rather than `[ … ] && sleep …` so a zero delay can never
    # make this the function's non-zero-returning last statement under `set -e`.
    if [ "$_delay" -gt 0 ]; then
        sleep "$_delay"
    fi

    run_compile_gate_psi_capture "$_psi" "$_mem" "$_bound" "$_err"

    kill "$_updater" 2>/dev/null || true
    wait "$_updater" 2>/dev/null || true
}

# ===========================================================================
# Section G0: G2 harness/updater contracts (task 5839)
# ===========================================================================
# Pins the harness contracts Section G2's causal updater depends on (T3a-T3c),
# the root cause that forces the updater to be causal at all (T5a/T5b), and a
# late-start regression witness for the fix itself (T5c-T5f).  The whole section
# costs TWO gate spawns plus one real hold: T3a/T3b and T3c each drive an
# ALREADY-QUIET PSI fixture and admit on the first poll (~0.3s apiece), T5a/T5b
# re-read the T3a/T3b run rather than repeating it, and only the T5c-T5f witness
# holds — bounded by the same load-scaled deadline Section G2 uses.
#
# Why the explicit-capture-path contract is a CORRECTNESS requirement, not
# ergonomics: run_compile_gate_psi_capture assigns G_ERR INSIDE the call, but
# G2 must fork its updater BEFORE that call — at which point $G_ERR still holds
# the PREVIOUS section's capture file, which legitimately contains its own
# HEARTBEAT marker (G1 asserts exactly that).  An updater polling $G_ERR would
# match G1's stale marker, fire immediately, and silently reinstate the very
# race being fixed — a fix that LOOKS causal but is not.  Pre-creating the path
# and passing it in makes the updater and the gate provably agree on one file.
echo ""
echo "--- Section G0: G2 harness/updater contracts (task 5839) ---"

_G0_TMPDIR="$(mktemp -d)"
_TMPDIRS+=("$_G0_TMPDIR")
_G0_MEM_QUIET="$_G0_TMPDIR/mem-quiet"
printf 'some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' \
    > "$_G0_MEM_QUIET"
# Below the gate's threshold (85), so the gate admits on its FIRST poll.
_G0_PSI_QUIET="$_G0_TMPDIR/psi-quiet"
printf 'some avg10=10.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' \
    > "$_G0_PSI_QUIET"

# --- T3a/T3b: the optional 4th [err_path] argument is honoured ---
_G0_EXPLICIT="$_G0_TMPDIR/g0_explicit_err.txt"
: > "$_G0_EXPLICIT"

G_RC=0
G_ERR=""
run_compile_gate_psi_capture "$_G0_PSI_QUIET" "$_G0_MEM_QUIET" \
    "$(_load_scaled_deadline 30 120)" "$_G0_EXPLICIT"
# Saved before T3c overwrites G_RC — T5a's root-cause guard reads THIS run's
# exit code rather than paying for a third identical spawn (see T5a/T5b).
_G0_EXPLICIT_RC="$G_RC"

assert "T3a: explicit [err_path] is honoured (G_ERR is the caller's pre-created path, not a private mktemp)" \
    test "$G_ERR" = "$_G0_EXPLICIT"
assert "T3b: quiet fixture admits on the first poll (exit 0; got ${G_RC})" \
    test "$G_RC" -eq 0
assert "T3b: the caller's explicit capture file exists after the run" \
    test -f "$_G0_EXPLICIT"

# --- T3c: 3-arg back-compat — G1's untouched call site keeps a PRIVATE file ---
G_RC=0
G_ERR=""
run_compile_gate_psi_capture "$_G0_PSI_QUIET" "$_G0_MEM_QUIET" \
    "$(_load_scaled_deadline 30 120)"

assert "T3c: 3-arg form still assigns a capture path (G_ERR non-empty)" \
    test -n "$G_ERR"
assert "T3c: 3-arg form's capture file exists" \
    test -f "$G_ERR"
assert "T3c: 3-arg form's capture file is PRIVATE (not the explicit path from T3a)" \
    test "$G_ERR" != "$_G0_EXPLICIT"

# --- T5a/T5b: ROOT-CAUSE GUARD — the exact 5839 failure signature ---
# The load-independent proof of WHY the fix must be causal rather than a longer
# sleep, shaped like Section E's own "load-robustness root-cause guard" below.
# A gate whose FIRST poll reads a below-threshold fixture takes cpu-admit.sh's
# uncontended fast path with _ca_waited=0: clock_enter_wait (the sole STOP
# emitter) and clock_maybe_heartbeat are never reached, and clock_exit_wait
# emits START only when WAITED=1 — so it exits 0 having emitted NO clock marker
# at all.  The architect measured exactly this at base HEAD=c89bac9267 under
# G2's env (MAX_WAIT=2, POLL=1, CLOCK_HEARTBEAT_SECS=1): rc=0, zero markers,
# empty stderr.  That is precisely what a wall-clock updater which WINS the
# race hands to Section G2 — the rc==0 assert green, all three marker asserts
# red — i.e. the whole bug, in one pair of asserts.
#
# NO EXTRA SPAWN: this guard reads the T3a/T3b run — byte-identical fixtures,
# env and bound — rather than starting a third `verify.sh compile-gate` child.
# The rc comes from _G0_EXPLICIT_RC (saved before T3c clobbered G_RC) and the
# stderr from $_G0_EXPLICIT, which already holds exactly the text T5b greps.
# The load-independence argument is unchanged: cpu_admit reads only the injected
# PSI/mem fixtures, never a loadavg axis, so the observation is the same whoever
# made it.
assert "T5a: G0 root-cause: an already-cleared PSI fixture admits on the first poll (exit 0; got ${_G0_EXPLICIT_RC}) — same run as T3b" \
    test "$_G0_EXPLICIT_RC" -eq 0
assert "T5b: G0 root-cause: that admit emits NO clock marker at all (the 5839 failure signature)" \
    bash -c '! grep -qF "@@REIFY_CLOCK_" "$1"' _ "$_G0_EXPLICIT"

# --- T5c-T5f: LATE-START REGRESSION WITNESS ---
# Drives the G2 arrangement with the gate's start deliberately delayed, so the
# updater has every chance to clear the fixture first.  The delay is NOT a tuned
# threshold: it is strictly greater than the 2s the old fixed-sleep updater
# waited, and per T5b ANY gate start after that clear deterministically yields
# rc=0 with zero markers.  This scenario therefore fails 3 of its 4 asserts
# against the old arrangement and passes against the causal one — a real
# regression witness, not a timing coincidence.  Being a simulated startup
# latency rather than an anti-hang deadline it stays FIXED and un-load-scaled,
# matching the family's HOLD_S / C_HOLD_S convention (this file's header,
# the task-5144 Acceptance paragraph).
_G0_LATE_START_S=4

G_RC=0
G_ERR=""
# `|| G_RC=$?` covers BOTH states: with run_g2_admit_on_drop_scenario still
# undefined, bash's command-not-found 127 lands in G_RC — so T5c is genuinely
# RED rather than spuriously green on the pre-reset 0 — and `set -e` is
# neutralised so T5d-T5f still run instead of aborting the suite.  Once the
# helper exists it returns 0 and G_RC keeps the value the harness assigned.
run_g2_admit_on_drop_scenario "$_G0_LATE_START_S" "$_G0_MEM_QUIET" \
    "$(_load_scaled_deadline 30 120)" || G_RC=$?

assert "T5c: G0-late: admits once PSI drops despite a ${_G0_LATE_START_S}s-delayed gate start (exit 0; got ${G_RC})" \
    test "$G_RC" -eq 0
assert_marker "T5d: G0-late: G_ERR captured the CLOCK_STOP marker (reason=psi_pressure)" \
    "$G_ERR" '@@REIFY_CLOCK_STOP@@ reason=psi_pressure'
assert_marker "T5e: G0-late: G_ERR captured the CLOCK_HEARTBEAT marker" \
    "$G_ERR" '@@REIFY_CLOCK_HEARTBEAT@@'
assert_marker "T5f: G0-late: G_ERR captured the CLOCK_START marker (reason=psi_pressure)" \
    "$G_ERR" '@@REIFY_CLOCK_START@@ reason=psi_pressure'

# ===========================================================================
# Section G: compile-gate PSI hold + admit-on-drop (execution; task 4920)
# ===========================================================================
# Section E proves compile-gate is DISABLED in the hermetic harness (via
# apply_hermetic_env's REIFY_COMPILE_GATE_DISABLE=1). This section instead
# drives the REAL gate under an injected PSI fixture to prove admit mode is
# now IN clock-stop scope (task 4920): compile_gate() sets
# _ca_clock_reason=psi_pressure and no longer admits-on-timeout — it HOLDS
# until PSI drops, emitting @@REIFY_CLOCK_{STOP,HEARTBEAT,START}@@.
# G1 (hold): stuck avg10=99 fixture, `timeout` bound → rc==124 (killed while
#     still holding, well past the old MAX_WAIT=2s), stderr has STOP+HEARTBEAT,
#     never an admit/fairness-floor message (removed) nor START.
# G2 (admit-on-drop): same stuck start, a background updater clears the
#     fixture to a low avg10 once the gate's FIRST heartbeat proves it observed
#     the pressure (task 5839 — causal, never on wall-clock) → exit 0,
#     STOP+HEARTBEAT+START all present (balanced), no fairness message.
# RED today: compile_gate() sets no _ca_clock_reason → admits-on-timeout at
# MAX_WAIT=2s → the bounded `timeout` never fires, no STOP marker at all.
# ===========================================================================
echo ""
echo "--- Section G: compile-gate PSI hold + admit-on-drop (execution) ---"

_G_TMPDIR="$(mktemp -d)"
_TMPDIRS+=("$_G_TMPDIR")
G_MEM_QUIET="$_G_TMPDIR/mem-quiet"
printf 'some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' \
    > "$G_MEM_QUIET"

# G1: the hold — fixture stays stuck at avg10=99 for the whole bound.
G_PSI_1="$_G_TMPDIR/psi-g1"
printf 'some avg10=99.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' \
    > "$G_PSI_1"

G_RC=0
G_ERR=""
run_compile_gate_psi_capture "$G_PSI_1" "$G_MEM_QUIET" "$(_load_scaled_deadline 8 30)"

assert "G1: avg10=99 sustained → timeout kills it (rc==124; HELD past old MAX_WAIT=2s)" \
    test "$G_RC" -eq 124
assert_marker "G1: G_ERR captured the CLOCK_STOP marker (reason=psi_pressure)" \
    "$G_ERR" '@@REIFY_CLOCK_STOP@@ reason=psi_pressure'
assert_marker "G1: G_ERR captured the CLOCK_HEARTBEAT marker" \
    "$G_ERR" '@@REIFY_CLOCK_HEARTBEAT@@'
assert "G1: stderr does NOT match admit/fairness-floor message (removed — never admits-on-timeout)" \
    bash -c '! grep -qiE "admit|fairness|proceeding under load|sustained pressure" "$1"' _ "$G_ERR"
assert "G1: stderr does NOT contain the CLOCK_START marker (never admitted)" \
    bash -c '! grep -qF "@@REIFY_CLOCK_START@@" "$1"' _ "$G_ERR"

# G2: same stuck-fixture start; the updater clears it to avg10=10 only once the
# gate has PROVEN it observed pressure (task 5839 — the old fixed `sleep 2`
# raced the load-scaled deadline).  The hold therefore admits on the PSI drop,
# not on a timeout, at any gate-startup latency.
G_RC=0
G_ERR=""
run_g2_admit_on_drop_scenario 0 "$G_MEM_QUIET" "$(_load_scaled_deadline 30 120)"

assert "G2: admits once PSI drops (exit 0; got ${G_RC})" \
    test "$G_RC" -eq 0
assert_marker "G2: G_ERR captured the CLOCK_STOP marker (reason=psi_pressure)" \
    "$G_ERR" '@@REIFY_CLOCK_STOP@@ reason=psi_pressure'
assert_marker "G2: G_ERR captured the CLOCK_HEARTBEAT marker" \
    "$G_ERR" '@@REIFY_CLOCK_HEARTBEAT@@'
assert_marker "G2: G_ERR captured the CLOCK_START marker (reason=psi_pressure)" \
    "$G_ERR" '@@REIFY_CLOCK_START@@ reason=psi_pressure'
assert "G2: stderr does NOT match fairness-floor admit-on-timeout message" \
    bash -c '! grep -qiE "admit|fairness|proceeding under load|sustained pressure" "$1"' _ "$G_ERR"

# ===========================================================================
# Section I: clock-marker isolation regression guard (static source scan)
# ===========================================================================
# Statically scans every file of the e2e family (this file, each
# test_verify_semaphore_e2e_*.sh member and verify_semaphore_e2e_lib.sh) to
# ensure no raw `assert` description (echoed to stdout by test_helpers.sh
# assert()) embeds an orchestrator-consumed @@…@@ marker token.  A leaked token
# on the parent verify stream triggers dark_factory:1916's heartbeat-idle
# backstop (esc-4789-63 / feedback pattern).
# RED on unpatched code: matches the 4 leaky descriptions at F1/H before Step 2.
# GREEN after Step 2: assert_marker() lines start with `assert_` (not `assert `
# with space), grep-pattern args start with `grep`, so no assert description
# contains the @@-delimited token.
#
# The regex targets the full @@[A-Z_]+@@ family (not just @@REIFY_CLOCK) so the
# guard matches its own stated invariant: "no orchestrator-consumed marker in any
# assert description" — covering @@SEMAPHORE_ACQUIRE@@, @@SEMAPHORE_RELEASE@@,
# and any future marker families, not only the one that regressed.
#
# The marker-bearing asserts (F1's assert_marker calls, H's descriptions) live in
# test_verify_semaphore_e2e_slot.sh, so the scan covers the whole family, by a
# glob that picks up a future member with no list to update. It passes only when
# grep exits exactly 1 (every file read, nothing matched): an unexpanded glob or
# an unreadable file makes grep exit 2 and reds, where a bare `! grep` would pass.
echo ""
echo "--- Section I: clock-marker isolation regression guard (static source scan) ---"

SELF="${BASH_SOURCE[0]}"
_I_FAMILY=("$SELF" "$SCRIPT_DIR"/test_verify_semaphore_e2e_*.sh "$SCRIPT_DIR/verify_semaphore_e2e_lib.sh")
assert "Section I: no assert description in any e2e family file embeds an orchestrator-consumed marker token (@@...@@ family; parent-stream isolation, Sections A/F/H)" \
    bash -c 'grep -nE "^[[:space:]]*assert[[:space:]].*@@[A-Z_]+" "$@"; _rc=$?; [ "$_rc" -eq 1 ]' _ "${_I_FAMILY[@]}"

test_summary
