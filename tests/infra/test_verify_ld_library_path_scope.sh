#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_verify_ld_library_path_scope.sh — task 5730.
#
# Guards the SCOPE of the OCCT loader path that scripts/verify.sh apply_env()
# exports (esc-4581-87, task 5321).
#
# The hazard: /opt/reify-deps/lib is not an OCCT lib dir, it is a whole conda
# prefix. Alongside the ~153 libTK* it carries libcrypto.so.3, libcurl.so.4,
# libexpat.so.1, libz.so.1, libcairo.so.2, libEGL.so.1, libsqlite3.so.0, ... —
# hundreds of system sonames (477 measured 2026-07-28 by intersecting its
# .so-bearing filenames with /usr/lib/x86_64-linux-gnu; unversioned host state
# that drifts on every environment refresh, so treat that as a dated
# measurement, not an invariant). LD_LIBRARY_PATH is searched BEFORE DT_RUNPATH
# and before ld.so.cache, so a process-wide export hands every one of those
# libraries to EVERY subprocess of the gate. sqlite3 is merely the one that
# self-checks its header/source hash and aborts loudly; the rest fail silently.
#
# The fix this guards: apply_env() captures the pre-OCCT ambient loader path
# into REIFY_AMBIENT_LD_LIBRARY_PATH, and non-cargo ("tool") plan lines are
# emitted through add_tool(), which prefixes them with a scrub statement
# restoring that ambient. Rust/cargo plan lines keep the OCCT export untouched
# — the .cargo/config.toml `runner` and the DT_RUNPATH baked into every bin/test
# binary are the primary mechanisms there, so tool lines lose nothing.
#
# Oracle: verify.sh --print-plan (hermetic — never runs cargo/npm/tests), plus a
# read-only, host-gated `sqlite3 --version` probe for the behavioural half.
# Shape mirrors tests/infra/test_verify_failfast_order.sh and
# tests/infra/test_run_all_ambient_isolation.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"
[ -f "$SCRIPT_DIR/copy_list_preflight_lib.sh" ] || { echo "ERROR: copy_list_preflight_lib.sh not found at $SCRIPT_DIR/copy_list_preflight_lib.sh"; exit 1; }
source "$SCRIPT_DIR/copy_list_preflight_lib.sh"

echo "=== verify.sh LD_LIBRARY_PATH scope guard (task 5730) ==="

# Fork-free "haystack contains needle" predicate. A function (not a pipeline)
# so `assert` runs it in this shell with only a redirect, and so no
# pipe/subshell EINTR surface is introduced (esc-4574-42).
#
# The `not_contains` twin that stood here was removed with the two
# absent-substring ambient assertions it served (esc-5730-2): those are now
# equality/reconstruction assertions, and nothing else needed the negation.
contains() {
    case "$1" in
        *"$2"*) return 0 ;;
        *)      return 1 ;;
    esac
}

# The one convention for every fixture repository this file builds (Section F's
# branch fixture, Section I's ratchet repo): git with the ambient repository
# environment stripped, because a hook-exported GIT_INDEX_FILE outranks
# `git -C` (task 7106); and a commit that cannot reach a hook or a signing key.
_scrubbed_git() {
    env -u GIT_DIR -u GIT_WORK_TREE -u GIT_COMMON_DIR -u GIT_INDEX_FILE git "$@"
}

# _scrubbed_commit_all <repo> <message> — stages everything and commits it.
_scrubbed_commit_all() {
    _scrubbed_git -C "$1" add -A || return 1
    _scrubbed_git -C "$1" -c user.name=t -c user.email=t@invalid -c core.hooksPath=/dev/null \
        -c commit.gpgsign=false commit -q -m "$2"
}

# Host OCCT dirs named for the Section-B sqlite3 probe and Section F's label
# (the cargo-target class itself is pinned in Section G).
SNAP_OCCT_LIB="/snap/freecad/current/usr/lib"
DEPS_OCCT_LIB="/opt/reify-deps/lib"

# ---------------------------------------------------------------------------
# Capture: merge-role plan. DF_VERIFY_ROLE=merge selects the tier carrying the
# run_all.sh pool line; REIFY_NEXTEST_PROBE_RETRY_SLEEP=0 keeps the
# nextest-availability probe fast. env -u REIFY_INFRA_SUITE_ACTIVE is
# belt-and-braces for an in-pool capture (mirrors
# test_run_all_ambient_isolation.sh:153-155).
# ---------------------------------------------------------------------------
# AMBIENT PIN (esc-5730-2). The captured-ambient assertions in Section A are
# claims about WHEN apply_env() reads LD_LIBRARY_PATH, not about what the
# operator's loader path happens to hold. Pinning the child's ambient to a
# sentinel makes them a function of verify.sh alone: an in-pool run whose own
# ambient IS /opt/reify-deps/lib (a .cargo/run-with-occt.sh parent, a
# run-gui.sh dev shell, or a nested gate) no longer flips them red for
# behaving exactly as designed. The sentinel is a NON-EXISTENT directory, so
# the loader silently skips it — and --print-plan is hermetic, so nothing in
# this capture resolves a library through it. Section B already pins its own
# probes this way (LD_LIBRARY_PATH="" / =/opt/reify-deps/lib); Section A now
# matches, as does the sibling ambient-isolation family
# (tests/infra/run_all_ambient_isolation_lib.sh), which always SETS the
# ambient it reasons about rather than asserting on an inherited one.
LD_AMBIENT_SENTINEL="/nonexistent/reify-ld-ambient-sentinel-5730"

PLAN_DUMP=""
capture_print_plan PLAN_DUMP 3 \
    env -u REIFY_INFRA_SUITE_ACTIVE LD_LIBRARY_PATH="$LD_AMBIENT_SENTINEL" \
    DF_VERIFY_ROLE=merge REIFY_NEXTEST_PROBE_RETRY_SLEEP=0 \
    bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan || true

echo ""
echo "--- Section A: --print-plan environment block ---"

# Non-vacuity. verify.sh prints each ENV_LINES entry as "# <entry>", so the
# OCCT export appears as "# export LD_LIBRARY_PATH=". Asserting it FIRST means a
# plan-format change fails loudly here rather than silently emptying the
# extractions below.
assert "env block still carries the OCCT '# export LD_LIBRARY_PATH=' line (non-vacuity: a plan-format change must fail HERE, not silently empty the extractions below)" \
    plan_match "$PLAN_DUMP" '^# export LD_LIBRARY_PATH='

# Extract BOTH loader-path env lines, fork-free (no sed/awk/pipe/subshell).
# The two case patterns are disjoint: the ambient line's prefix diverges at
# "REIFY_", so "# export LD_LIBRARY_PATH=" cannot capture it.
AMBIENT_ENV_LINE=""
FINAL_ENV_LINE=""
while IFS= read -r _line; do
    case "$_line" in
        "# export REIFY_AMBIENT_LD_LIBRARY_PATH="*) AMBIENT_ENV_LINE="$_line" ;;
        "# export LD_LIBRARY_PATH="*)               FINAL_ENV_LINE="$_line" ;;
    esac
done <<< "$PLAN_DUMP"

AMBIENT_VAL="${AMBIENT_ENV_LINE#'# export REIFY_AMBIENT_LD_LIBRARY_PATH='}"
FINAL_VAL="${FINAL_ENV_LINE#'# export LD_LIBRARY_PATH='}"

assert "env block carries '# export REIFY_AMBIENT_LD_LIBRARY_PATH=' (apply_env() captures the pre-OCCT loader path as the single source of truth for restoring a clean one)" \
    test -n "$AMBIENT_ENV_LINE"

# (c) The capture must read LD_LIBRARY_PATH on ENTRY to apply_env(), BEFORE
# either OCCT prepend — otherwise every scrub built from it is a no-op.
# Asserted as EQUALITY against the pinned sentinel, NOT as "does not contain
# /opt/reify-deps/lib": the absent-substring form conflated "verify.sh added
# the OCCT path" with "the OCCT path was present at all", so it went red on a
# legitimately hostile ambient while verify.sh behaved exactly as designed
# (esc-5730-2). Equality is also STRICTLY STRONGER — it fails on a capture
# taken after the prepends (an OCCT dir would sit in front of the sentinel),
# on a capture hardcoded to "", and on any other mangling of the operator's
# path; the substring form caught none of the latter two. It is the ONLY form
# that actively tests apply_env()'s documented promise that a legitimate
# operator loader path is preserved verbatim.
assert "captured ambient is EXACTLY the pinned pre-OCCT loader path (capture must precede the OCCT prepends, else every scrub built from it is a no-op; got '$AMBIENT_VAL')" \
    test "$AMBIENT_VAL" = "$LD_AMBIENT_SENTINEL"

# (d) The other half of the same invariant: the process-wide export IS that
# captured value with only the cargo-target class's dirs prepended. The dirs
# come from the helper itself (scripts/lib_native_ld_path.sh), not from a
# re-derivation of its rule here: Section G pins which dirs the class picks,
# and this assert's subject is only the capture-then-prepend ordering. A host
# where the class yields no dir expects final == ambient, which is exactly
# why a bare "ambient != final" assertion cannot be used. The helper call is
# unpiped and its rc is asserted, so a broken helper fails here rather than
# silently emptying the expectation.
_class_rc=0
_class_dirs=$(bash -c 'set -euo pipefail; source "$1"; native_ld_path_dirs cargo-target' \
    _ "$REPO_ROOT/scripts/lib_native_ld_path.sh") || _class_rc=$?
assert "native_ld_path_dirs cargo-target exits 0 (the expectation below is built from it; rc $_class_rc)" \
    test "$_class_rc" -eq 0
_class_joined="${_class_dirs//$'\n'/:}"
_expect_final="${_class_joined:+$_class_joined:}$LD_AMBIENT_SENTINEL"
assert "post-prepend LD_LIBRARY_PATH == the cargo-target class dirs (lib_native_ld_path.sh) ++ captured ambient (so the captured value is the pre-OCCT path verbatim and the scrub restores it faithfully; expected '$_expect_final', got '$FINAL_VAL')" \
    test "$FINAL_VAL" = "$_expect_final"

# ---------------------------------------------------------------------------
# Section B: behavioural half — the original bite, host-gated.
#
# Dual-conditional by nature: it reproduces only where BOTH the conda
# libsqlite3 exists AND the resolved sqlite3 CLI links a DIFFERENT version. A
# dev shell with a matching (or differently-ordered) sqlite3 legitimately
# passes, so absence of either precondition is a SKIP, never a FAIL.
#
# The gate is computed STRUCTURALLY (compare the deps soname's version suffix
# against the CLI's own reported version) rather than by "run the hostile probe
# and skip if it succeeded" — the latter would be circular and would silently
# vacuify the assertion on exactly the hosts that matter.
#
# rc-masking hazard (found at revalidation): do NOT probe through a pipeline.
# `sqlite3 --version 2>&1 | head` yields *head's* rc, which is 0 even when
# sqlite3 aborts. Both probes below are unpiped command substitutions, and the
# hostile one asserts on rc AND on the message substring, so neither a future rc
# change nor a message rewording can quietly turn this green.
# ---------------------------------------------------------------------------
echo ""
echo "--- Section B: behavioural reproduction (host-gated) ---"

DEPS_SQLITE_SO="$DEPS_OCCT_LIB/libsqlite3.so.0"
_skip_reason=""

if [ ! -e "$DEPS_SQLITE_SO" ]; then
    _skip_reason="$DEPS_SQLITE_SO absent (no conda libsqlite3 to shadow with)"
elif ! command -v sqlite3 >/dev/null 2>&1; then
    _skip_reason="no sqlite3 CLI on PATH"
elif ! ldd "$(command -v sqlite3)" 2>/dev/null | grep -q 'libsqlite3\.so'; then
    # LINKAGE precondition. The version comparison below is necessary but NOT
    # sufficient: the shadowing hazard needs the resolved CLI to DYNAMICALLY
    # LINK libsqlite3.so at all. A statically-linked sqlite3 earlier on PATH —
    # e.g. Android SDK platform-tools, which ships one — reports a version that
    # differs from the deps soname (so the version gate opens) yet can never
    # load the conda lib, and the hostile-probe assertions below then fail on a
    # host that is behaving perfectly. That is the "differently-ordered
    # sqlite3" case this section's header already promises to SKIP; without
    # this check the promise was unimplemented and the skip never fired.
    _skip_reason="resolved sqlite3 ($(command -v sqlite3)) does not dynamically link libsqlite3.so — cannot be shadowed by the conda prefix (differently-ordered CLI on PATH)"
fi

SCRUBBED_OUT=""
SCRUBBED_RC=0
if [ -z "$_skip_reason" ]; then
    SCRUBBED_OUT="$(LD_LIBRARY_PATH="" sqlite3 --version 2>&1)" || SCRUBBED_RC=$?

    # Deps soname version: readlink libsqlite3.so.0 -> libsqlite3.so.3.53.1 -> 3.53.1
    _deps_target="$(readlink "$DEPS_SQLITE_SO" 2>/dev/null || true)"
    _deps_ver="${_deps_target#libsqlite3.so.}"
    # CLI version: first whitespace-delimited field of `sqlite3 --version`.
    _cli_ver="${SCRUBBED_OUT%% *}"

    if [ "$SCRUBBED_RC" -ne 0 ]; then
        _skip_reason="sqlite3 --version fails even with a scrubbed loader path (rc=$SCRUBBED_RC) — host sqlite3 is broken independently of this leak"
    elif [ -z "$_deps_ver" ] || [ "$_deps_ver" = "$_deps_target" ]; then
        _skip_reason="could not derive a version from $DEPS_SQLITE_SO (target='${_deps_target:-<none>}')"
    elif [ "$_deps_ver" = "$_cli_ver" ]; then
        _skip_reason="deps libsqlite3 ($_deps_ver) matches the CLI's own version ($_cli_ver) — no header/source mismatch is possible on this host"
    fi
fi

if [ -n "$_skip_reason" ]; then
    echo "  SKIP: behavioural reproduction — $_skip_reason"
else
    echo "  (host gate open: deps libsqlite3 $_deps_ver vs CLI sqlite3 $_cli_ver)"

    assert "scrubbed loader path: 'sqlite3 --version' succeeds (rc=0)" \
        test "$SCRUBBED_RC" -eq 0

    HOSTILE_OUT=""
    HOSTILE_RC=0
    HOSTILE_OUT="$(LD_LIBRARY_PATH=/opt/reify-deps/lib sqlite3 --version 2>&1)" || HOSTILE_RC=$?

    assert "hostile loader path (/opt/reify-deps/lib): 'sqlite3 --version' FAILS with non-zero rc — this is the esc-4581-87 / task-5321 bite, captured unpiped so no pipeline rc masks it" \
        test "$HOSTILE_RC" -ne 0

    assert "hostile loader path: failure is specifically 'SQLite header and source version mismatch' (asserted alongside rc so a message rewording cannot quietly turn this green)" \
        contains "$HOSTILE_OUT" 'header and source version mismatch'
fi

# ---------------------------------------------------------------------------
# Sections C/D: the STRUCTURAL guard.
#
# Scrubbing today's tool lines fixes today's bite; what can still regress is a
# NEW tool plan line added with plain add() instead of add_tool(), silently
# re-inheriting the conda prefix. That is what these sections lock down — per
# the task's design decision, this plan-oracle assertion (not a per-call-site
# `sqlite3` lint) is the structural guard.
#
# The scrub token is matched as a LITERAL substring, single-quoted here so
# `${REIFY_AMBIENT_LD_LIBRARY_PATH-}` stays a variable NAME. That is deliberate
# on both sides: verify.sh emits the name (not its value), so --print-plan
# remains a hermetic, host-independent oracle with no absolute host path baked
# into plan text, and the restore happens at EXECUTION time.
#
# Must stay byte-identical to verify.sh's own _LD_SCRUB. The `${VAR-}` default
# form is load-bearing there (a plan line pasted into a `set -u` shell would
# otherwise abort on an unbound variable), so it is pinned here too — this
# assertion is what catches the two drifting apart.
# ---------------------------------------------------------------------------
LD_SCRUB='export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; '

# Second capture: role=task, action=all, --include-infra. Reaches the plan lines
# the merge-role test capture does not carry — the backgrounded node lane, the
# cheap static lint-side infra checks, and the mixed gui-sidecar line.
PLAN_ALL=""
capture_print_plan PLAN_ALL 3 \
    env -u REIFY_INFRA_SUITE_ACTIVE REIFY_NEXTEST_PROBE_RETRY_SLEEP=0 \
    bash "$REPO_ROOT/scripts/verify.sh" all --scope all --include-infra --print-plan || true

# Third capture: action=typecheck reaches the bare `cargo check --workspace
# --tests` line, which no other action emits (clippy --all-targets is a strict
# superset, so verify.sh suppresses it whenever DO_LINT=1).
PLAN_TYPECHECK=""
capture_print_plan PLAN_TYPECHECK 3 \
    env -u REIFY_INFRA_SUITE_ACTIVE REIFY_NEXTEST_PROBE_RETRY_SLEEP=0 \
    bash "$REPO_ROOT/scripts/verify.sh" typecheck --scope all --print-plan || true

# count_plan_lines <dump> <needle> — sets _MATCH_COUNT / _MATCH_SCRUBBED over
# the dump's COMMAND lines (comments and blanks skipped). Fork-free, and
# main-shell (globals, no command substitution) so `assert` can read the result.
_MATCH_COUNT=0
_MATCH_SCRUBBED=0
count_plan_lines() {
    local dump="$1" needle="$2" _line
    _MATCH_COUNT=0
    _MATCH_SCRUBBED=0
    while IFS= read -r _line; do
        case "$_line" in
            '#'* | '') continue ;;
        esac
        case "$_line" in
            *"$needle"*)
                _MATCH_COUNT=$((_MATCH_COUNT + 1))
                case "$_line" in
                    *"$LD_SCRUB"*) _MATCH_SCRUBBED=$((_MATCH_SCRUBBED + 1)) ;;
                esac
                ;;
        esac
    done <<< "$dump"
}

# Both predicates require _MATCH_COUNT >= 1, so a plan-shape change that stops
# emitting a line can never turn its assertion into a silent vacuous PASS.
_all_scrubbed()  { [ "$_MATCH_COUNT" -ge 1 ] && [ "$_MATCH_SCRUBBED" -eq "$_MATCH_COUNT" ]; }
_none_scrubbed() { [ "$_MATCH_COUNT" -ge 1 ] && [ "$_MATCH_SCRUBBED" -eq 0 ]; }

# expect_scrubbed <dump> <needle> <label> — non-vacuity + all-scrubbed.
expect_scrubbed() {
    local dump="$1" needle="$2" label="$3"
    count_plan_lines "$dump" "$needle"
    assert "non-vacuity: >=1 plan line matches '$needle' ($label)" \
        test "$_MATCH_COUNT" -ge 1
    assert "TOOL line carries the LD_LIBRARY_PATH scrub: '$needle' ($label; $_MATCH_SCRUBBED/$_MATCH_COUNT)" \
        _all_scrubbed
}

# expect_unscrubbed <dump> <needle> <label> — non-vacuity + none-scrubbed.
expect_unscrubbed() {
    local dump="$1" needle="$2" label="$3"
    count_plan_lines "$dump" "$needle"
    assert "non-vacuity: >=1 plan line matches '$needle' ($label)" \
        test "$_MATCH_COUNT" -ge 1
    assert "CARGO line keeps the OCCT export (NOT scrubbed): '$needle' ($label; $_MATCH_SCRUBBED/$_MATCH_COUNT scrubbed)" \
        _none_scrubbed
}

echo ""
echo "--- Section C: every TOOL plan line carries the scrub ---"

# Cheap static infra checks — pure shell, no cargo. (merge-role test capture.)
expect_scrubbed "$PLAN_DUMP" 'check-infra-classification-manifest.sh' 'merge test'
expect_scrubbed "$PLAN_DUMP" 'harness_layout.py check-registration'   'merge test'
expect_scrubbed "$PLAN_DUMP" 'check-manifold-deps.sh'                 'merge test'
expect_scrubbed "$PLAN_DUMP" 'tree-sitter-generate.sh'                'merge test'

# Node lane, sequential form (action=test => DO_LINT=0, so the three npm
# commands are emitted as separate plan lines rather than backgrounded).
expect_scrubbed "$PLAN_DUMP" "npm run typecheck && ../scripts/gui-vitest-run.sh"          'merge test / gui'
expect_scrubbed "$PLAN_DUMP" 'gui/sidecar/package-lock.json'          'merge test / sidecar'
expect_scrubbed "$PLAN_DUMP" 'tree-sitter-reify/package-lock.json'    'merge test / tree-sitter'

# The wholesale infra pool — the line both known bites were reached through.
expect_scrubbed "$PLAN_DUMP" 'bash tests/infra/run_all.sh'            'merge test / infra pool'

# Placement, asserted directly rather than only via the coupled ledger guard.
# The scrub must be a leading STATEMENT at the HEAD of the line, before the
# `if`. tests/infra/test_run_all_ambient_isolation.sh derives the live
# injected-var set from this line with a `then`-anchored KEY=VALUE regex and
# cross-checks SET EQUALITY against tests/infra/run-all-ambient-vars.manifest;
# a token placed after `then` would enter that window and unbalance the ledger.
RUN_ALL_LINE=""
while IFS= read -r _line; do
    case "$_line" in
        '#'* | '') continue ;;
        *"bash tests/infra/run_all.sh"*) RUN_ALL_LINE="$_line" ;;
    esac
done <<< "$PLAN_DUMP"
assert "run_all.sh line: scrub sits at the HEAD of the line, before the 'if' (keeps it OUT of test_run_all_ambient_isolation.sh's 'then'-anchored KEY=VALUE window, so the run-all-ambient-vars.manifest set-equality ledger stays balanced)" \
    test "${RUN_ALL_LINE:0:${#LD_SCRUB}}" = "$LD_SCRUB"

# Lint-side lines, reached only by the role=task --include-infra capture.
# The backgrounded node lane is the ONE line where the scrub is NOT at the head:
# that line is eval'd in the executor's MAIN shell, so a head-of-line export
# would leak into every subsequent plan line. It goes inside the `{ ... ; } &`
# braces (a background subshell) instead — a substring match covers both forms.
expect_scrubbed "$PLAN_ALL" '& _VERIFY_NODE_BG_PID='                  'all+infra / node lane (bg)'
expect_scrubbed "$PLAN_ALL" 'tests/sync_comments_test.sh'             'all+infra'
expect_scrubbed "$PLAN_ALL" 'test_pm_standardization.sh'              'all+infra'
expect_scrubbed "$PLAN_ALL" 'check_event_inventory.sh'                'all+infra'
expect_scrubbed "$PLAN_ALL" 'check-nan-safe-ordering.sh'              'all+infra'

# The selective per-artifact infra loops are emitted only under --scope
# branch/staged with a changed verify-pipeline artifact, which no --scope all
# capture here reaches: tests/infra/test_verify_plan_structure.py's
# TestSelectiveInfraSteps plans a branch fixture and asserts each selected leaf
# is its own scrubbed TOOL step.

echo ""
echo "--- Section D: CARGO plan lines keep the OCCT export ---"

# OCCT scope discipline, the other half of the invariant. cargo lines MUST keep
# the process-wide LD_LIBRARY_PATH: scrubbing them would strip the OCCT search
# dir from the Rust path this task deliberately leaves byte-identical. These
# assertions catch a future blanket application of add_tool().
expect_unscrubbed "$PLAN_TYPECHECK" 'cargo check --workspace --tests'      'typecheck'
expect_unscrubbed "$PLAN_ALL"       'cargo clippy --workspace'             'all+infra'
expect_unscrubbed "$PLAN_ALL"       'cargo nextest run'                    'all+infra'
expect_unscrubbed "$PLAN_DUMP"      'cargo nextest run'                    'merge test'
expect_unscrubbed "$PLAN_DUMP"      'cargo build --release -p reify-audit' 'merge test'
expect_unscrubbed "$PLAN_DUMP"      'cargo build --release -p reify-cli'   'merge test'

# UNTOUCHED BY DESIGN — do not "fix" this apparent gap.
# The gui-feature lines are MIXED: each runs a shell script AND cargo
# (`if test -f gui/src-tauri/Cargo.toml; then ./scripts/ensure-gui-sidecar-placeholder.sh
# && ... cargo ...; fi`). The rule is conservative: ANY line that reaches cargo
# keeps the export, because losing the OCCT search dir on a Rust line is a hard
# link/load failure across the whole gate, whereas an unscrubbed shell helper is
# at worst the status quo ante.
#
# Needled on the CARGO half, not on 'ensure-gui-sidecar-placeholder.sh': task
# 5076 added a second line running that same helper (the gui-feature TEST pass,
# alongside the long-standing gui-feature lint pass, a clippy pass since task
# 6964), so the bare helper name now matches TWO plan lines. _none_scrubbed still passed, but
# the needle no longer isolated the line this comment describes, and a future
# scrub of either would surface as a baffling 1/2 failure.
expect_unscrubbed "$PLAN_ALL" 'cargo clippy -p reify-gui --features gui' \
    'all+infra / MIXED shell+cargo gui-feature clippy pass, untouched by design'
# Since task 12926 the gui-feature pass is a build, a listing and a run, each a CARGO line
# reading its own files under target/reify-verify/debug+gui/. Since task 12928 the pass's
# describe-open TOOL line names the same cargo-metadata.json, so each CARGO line has a needle
# of its own that the describe lines cannot match.
expect_unscrubbed "$PLAN_ALL" 'debug+gui/cargo-metadata.json -- -p reify-gui' \
    'all+infra / MIXED shell+cargo gui-feature test pass build (tasks 5076, 12926), untouched by design'
expect_unscrubbed "$PLAN_ALL" 'cargo nextest list --binaries-metadata target/reify-verify/debug+gui/' \
    'all+infra / MIXED shell+cargo gui-feature test pass listing (tasks 5076, 12926), untouched by design'
expect_unscrubbed "$PLAN_ALL" 'cargo nextest run --binaries-metadata target/reify-verify/debug+gui/' \
    'all+infra / MIXED shell+cargo gui-feature test pass run (tasks 5076, 12926), untouched by design'
# The describe steps around every pass's build (task 12928) are TOOL lines, the gui pass's included.
expect_scrubbed "$PLAN_ALL" 'describe-test-programs.py begin' 'all+infra / describe begin'
expect_scrubbed "$PLAN_ALL" 'describe-test-programs.py open'  'all+infra / describe open'
expect_scrubbed "$PLAN_ALL" 'describe-test-programs.py open --begin target/reify-verify/debug+gui/' \
    'all+infra / gui-feature describe open'

# The needles above can only catch plan lines they know by name. The
# exhaustive half is tests/infra/test_verify_plan_structure.py's
# TestStepKindDecidesTheScrub: every step of verify.py's JSON plan, for every
# role and action, carries the scrub exactly when its kind is TOOL, and its kind
# is cargo exactly when its typed command reaches cargo.

# ---------------------------------------------------------------------------
# Section F: verify.sh's OWN main-shell subprocesses run on the AMBIENT loader
# path (task 6392).
#
# Sections A-D are entirely about PLAN LINES. They say nothing about what
# verify.sh forks for ITSELF while deciding scope and building the plan — the
# `git -C "$REPO_ROOT" diff` scope calls, gen-nextest-config.sh, the count-only
# run_all.sh subset probe, the nextest-availability probe, and the
# grep/sed/cut/cat/ls/dirname tail inside command substitutions. Task 5730
# exported the OCCT path process-wide from apply_env(), so all of those
# inherited the conda prefix.
#
# 6392 moved WHEN that export happened, not what it covered. Since the cutover
# (S18 ζ, task 9112) verify.sh execs verify.py, which never exports the path
# into its own environment: the plan carries it to the steps that need it.
# ---------------------------------------------------------------------------
echo ""
echo "--- Section F: verify.sh's own subprocesses run on the ambient loader path ---"

# BEHAVIOURAL. A PATH shim of recording wrappers. Each appends one record to a
# log (format: at the wrapper heredoc below), then execs the REAL binary
# through $SHIM_DIR/real/<tool> — a symlink resolved HERE, before the shim dir
# joins PATH, so the exec can never recurse into the wrapper. `bash` and `env`
# are deliberately NOT shimmed: the probe is invoked through both, and the real
# PATH stays BEHIND the shim dir because apply_env() sources $HOME/.cargo/env
# (prior art: the symlink-farm recipe of the former nextest_absent_lib.sh,
# task 5602, removed by #11182).
SHIM_DIR="$(mktemp -d "${TMPDIR:-/tmp}/reify-ld-shim-6392.XXXXXX")"
# The ONE exit trap for the whole file; Section G's NLP_FIX joins it once made.
trap 'rm -rf "$SHIM_DIR" ${NLP_FIX:+"$NLP_FIX"}' EXIT INT TERM HUP
SHIM_LOG="$SHIM_DIR/records.tsv"
mkdir -p "$SHIM_DIR/bin" "$SHIM_DIR/real"
: > "$SHIM_LOG"

# One wrapper body for all of them, dispatching on $0's basename — a symlinked
# script's $0 is the path as INVOKED, never resolved. It lives outside
# $SHIM_DIR/bin so PATH lookup cannot reach it directly. Each record is
# "<tool><US><inherited LD_LIBRARY_PATH><US><argv>", argv newlines flattened so
# one fork stays one record. The separator is US (0x1f), not a tab: tab is IFS
# whitespace, so `read` would collapse the empty field of a forked process whose
# inherited loader path is "" and misparse its argv as the loader path.
cat > "$SHIM_DIR/wrapper" <<EOF
#!/usr/bin/env bash
_t="\${0##*/}"
printf '%s\x1f%s\x1f%s\n' "\$_t" "\${LD_LIBRARY_PATH-<UNSET>}" "\${*//\$'\n'/ }" >> '$SHIM_LOG'
exec '$SHIM_DIR/real'/"\$_t" "\$@"
EOF
chmod +x "$SHIM_DIR/wrapper"

for _tool in git grep sed cut dirname cat ls python3; do
    _real="$(command -v "$_tool" 2>/dev/null || true)"
    [ -n "$_real" ] || continue
    ln -s "$_real"            "$SHIM_DIR/real/$_tool"
    ln -s "$SHIM_DIR/wrapper" "$SHIM_DIR/bin/$_tool"
done

# build_shim_branch_fixture <dir> — a verify sandbox committed as `main`, plus a
# `task-branch` whose fixed diff adds one crate source and one prd-gate fixture.
# --scope branch diffs the branch against main, so that diff, not the checkout
# this suite runs in, decides which planner seams fork: the crate path seeds the
# crate-seeded OCCT declared-set read, the fixture path reaches the
# fixture-coupling `git grep`. Every command is chained, because the caller
# invokes this in an `||` context where `set -e` is suspended.
build_shim_branch_fixture() {
    local dir="$1"
    copy_verify_sandbox "$dir" || return 1
    _scrubbed_git init -q "$dir" || return 1
    _scrubbed_commit_all "$dir" "base" || return 1
    _scrubbed_git -C "$dir" branch -M main || return 1
    _scrubbed_git -C "$dir" checkout -q -b task-branch || return 1
    mkdir -p "$dir/crates/reify-core/src" "$dir/tests/prd-gate/fixtures" || return 1
    printf '// ld shim probe\n' > "$dir/crates/reify-core/src/lib.rs" || return 1
    printf 'x\n' > "$dir/tests/prd-gate/fixtures/ld_shim_probe.ri" || return 1
    _scrubbed_commit_all "$dir" "task changes" || return 1
}

# Built BEFORE the shim dir joins PATH (below), so no setup git call is recorded,
# and under $SHIM_DIR so the file's one exit trap removes it. A build failure is
# an assert, never an exit: the seam asserts then fail on the empty log and
# Sections G onward still run.
_SHIM_REPO="$SHIM_DIR/repo"
_SHIM_FIXTURE_RC=0
build_shim_branch_fixture "$_SHIM_REPO" || _SHIM_FIXTURE_RC=$?
assert "Section F fixture: copy_verify_sandbox built a branch fixture (main + task-branch; rc $_SHIM_FIXTURE_RC)" \
    test "$_SHIM_FIXTURE_RC" -eq 0

# Same ambient pin and invocation envelope as the Section A capture. The pin and
# the fixture's fixed diff together make these assertions a function of
# verify.sh alone (esc-5730-2): the diff is chosen to reach the crate-seeded
# OCCT set and the prd-gate fixture coupling on every branch.
# DF_VERIFY_ROLE=task is load-bearing: merge/background force --scope all
# (scripts/reify_verify/scope.py::resolve_scope), skipping the very
# scope-decision git calls this probe exists to observe.
_SHIM_PLAN="$SHIM_DIR/plan.out"
_SHIM_RC=0
PATH="$SHIM_DIR/bin:$PATH" env -u REIFY_INFRA_SUITE_ACTIVE LD_LIBRARY_PATH="$LD_AMBIENT_SENTINEL" \
    DF_VERIFY_ROLE=task REIFY_NEXTEST_PROBE_RETRY_SLEEP=0 \
    bash "$_SHIM_REPO/scripts/verify.sh" test --scope branch --print-plan >"$_SHIM_PLAN" 2>/dev/null || _SHIM_RC=$?

# Fork-free tally (a redirect, not a pipe — esc-4574-42 house style), with a
# bounded sample of offenders kept for the failure message and one flag per
# planner seam the probe must observe.
_SHIM_TOTAL=0
_SHIM_HOSTILE=0
_SHIM_SAMPLE=""
_SEAM_SCOPE_DIFF=0
_SEAM_OCCT_SET=0
_SEAM_FIXTURE_COUPLING=0
_SEAM_RELEASE_SET=0
while IFS=$'\x1f' read -r _tool _val _argv; do
    _SHIM_TOTAL=$((_SHIM_TOTAL + 1))
    case "$_tool:$_argv" in
        git:*" diff "*)                             _SEAM_SCOPE_DIFF=1 ;;&
        git:*" grep "*)                             _SEAM_FIXTURE_COUPLING=1 ;;&
        grep:*occt-touching-crates.txt*)            _SEAM_OCCT_SET=1 ;;&
        python3:*scope-members*release_sensitive*)  _SEAM_RELEASE_SET=1 ;;&
    esac
    [ "$_val" = "$LD_AMBIENT_SENTINEL" ] && continue
    _SHIM_HOSTILE=$((_SHIM_HOSTILE + 1))
    if [ "$_SHIM_HOSTILE" -le 6 ]; then
        _SHIM_SAMPLE="$_SHIM_SAMPLE
    $_tool=$_val"
    fi
done < "$SHIM_LOG"

# Non-vacuity FIRST: a broken shim or a scope degradation must fail HERE rather
# than pass an empty enumeration. A printed plan proves the probe got through
# plan construction; one flag per planner seam proves the shim saw that phase's
# forks, so a seam that stops forking fails by name.
_SHIM_COMMANDS=0
while IFS= read -r _line; do
    case "$_line" in "# --- commands"*) _SHIM_COMMANDS=1 ;; esac
done < "$_SHIM_PLAN"
assert "non-vacuity: the probe printed a plan — exit 0 and a commands section (rc $_SHIM_RC)" \
    test "$_SHIM_RC" -eq 0 -a "$_SHIM_COMMANDS" -eq 1
assert "non-vacuity: the shim saw the scope decision's 'git diff' (scripts/reify_verify/scope.py)" \
    test "$_SEAM_SCOPE_DIFF" -eq 1
assert "non-vacuity: the shim saw the OCCT declared-set read of occt-touching-crates.txt (scripts/occt-scope-lib.sh::occt_declared_set)" \
    test "$_SEAM_OCCT_SET" -eq 1
assert "non-vacuity: the shim saw the fixture-coupling 'git grep' (scripts/reify_verify/scope.py::_rust_coupled)" \
    test "$_SEAM_FIXTURE_COUPLING" -eq 1
assert "non-vacuity: the shim saw the release declared-set read (scripts/release-scope-lib.sh::release_declared_set)" \
    test "$_SEAM_RELEASE_SET" -eq 1

# THE INVARIANT. Equality against the pinned sentinel, not absence of
# $DEPS_OCCT_LIB: the absent-substring form is trivially true on an OCCT-less
# host, and equality additionally catches a hardcoded "", a partial scrub, and
# any other mangling of the operator's loader path (the discipline Section A
# adopted after esc-5730-2).
assert "every subprocess verify.sh forks during scope decision and plan construction inherits EXACTLY the ambient loader path — none carries $DEPS_OCCT_LIB or $SNAP_OCCT_LIB ($_SHIM_HOSTILE/$_SHIM_TOTAL hostile):$_SHIM_SAMPLE" \
    test "$_SHIM_HOSTILE" -eq 0

# The probe above runs under --print-plan, which exits before any step runs.
# What the steps themselves run under is tests/infra/test_verify_plan_structure.py's
# TestStepEnvironment: on the executor's stub farm, cargo steps see exactly the
# LD_LIBRARY_PATH the plan advertises and TOOL steps' programs the ambient one.

# ---------------------------------------------------------------------------
# Section G: the shared loader-path helper scripts/lib_native_ld_path.sh
# (task 8654).
#
# The helper decides, per consumer class, which native-dep dirs a process puts
# on LD_LIBRARY_PATH. Its THREE roots are read at CALL time from
# REIFY_NATIVE_LD_SNAP_DIR / REIFY_NATIVE_LD_DEPS_DIR /
# REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS, so every case points them at fixture dirs
# and asserts by EQUALITY, whatever this host installs (G12 and G13 alone read
# the real system dirs, on purpose).
# Each case runs in a `set -euo pipefail` child because the launchers that
# source the lib run under those options: an absent-dir path returning
# non-zero would abort them.
# ---------------------------------------------------------------------------
echo ""
echo "--- Section G: the loader-path helper scripts/lib_native_ld_path.sh ---"

LIB_NATIVE_LD_PATH="$REPO_ROOT/scripts/lib_native_ld_path.sh"
NLP_FIX="$(mktemp -d "${TMPDIR:-/tmp}/reify-native-ld-8654.XXXXXX")"
NLP_SNAP="$NLP_FIX/snap"
NLP_DEPS_TK="$NLP_FIX/deps-tk"
NLP_DEPS_EMPTY="$NLP_FIX/deps-empty"
NLP_ABSENT="$NLP_FIX/absent"
# Fake system OCCT lib dirs: none at all, one laid out as apt lays it out (the
# dev link libTKernel.so beside the runtime soname), and the runtime soname
# alone (no dev link).
NLP_SYSTEM_BARE="$NLP_FIX/system-bare"
NLP_SYSTEM_OCCT="$NLP_FIX/system-occt"
NLP_SYSTEM_RUNTIME_ONLY="$NLP_FIX/system-runtime-only"
mkdir -p "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_DEPS_EMPTY" \
    "$NLP_SYSTEM_BARE" "$NLP_SYSTEM_OCCT" "$NLP_SYSTEM_RUNTIME_ONLY"
: > "$NLP_DEPS_TK/libTKernel.so.7.9"
: > "$NLP_SYSTEM_OCCT/libTKernel.so.7.8"
ln -s libTKernel.so.7.8 "$NLP_SYSTEM_OCCT/libTKernel.so"
: > "$NLP_SYSTEM_RUNTIME_ONLY/libTKernel.so.7.8"

# The marker _nlp_exec_sys takes for "run with this variable unset", and the
# value a child prints when LD_LIBRARY_PATH is still unset (exported to every
# child).
NLP_UNSET="<UNSET>"

NLP_CHILD_CALL='set -euo pipefail; source "$1"; shift; "$@"'
NLP_CHILD_PREPEND='set -euo pipefail; source "$1"; native_ld_path_prepend "$2"; printf "%s" "${LD_LIBRARY_PATH-$NLP_UNSET}"'
NLP_PRINT_LD='printf "%s" "${LD_LIBRARY_PATH-$NLP_UNSET}"'

# _nlp_exec_sys <system-dirs | $NLP_UNSET> <snap-root> <deps-root>
#               <inherited LD_LIBRARY_PATH | $NLP_UNSET> <cmd...>
# Runs cmd unpiped under exactly those roots and that inherited loader path,
# leaving _NLP_OUT / _NLP_ERR / _NLP_RC in this shell (main-shell globals, as
# count_plan_lines does). $NLP_UNSET as <system-dirs> leaves
# REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS unset, so the helper reads its default.
_NLP_OUT=""
_NLP_ERR=""
_NLP_RC=0
_nlp_exec_sys() {
    local system="$1" snap="$2" deps="$3" inherited="$4"
    shift 4
    # env's -u options must precede its assignments: it stops at the first
    # NAME=VALUE and treats a later -u as the command.
    local -a unsets=()
    local -a assigns=(NLP_UNSET="$NLP_UNSET"
        REIFY_NATIVE_LD_SNAP_DIR="$snap" REIFY_NATIVE_LD_DEPS_DIR="$deps")
    if [ "$inherited" = "$NLP_UNSET" ]; then
        unsets+=(-u LD_LIBRARY_PATH)
    else
        assigns+=(LD_LIBRARY_PATH="$inherited")
    fi
    if [ "$system" = "$NLP_UNSET" ]; then
        unsets+=(-u REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS)
    else
        assigns+=(REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS="$system")
    fi
    _NLP_RC=0
    _NLP_OUT="$(env ${unsets[@]+"${unsets[@]}"} "${assigns[@]}" \
        "$@" 2>"$NLP_FIX/stderr")" || _NLP_RC=$?
    _NLP_ERR="$(<"$NLP_FIX/stderr")"
}

# _nlp_exec <snap-root> <deps-root> <inherited> <cmd...>
# _nlp_exec_sys on a fake host with no system OCCT (an empty system dir).
_nlp_exec() { _nlp_exec_sys "$NLP_SYSTEM_BARE" "$@"; }

# _nlp_run_sys <system-dirs | $NLP_UNSET> <snap-root> <deps-root> <inherited>
#              <child-script> <args...>
# _nlp_exec_sys of a bash child that has sourced the helper.
_nlp_run_sys() {
    local system="$1" snap="$2" deps="$3" inherited="$4" script="$5"
    shift 5
    _nlp_exec_sys "$system" "$snap" "$deps" "$inherited" \
        bash -c "$script" _ "$LIB_NATIVE_LD_PATH" "$@"
}

# _nlp_run <snap-root> <deps-root> <inherited> <child-script> <args...>
# _nlp_run_sys on a fake host with no system OCCT (an empty system dir).
_nlp_run() { _nlp_run_sys "$NLP_SYSTEM_BARE" "$@"; }

# One-line rendering of a captured multi-line value for an assert label.
_nlp_show() { printf '%s' "${1//$'\n'/\\n}"; }

_nlp_got() { [ "$_NLP_RC" -eq 0 ] && [ "$_NLP_OUT" = "$1" ]; }

_nlp_rejected_bogus() {
    [ "$_NLP_RC" -ne 0 ] && [ -z "$_NLP_OUT" ] \
        && contains "$_NLP_ERR" "bogus" \
        && contains "$_NLP_ERR" "cargo-target" \
        && contains "$_NLP_ERR" "workspace-bin"
}

# G1/G2: both roots present.
_nlp_run "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
assert "G1: cargo-target lists the deps dir, then the snap dir, in loader search order (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got "$NLP_DEPS_TK"$'\n'"$NLP_SNAP"
_nlp_run "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs workspace-bin
assert "G2: workspace-bin lists the snap dir only — never the deps prefix, even when it holds libTKernel (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got "$NLP_SNAP"

# G3: snap absent.
_nlp_run "$NLP_ABSENT" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
assert "G3: cargo-target with no snap dir lists the deps dir alone (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got "$NLP_DEPS_TK"
_nlp_run "$NLP_ABSENT" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs workspace-bin
assert "G3: workspace-bin with no snap dir lists nothing and returns 0 under set -e (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got ""

# G4: the deps dir exists but holds no libTKernel.so*.
_nlp_run "$NLP_ABSENT" "$NLP_DEPS_EMPTY" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
assert "G4: cargo-target skips a deps dir with no libTKernel.so* — the library, not the dir, gates it (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got ""

# G5: an unknown class is refused loudly.
_nlp_run "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs bogus
assert "G5: an unknown class fails with empty stdout and a stderr line naming it and both valid classes (rc $_NLP_RC, stdout '$(_nlp_show "$_NLP_OUT")', stderr '$(_nlp_show "$_NLP_ERR")')" \
    _nlp_rejected_bogus

# G6: the prepend wrapper puts the class block ahead of the inherited value.
_nlp_run "$NLP_SNAP" "$NLP_DEPS_TK" "$LD_AMBIENT_SENTINEL" "$NLP_CHILD_PREPEND" cargo-target
assert "G6: prepend cargo-target yields <deps>:<snap>:<inherited> (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$NLP_DEPS_TK:$NLP_SNAP:$LD_AMBIENT_SENTINEL"
_nlp_run "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_PREPEND" cargo-target
assert "G6: prepend cargo-target onto an unset LD_LIBRARY_PATH yields <deps>:<snap> with no trailing colon (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$NLP_DEPS_TK:$NLP_SNAP"

# G7: nothing to prepend leaves LD_LIBRARY_PATH exactly as it was.
_nlp_run "$NLP_ABSENT" "$NLP_ABSENT" "$NLP_UNSET" "$NLP_CHILD_PREPEND" cargo-target
assert "G7: prepend with both roots absent leaves an unset LD_LIBRARY_PATH unset — no export of an empty value (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$NLP_UNSET"
_nlp_run "$NLP_ABSENT" "$NLP_ABSENT" "$LD_AMBIENT_SENTINEL" "$NLP_CHILD_PREPEND" cargo-target
assert "G7: prepend with both roots absent leaves an inherited LD_LIBRARY_PATH verbatim (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$LD_AMBIENT_SENTINEL"

# G8: the leads predicate (a launcher's fixed-point test) matches the class's
# dirs in order, each as a whole colon-delimited component.
NLP_CHILD_LEADS='set -euo pipefail; source "$1"; if native_ld_path_leads "$2" "$3"; then printf yes; else printf no; fi'
# _nlp_leads_is <snap-root> <class> <value> <yes|no>
_nlp_leads_is() {
    _nlp_run "$1" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_LEADS" "$2" "$3"
    _nlp_got "$4"
}
assert "G8: cargo-target leads '<deps>:<snap>:<rest>'" \
    _nlp_leads_is "$NLP_SNAP" cargo-target "$NLP_DEPS_TK:$NLP_SNAP:/usr/lib" yes
assert "G8: cargo-target leads exactly '<deps>:<snap>'" \
    _nlp_leads_is "$NLP_SNAP" cargo-target "$NLP_DEPS_TK:$NLP_SNAP" yes
assert "G8: cargo-target does not lead '<snap>:<deps>' — order matters" \
    _nlp_leads_is "$NLP_SNAP" cargo-target "$NLP_SNAP:$NLP_DEPS_TK" no
assert "G8: cargo-target does not lead '<deps>:<snap>-old' — a sibling dir is not the snap dir" \
    _nlp_leads_is "$NLP_SNAP" cargo-target "$NLP_DEPS_TK:$NLP_SNAP-old" no
assert "G8: a class with no dirs leads every value, even an empty one" \
    _nlp_leads_is "$NLP_ABSENT" workspace-bin "" yes

# G9-G12: the snap dir fills a gap, never overrides (task 11727, defect
# followup:8638:laptop-snap-occt-ldpath). Build-time discovery links the first
# occt lib candidate holding libTKernel.so, so on a host with a system OCCT the
# snap was never the link target, and LD_LIBRARY_PATH outranks RUNPATH and
# ld.so.cache: putting the snap there swaps in a foreign OCCT build.
_nlp_run_sys "$NLP_SYSTEM_OCCT" "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
assert "G9 (followup:8638:laptop-snap-occt-ldpath): with a system dir holding libTKernel.so, cargo-target lists the deps dir alone — the snap never overrides a system OCCT (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got "$NLP_DEPS_TK"
_nlp_run_sys "$NLP_SYSTEM_OCCT" "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs workspace-bin
assert "G9 (followup:8638:laptop-snap-occt-ldpath): with a system dir holding libTKernel.so, workspace-bin lists nothing and returns 0 under set -e (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got ""
_nlp_run_sys "$NLP_SYSTEM_OCCT" "$NLP_SNAP" "$NLP_DEPS_TK" "$LD_AMBIENT_SENTINEL" "$NLP_CHILD_PREPEND" cargo-target
assert "G9 (followup:8638:laptop-snap-occt-ldpath): with a system dir holding libTKernel.so, prepend cargo-target yields <deps>:<inherited> (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$NLP_DEPS_TK:$LD_AMBIENT_SENTINEL"

# G10: every listed system dir counts, not only the first.
_nlp_run_sys "$NLP_SYSTEM_BARE:$NLP_SYSTEM_OCCT" "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
assert "G10: a system list '<no OCCT>:<OCCT>' withholds the snap — the SECOND entry holding libTKernel.so counts (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got "$NLP_DEPS_TK"

# G11: only the exact build-time sentinel counts, mirroring reify_build_utils:
# a host whose system dir has the runtime soname but no dev link links the
# snap, so the snap must be on the path there.
_nlp_run_sys "$NLP_SYSTEM_RUNTIME_ONLY" "$NLP_SNAP" "$NLP_DEPS_TK" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
assert "G11: a system dir holding only libTKernel.so.7.8 (no libTKernel.so dev link) does not count — cargo-target still lists <deps> then <snap> (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got "$NLP_DEPS_TK"$'\n'"$NLP_SNAP"

# G12: host-agreement drift guard. The helper's default system dirs and its
# sentinel are a copy of native-deps.toml's occt row (the helper stays
# table-free because the cargo runner sources it per test process). With the
# knob at its default, the helper must take a fixture snap exactly when the
# table's non-snap occt lib candidates hold no sentinel on THIS host. The table
# is read once through the reader check-manifold-deps.sh uses; a failed read
# fails the case, never skips it.
NATIVE_DEPS_READER="$REPO_ROOT/scripts/native_deps_table.py"
NATIVE_DEPS_TABLE="$REPO_ROOT/crates/reify-build-utils/native-deps.toml"
_G12_TABLE_RC=0
_G12_TABLE_DECLS="$(python3 -I "$NATIVE_DEPS_READER" "$NATIVE_DEPS_TABLE")" || _G12_TABLE_RC=$?

# _g12_table_system_occt — prints the first occt lib candidate outside the
# snap root that holds the occt lib sentinel on this host, or nothing. Exits 3
# when the declarations lack the occt row. A subshell, so the table's
# OCCT_* / GMSH_* / OPENVDB_* names never reach this shell.
_g12_table_system_occt() (
    eval "$_G12_TABLE_DECLS" || exit 3
    declare -p OCCT_LIB_CANDIDATES >/dev/null 2>&1 || exit 3
    [ -n "${OCCT_LIB_SENTINEL:-}" ] && [ -n "${OCCT_SNAP_ROOT:-}" ] || exit 3
    for candidate in "${OCCT_LIB_CANDIDATES[@]}"; do
        case "$candidate" in "$OCCT_SNAP_ROOT"/*) continue ;; esac
        if [ -e "$candidate/$OCCT_LIB_SENTINEL" ]; then
            printf '%s' "$candidate"
            exit 0
        fi
    done
    exit 0
)

_G12_VERDICT_RC=0
_G12_SYSTEM_HIT=""
if [ "$_G12_TABLE_RC" -eq 0 ]; then
    _G12_SYSTEM_HIT="$(_g12_table_system_occt)" || _G12_VERDICT_RC=$?
fi
if [ -n "$_G12_SYSTEM_HIT" ]; then
    _G12_EXPECT=""
    _G12_VERDICT="the table finds a system OCCT at $_G12_SYSTEM_HIT, so no snap"
else
    _G12_EXPECT="$NLP_SNAP"
    _G12_VERDICT="the table finds no system OCCT outside the snap root, so the snap"
fi
_nlp_run_sys "$NLP_UNSET" "$NLP_SNAP" "$NLP_ABSENT" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
_g12_agrees() {
    [ "$_G12_TABLE_RC" -eq 0 ] && [ "$_G12_VERDICT_RC" -eq 0 ] && _nlp_got "$_G12_EXPECT"
}
assert "G12: at its default system dirs the helper agrees with native-deps.toml's occt row on this host — $_G12_VERDICT (table rc $_G12_TABLE_RC, verdict rc $_G12_VERDICT_RC, helper rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _g12_agrees

# G13: an EMPTY system-dir knob means the default dirs, as unset does — not "no
# system dirs". A test faking an OCCT-less host points the knob at an empty dir
# (NLP_SYSTEM_BARE); an empty value would test this host's real layout. The
# case discriminates only on a host whose default dirs hold the sentinel.
_nlp_run_sys "" "$NLP_SNAP" "$NLP_ABSENT" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_dirs cargo-target
assert "G13: REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS='' reads the default system dirs exactly as unset does (G12) — $_G12_VERDICT (table rc $_G12_TABLE_RC, verdict rc $_G12_VERDICT_RC, helper rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _g12_agrees

# G14: host-INDEPENDENT drift guard for the same copy (task 8269). G12
# discriminates only on a host whose system dirs lack libTKernel.so, and since
# #8269 the occt row leads with the deps prefix and setup-dev.sh installs no
# system OCCT, so a fresh host and this dev host (PPA OCCT still installed)
# could disagree while G12 stays green on one of them. G14 compares the lists
# themselves: with the knob unset, the helper's effective non-snap OCCT lib dirs
# (native_ld_path_occt_dirs, one per line, in order) equal the table's
# OCCT_LIB_CANDIDATES with every entry under OCCT_SNAP_ROOT dropped, in order.
# Read through the same reader and declarations as G12; a failed read fails the
# case, never skips it.
_g14_table_occt_dirs() (
    eval "$_G12_TABLE_DECLS" || exit 3
    declare -p OCCT_LIB_CANDIDATES >/dev/null 2>&1 || exit 3
    [ -n "${OCCT_SNAP_ROOT:-}" ] || exit 3
    for candidate in "${OCCT_LIB_CANDIDATES[@]}"; do
        case "$candidate" in "$OCCT_SNAP_ROOT"/*) continue ;; esac
        printf '%s\n' "$candidate"
    done
)
_G14_TABLE_RC=$_G12_TABLE_RC
_G14_EXPECT=""
if [ "$_G14_TABLE_RC" -eq 0 ]; then
    _G14_EXPECT="$(_g14_table_occt_dirs)" || _G14_TABLE_RC=$?
fi
_nlp_run_sys "$NLP_UNSET" "$NLP_SNAP" "$NLP_ABSENT" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_occt_dirs
_g14_agrees() {
    [ "$_G14_TABLE_RC" -eq 0 ] && [ -n "$_G14_EXPECT" ] && _nlp_got "$_G14_EXPECT"
}
assert "G14: with the knob unset, native_ld_path_occt_dirs equals native-deps.toml's occt lib_candidates minus the snap root, in order (table rc $_G14_TABLE_RC, expected '$(_nlp_show "$_G14_EXPECT")', helper rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _g14_agrees

# G15: the knob still overrides the default: set to a fixture list,
# native_ld_path_occt_dirs prints exactly that list, one per line, in order.
_nlp_run_sys "$NLP_SYSTEM_BARE:$NLP_SYSTEM_OCCT" "$NLP_SNAP" "$NLP_ABSENT" "$NLP_UNSET" "$NLP_CHILD_CALL" native_ld_path_occt_dirs
assert "G15: REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS='<bare>:<occt>' makes native_ld_path_occt_dirs print exactly those two dirs, in order (rc $_NLP_RC, got '$(_nlp_show "$_NLP_OUT")')" \
    _nlp_got "$NLP_SYSTEM_BARE"$'\n'"$NLP_SYSTEM_OCCT"

# ---------------------------------------------------------------------------
# Section H: the cargo target runner .cargo/run-with-occt.sh (task 8654).
#
# .cargo/config.toml names it as the runner for every binary cargo/nextest
# runs, so it is the cargo-target class's main consumer. Invoked by absolute
# path, exactly as cargo does, over Section G's fixture roots.
# ---------------------------------------------------------------------------
echo ""
echo "--- Section H: the cargo target runner .cargo/run-with-occt.sh ---"

OCCT_RUNNER="$REPO_ROOT/.cargo/run-with-occt.sh"

_nlp_exec "$NLP_SNAP" "$NLP_DEPS_TK" "$LD_AMBIENT_SENTINEL" "$OCCT_RUNNER" bash -c "$NLP_PRINT_LD"
assert "H1: the runner hands its command <deps>:<snap>:<inherited> — the cargo-target dirs ahead of the inherited loader path (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$NLP_DEPS_TK:$NLP_SNAP:$LD_AMBIENT_SENTINEL"

_nlp_exec "$NLP_ABSENT" "$NLP_ABSENT" "$LD_AMBIENT_SENTINEL" "$OCCT_RUNNER" bash -c "$NLP_PRINT_LD"
assert "H2: with both roots absent the runner prepends nothing — the inherited loader path arrives verbatim (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$LD_AMBIENT_SENTINEL"

_nlp_exec "$NLP_ABSENT" "$NLP_ABSENT" "$LD_AMBIENT_SENTINEL" "$OCCT_RUNNER" bash -c 'exit 7'
assert "H3: the runner execs its command, so the command's exit status is the runner's (want 7, got $_NLP_RC)" \
    test "$_NLP_RC" -eq 7
_nlp_exec "$NLP_ABSENT" "$NLP_ABSENT" "$LD_AMBIENT_SENTINEL" "$OCCT_RUNNER" printf '%s|' 'a b' c
assert "H3: the runner passes argv through unsplit (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got 'a b|c|'

# H4: a runner whose helper is missing must refuse, not exec a test binary on a
# silently short loader path (which would die naming libgmsh, not the helper).
mkdir -p "$NLP_FIX/repo/.cargo"
cp -p "$OCCT_RUNNER" "$NLP_FIX/repo/.cargo/run-with-occt.sh"
_nlp_runner_failed_closed() {
    [ "$_NLP_RC" -ne 0 ] && ! contains "$_NLP_OUT" "RAN" \
        && contains "$_NLP_ERR" "lib_native_ld_path.sh"
}
_nlp_exec "$NLP_ABSENT" "$NLP_ABSENT" "$LD_AMBIENT_SENTINEL" "$NLP_FIX/repo/.cargo/run-with-occt.sh" bash -c 'echo RAN'
assert "H4: a runner copy with no scripts/lib_native_ld_path.sh beside it fails closed, naming the helper, and never runs its command (rc $_NLP_RC, stdout '$_NLP_OUT', stderr '$(_nlp_show "$_NLP_ERR")')" \
    _nlp_runner_failed_closed

# H5: the consumer path the laptop failure ran through (task 11727).
_nlp_exec_sys "$NLP_SYSTEM_OCCT" "$NLP_SNAP" "$NLP_DEPS_TK" "$LD_AMBIENT_SENTINEL" "$OCCT_RUNNER" bash -c "$NLP_PRINT_LD"
assert "H5 (followup:8638:laptop-snap-occt-ldpath): on a host with a system OCCT the runner hands its command <deps>:<inherited> — no snap dir ahead of the system OCCT the test binary linked (rc $_NLP_RC, got '$_NLP_OUT')" \
    _nlp_got "$NLP_DEPS_TK:$LD_AMBIENT_SENTINEL"

# ---------------------------------------------------------------------------
# Section I: adoption ratchet — no hand-rolled LD_LIBRARY_PATH prepend outside
# the loader-path helper (task 8654).
#
# A construct lint in the tests/infra/README.md sense: a prepend decides which
# libraries every child process resolves, so a new one must go through
# native_ld_path_prepend. The fixture repo proves the count both flags and
# clears before it is trusted on the real tree.
# ---------------------------------------------------------------------------
echo ""
echo "--- Section I: no hand-rolled LD_LIBRARY_PATH prepend outside the loader-path helper ---"

# Every *.sh path allowed a hand-rolled prepend, with the exact number it
# holds; any other path is allowed none. Exact, not a ceiling, so a removed
# prepend fails here until its row is lowered.
declare -A _LD_PREPEND_ALLOWED=(
    [scripts/lib_native_ld_path.sh]=1  # the helper's own prepend
    [scripts/lib_gui_launch.sh]=1      # the tbb pin, prepended last so it leads
)

# An assignment to any *LD_LIBRARY_PATH name whose value puts text ahead of a
# reference to one: a $VAR, a ${VAR} or a literal dir, quoted or bare. The
# leading text may not hold a double quote, so an append (the reference first)
# or a plain set (no reference) does not match.
_LD_PREPEND_ERE='LD_LIBRARY_PATH="?[^"[:space:]]+\$\{?[A-Za-z_]*LD_LIBRARY_PATH'

# _count_ld_prepends <repo-root> — sets _LD_PREPEND_RC (git grep's rc: 0 match,
# 1 none, >=2 error), _LD_PREPEND_MATCHES (one "path:line:text" per line),
# _LD_PREPEND_EXCESS (" path=N" for every path holding more prepends than it is
# allowed) and _LD_PREPEND_STALE (" path=N" for every allowed path holding
# fewer).
_LD_PREPEND_RC=0
_LD_PREPEND_MATCHES=""
_LD_PREPEND_EXCESS=""
_LD_PREPEND_STALE=""
_count_ld_prepends() {
    local _line _path
    local -A _count=()
    _LD_PREPEND_RC=0
    _LD_PREPEND_MATCHES="$(_scrubbed_git -C "$1" grep -nE "$_LD_PREPEND_ERE" -- '*.sh')" || _LD_PREPEND_RC=$?
    while IFS= read -r _line; do
        [ -n "$_line" ] || continue
        _path="${_line%%:*}"
        _count[$_path]=$((${_count[$_path]:-0} + 1))
    done <<< "$_LD_PREPEND_MATCHES"
    _LD_PREPEND_EXCESS=""
    for _path in "${!_count[@]}"; do
        if [ "${_count[$_path]}" -gt "${_LD_PREPEND_ALLOWED[$_path]:-0}" ]; then
            _LD_PREPEND_EXCESS="$_LD_PREPEND_EXCESS $_path=${_count[$_path]}"
        fi
    done
    _LD_PREPEND_STALE=""
    for _path in "${!_LD_PREPEND_ALLOWED[@]}"; do
        if [ "${_count[$_path]:-0}" -lt "${_LD_PREPEND_ALLOWED[$_path]}" ]; then
            _LD_PREPEND_STALE="$_LD_PREPEND_STALE $_path=${_count[$_path]:-0}"
        fi
    done
}

_ld_prepend_scan_ran() { [ "$_LD_PREPEND_RC" -le 1 ]; }
_ld_prepend_excess_has() { _ld_prepend_scan_ran && contains "$_LD_PREPEND_EXCESS" " $1"; }
_ld_prepend_excess_lacks() { _ld_prepend_scan_ran && ! contains "$_LD_PREPEND_EXCESS" " $1="; }
_ld_prepend_none_over() { _ld_prepend_scan_ran && [ -z "$_LD_PREPEND_EXCESS" ]; }

# _nlp_assign <lhs> <rhs> — prints "<lhs>=<rhs>". The fixture lines are joined
# here, so this file never matches the pattern it tests.
_nlp_assign() { printf '%s=%s\n' "$1" "$2"; }
_nlp_ratchet_commit() { _scrubbed_commit_all "$NLP_RATCHET_REPO" "$1"; }

# I1, sensitivity: every prepend form flags, the forms that are not prepends do
# not, and an allowed path over its count flags too.
NLP_RATCHET_REPO="$NLP_FIX/ratchet-repo"
_scrubbed_git init -q "$NLP_RATCHET_REPO"
mkdir -p "$NLP_RATCHET_REPO/scripts"
{
    _nlp_assign 'export LD_LIBRARY_PATH' '"$D${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"'
    _nlp_assign 'LD_LIBRARY_PATH' '"${D}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"'
    _nlp_assign 'export LD_LIBRARY_PATH' '"/opt/reify-deps/lib:$LD_LIBRARY_PATH"'
    _nlp_assign 'LD_LIBRARY_PATH' '/opt/x:${LD_LIBRARY_PATH:-}'
    _nlp_assign '_PLAN_LD_LIBRARY_PATH' '"$d${_PLAN_LD_LIBRARY_PATH:+:$_PLAN_LD_LIBRARY_PATH}"'
} > "$NLP_RATCHET_REPO/prepends.sh"
{
    _nlp_assign 'export LD_LIBRARY_PATH' '"${LD_LIBRARY_PATH:-}:/opt/x"'
    _nlp_assign 'export LD_LIBRARY_PATH' '"$X"'
    _nlp_assign 'LD_LIBRARY_PATH' '""'
} > "$NLP_RATCHET_REPO/not-prepends.sh"
{
    _nlp_assign 'export LD_LIBRARY_PATH' '"$PIN${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"'
    _nlp_assign 'export LD_LIBRARY_PATH' '"$SNAP${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"'
} > "$NLP_RATCHET_REPO/scripts/lib_gui_launch.sh"
_nlp_ratchet_commit flag
_count_ld_prepends "$NLP_RATCHET_REPO"
assert "I1: all five prepend forms flag — \$VAR, \${VAR}, quoted and bare literal dirs, any *LD_LIBRARY_PATH name (over:${_LD_PREPEND_EXCESS:- none}, git grep rc $_LD_PREPEND_RC)" \
    _ld_prepend_excess_has "prepends.sh=5"
assert "I1: an append, a plain set and a scrub do not flag (over:${_LD_PREPEND_EXCESS:- none})" \
    _ld_prepend_excess_lacks "not-prepends.sh"
assert "I1: an allowed path holding a second prepend beyond its allowance flags (over:${_LD_PREPEND_EXCESS:- none})" \
    _ld_prepend_excess_has "scripts/lib_gui_launch.sh=2"
assert "I1: an allowance with fewer prepends than its row reports as stale (under:${_LD_PREPEND_STALE:- none})" \
    contains "$_LD_PREPEND_STALE" " scripts/lib_native_ld_path.sh=0"

_scrubbed_git -C "$NLP_RATCHET_REPO" rm -q prepends.sh
_nlp_assign 'export LD_LIBRARY_PATH' '"$PIN${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"' > "$NLP_RATCHET_REPO/scripts/lib_gui_launch.sh"
_nlp_ratchet_commit clear
_count_ld_prepends "$NLP_RATCHET_REPO"
assert "I1: the ratchet clears once each path is back within its allowance (over:${_LD_PREPEND_EXCESS:- none}, git grep rc $_LD_PREPEND_RC)" \
    _ld_prepend_none_over

# I2, the real tree.
_count_ld_prepends "$REPO_ROOT"
assert "I2: no *.sh path holds more hand-rolled LD_LIBRARY_PATH prepends than its _LD_PREPEND_ALLOWED row — route a new one through native_ld_path_prepend (scripts/lib_native_ld_path.sh); over:${_LD_PREPEND_EXCESS:- none}, git grep rc $_LD_PREPEND_RC, matches:
$_LD_PREPEND_MATCHES" \
    _ld_prepend_none_over
assert "I2: every _LD_PREPEND_ALLOWED row is still exact — lower a row when its prepend goes; under:${_LD_PREPEND_STALE:- none}" \
    test -z "$_LD_PREPEND_STALE"

test_summary
