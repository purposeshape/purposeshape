#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_plan_capture_lib.sh — unit tests for tests/infra/plan_capture_lib.sh
#
# Validates fork-free plan capture/match helpers introduced for task #4708:
# hardening test_verify_scope_narrowing.sh B9-default against nondeterministic --print-plan
# output under concurrent load (esc-4574-42 class: pipe-to-grep EINTR).
#
# Covers:
#   plan_match        — fork-free ERE matcher ([[ =~ ]])
#   plan_capture_complete — completeness check via structural markers
#   plan_narrow_active    — extract NARROW_ACTIVE value from dump
#   capture_print_plan    — retry-on-incomplete-capture wrapper
#   plan_count_noncomment_lines — fork-free non-comment line counter
#   plan_is_narrowing_axis_line — narrowing-axis line classification (#6391)
#   plan_narrowing_axis_match / plan_offaxis_match / plan_narrowing_axis_count
#                         — dump-level axis predicates (#6391)
#   plan_strip_comments   — fork-free comment stripper (#6247)
#   plan_header_field     — typed, order-independent plan header field reader
#   plan_header_fields_are — several header fields of one line in one predicate
#   plan_step_index       — 0-based index of a matching step in the commands block
#   plan_grep_or_dump     — plan grep that dumps pattern, plan and stderr on no match

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

# Negative assertion helper (assert() only checks for success rc).
refute() { ! "$@"; }

echo "=== plan_capture_lib unit tests ==="

# ---------------------------------------------------------------------------
# Section 1: plan_match — fork-free ERE matcher
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_match: fork-free ERE matching ---"

# Sample plan dump used across multiple assertions.
# Includes a literal-asterisk line for the escaped-star test (b4).
_SAMPLE_PLAN="# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task
# narrowing — NARROW_ACTIVE=0 affected=ALL
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets --message-format=json 2>&1 | tee /tmp/clippy.json
cargo nextest run --workspace --profile debug --exclude reify-occt-gated
tests/infra/run_all.sh
tests/infra/test_verify_scope.sh
tests/infra/test_verify_*.sh
cargo-test-occt-gated.sh foo"

# (a) Matches a literal substring present in the sample plan dump.
assert "plan_match: literal 'cargo clippy' matches" \
    plan_match "$_SAMPLE_PLAN" "cargo clippy"

# (b1) Matches alternation pattern used by the suite.
assert "plan_match: alternation 'cargo (test|nextest run) --workspace'" \
    plan_match "$_SAMPLE_PLAN" "cargo (test|nextest run) --workspace"

# (b2) Matches .* same-line pattern used by the suite.
assert "plan_match: '.*' same-line 'cargo nextest run --workspace.*--exclude'" \
    plan_match "$_SAMPLE_PLAN" "cargo nextest run --workspace.*--exclude"

# (b3) Matches escaped-dot pattern used by the suite.
assert "plan_match: escaped-dot 'cargo-test-occt-gated\\.sh'" \
    plan_match "$_SAMPLE_PLAN" "cargo-test-occt-gated\\.sh"

# (b4) Matches escaped-star glob pattern used by the suite.
assert "plan_match: escaped-star 'tests/infra/test_verify_\\*\\.sh'" \
    plan_match "$_SAMPLE_PLAN" "tests/infra/test_verify_\\*\\.sh"

# (c) Returns non-zero when pattern is absent.
assert "plan_match: absent pattern returns non-zero" \
    refute plan_match "$_SAMPLE_PLAN" "cargo build --release"

# (d) .* does NOT cross a newline — grep-equivalent per-line semantics.
# plan_match iterates lines with `read` and matches each individually,
# so . never crosses a line boundary (REG_NEWLINE behaviour, same as grep -qE).
_MULTILINE_DUMP="line one content
line two content"
assert "plan_match: '.*' same-line match works in multiline dump (line one present)" \
    plan_match "$_MULTILINE_DUMP" "line one.*content"
assert "plan_match: absent same-line pattern fails in multiline dump" \
    refute plan_match "$_MULTILINE_DUMP" "line one.*ABSENT"
# Cross-line pattern must NOT match (grep -qE parity: . never crosses newline).
assert "plan_match: '.*' does not cross newline (cross-line pattern refuted)" \
    refute plan_match "$_MULTILINE_DUMP" "line one.*line two"

# (e) Empty pattern matches (grep -qE "" parity).
assert "plan_match: empty pattern matches any non-empty dump" \
    plan_match "$_SAMPLE_PLAN" ""

# ---------------------------------------------------------------------------
# Section 2: plan_capture_complete — structural completeness check
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_capture_complete: structural completeness ---"

_COMPLETE_DUMP="# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task
# narrowing — NARROW_ACTIVE=0 affected=ALL
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace"

_TRUNCATED_DUMP="# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task
# narrowing — NARROW_ACTIVE=0 affected=ALL"

_EMPTY_PLAN_DUMP="# verify.sh plan — action=all profile=debug scope=staged include_infra=0 nextest=cargo-nextest role=task
# narrowing — NARROW_ACTIVE=0 affected=ALL
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
# (no commands — docs/yaml-only scope)"

# (a) Complete dump with both markers returns 0.
assert "plan_capture_complete: complete dump returns 0" \
    plan_capture_complete "$_COMPLETE_DUMP"

# (b) Truncated dump (header only, no commands marker) returns non-zero.
assert "plan_capture_complete: truncated dump returns non-zero" \
    refute plan_capture_complete "$_TRUNCATED_DUMP"

# (c) Empty string returns non-zero.
assert "plan_capture_complete: empty string returns non-zero" \
    refute plan_capture_complete ""

# (d) Empty-PLAN dump (both markers present, but no actual commands) returns 0.
# Completeness is structural — independent of whether commands exist.
assert "plan_capture_complete: docs-only (no commands) dump still returns 0" \
    plan_capture_complete "$_EMPTY_PLAN_DUMP"

# THE MARKER PAIR IS NOT ENOUGH ON ITS OWN. Both markers sit in the plan HEADER:
# in a real merge-role plan they land on lines 1 and 11 of 39, and every line the
# T-series asserts on — the release pre-builds, the nextest passes — comes after
# them. A capture truncated anywhere past the commands marker therefore carries
# both markers and is certified complete, so capture_print_plan returns without
# retrying and the missing line surfaces as a spurious assertion FAIL instead.
# Cases (e)/(f) pin the boundary that closes that class without closing the
# legitimate docs-only case: at least one line must follow the commands marker.
_MARKER_ONLY_DUMP="# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task
# narrowing — NARROW_ACTIVE=0 affected=ALL
# --- commands (executed in order; '&&' semantics — stop on first failure) ---"

# (e) Both markers present but NOTHING after the commands marker returns non-zero.
assert "plan_capture_complete: markers present with nothing after the commands marker returns non-zero" \
    refute plan_capture_complete "$_MARKER_ONLY_DUMP"

# (f) Regression pin for (e)'s fix, stated adjacent to it: the docs-only dump is
# NOT the truncation in (e) — verify.sh's --print-plan printer unconditionally
# emits either real command lines or the comment "# (no commands — nothing to
# verify for this action/scope)" after the marker, so a COMMENT line after the marker is a
# complete plan. A fix that demanded a non-comment command line would red this.
assert "plan_capture_complete: a comment-only line after the commands marker still returns 0" \
    plan_capture_complete "$_EMPTY_PLAN_DUMP"

# ---------------------------------------------------------------------------
# Section 3: plan_narrow_active — extract NARROW_ACTIVE value
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_narrow_active: NARROW_ACTIVE extraction ---"

_NARROW0_DUMP="# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task
# narrowing — NARROW_ACTIVE=0 affected=ALL
# --- commands ---"

_NARROW1_DUMP="# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task
# narrowing — NARROW_ACTIVE=1 affected=reify-doc
# --- commands ---"

_NO_NARROW_DUMP="# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task
# --- commands ---"

# (a) NARROW_ACTIVE=0 -> echoes "0".
assert "plan_narrow_active: NARROW_ACTIVE=0 echoes '0'" \
    test "$(plan_narrow_active "$_NARROW0_DUMP")" = "0"

# (b) NARROW_ACTIVE=1 -> echoes "1".
assert "plan_narrow_active: NARROW_ACTIVE=1 echoes '1'" \
    test "$(plan_narrow_active "$_NARROW1_DUMP")" = "1"

# (c) Dump lacking narrowing line -> echoes empty.
assert "plan_narrow_active: no narrowing line echoes empty" \
    test "$(plan_narrow_active "$_NO_NARROW_DUMP")" = ""

# ---------------------------------------------------------------------------
# Section 4: capture_print_plan — retry-on-incomplete-capture wrapper
# ---------------------------------------------------------------------------
echo ""
echo "--- capture_print_plan: retry-on-incomplete-capture ---"

# Use a counter FILE (survives the command-substitution subshell) for tracking
# how many times the fixture function is called.
_COUNTER_FILE="$(mktemp)"
trap 'rm -f "$_COUNTER_FILE"' EXIT

# Fixture: emits TRUNCATED on attempt 1, COMPLETE on attempt >= 2.
_fake_emit_succeed_on_second() {
    local cnt
    cnt=$(cat "$_COUNTER_FILE" 2>/dev/null || echo 0)
    cnt=$((cnt + 1))
    printf '%s' "$cnt" > "$_COUNTER_FILE"
    if [ "$cnt" -ge 2 ]; then
        printf '%s\n' "# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task"
        printf '%s\n' "# narrowing — NARROW_ACTIVE=0 affected=ALL"
        printf '%s\n' "# --- commands (executed in order; '&&' semantics — stop on first failure) ---"
        printf '%s\n' "cargo clippy --workspace"
    else
        # Truncated: header only, no '# --- commands' marker.
        printf '%s\n' "# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task"
        printf '%s\n' "# narrowing — NARROW_ACTIVE=0 affected=ALL"
    fi
}

# (a) Returns 0, OUT holds complete dump, counter == 2 (retried exactly once).
printf '0' > "$_COUNTER_FILE"
_OUT_A=""
assert "capture_print_plan (a): returns 0 when second attempt succeeds" \
    capture_print_plan _OUT_A 3 _fake_emit_succeed_on_second

assert "capture_print_plan (a): OUT holds complete dump" \
    plan_capture_complete "$_OUT_A"

_cnt_a=$(cat "$_COUNTER_FILE")
assert "capture_print_plan (a): retried exactly once (counter == 2)" \
    test "$_cnt_a" = "2"

# Fixture: always emits truncated dump.
_fake_emit_always_truncated() {
    local cnt
    cnt=$(cat "$_COUNTER_FILE" 2>/dev/null || echo 0)
    cnt=$((cnt + 1))
    printf '%s' "$cnt" > "$_COUNTER_FILE"
    # Header only — no '# --- commands' marker.
    printf '%s\n' "# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task"
    printf '%s\n' "# narrowing — NARROW_ACTIVE=0 affected=ALL"
}

# (b) Returns non-zero after exactly max_attempts; OUT holds last (truncated) capture.
printf '0' > "$_COUNTER_FILE"
_OUT_B=""
assert "capture_print_plan (b): returns non-zero after exhausting max_attempts" \
    refute capture_print_plan _OUT_B 3 _fake_emit_always_truncated

_cnt_b=$(cat "$_COUNTER_FILE")
assert "capture_print_plan (b): called exactly max_attempts times (counter == 3)" \
    test "$_cnt_b" = "3"

assert "capture_print_plan (b): OUT holds last (truncated) capture (non-empty)" \
    test -n "$_OUT_B"

# Fixture: always emits complete dump on first call.
_fake_emit_always_complete() {
    local cnt
    cnt=$(cat "$_COUNTER_FILE" 2>/dev/null || echo 0)
    cnt=$((cnt + 1))
    printf '%s' "$cnt" > "$_COUNTER_FILE"
    printf '%s\n' "# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task"
    printf '%s\n' "# narrowing — NARROW_ACTIVE=0 affected=ALL"
    printf '%s\n' "# --- commands (executed in order; '&&' semantics — stop on first failure) ---"
    printf '%s\n' "cargo clippy --workspace"
}

# (c) Returns 0 with counter == 1 (no superfluous retries).
printf '0' > "$_COUNTER_FILE"
_OUT_C=""
assert "capture_print_plan (c): returns 0 on first complete dump" \
    capture_print_plan _OUT_C 3 _fake_emit_always_complete

_cnt_c=$(cat "$_COUNTER_FILE")
assert "capture_print_plan (c): no superfluous retries (counter == 1)" \
    test "$_cnt_c" = "1"

# THE KILLED-MID-WRITE CLASS. Structural markers certify what the child WROTE;
# they say nothing about whether it finished. A producer SIGKILLed after the
# header has emitted both markers, so a marker-only oracle accepts its partial
# output as a whole plan. The child's exit status is the sound oracle for this:
# command substitution reads to EOF, so a producer that exited 0 necessarily
# wrote its whole plan, and truncation requires the producer to die — which is
# exactly what a non-zero rc reports.
#
# Fixture: emits a MARKER-COMPLETE dump every time, then exits 137 (SIGKILL).
_fake_emit_complete_but_killed() {
    local cnt
    cnt=$(cat "$_COUNTER_FILE" 2>/dev/null || echo 0)
    cnt=$((cnt + 1))
    printf '%s' "$cnt" > "$_COUNTER_FILE"
    printf '%s\n' "# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task"
    printf '%s\n' "# narrowing — NARROW_ACTIVE=0 affected=ALL"
    printf '%s\n' "# --- commands (executed in order; '&&' semantics — stop on first failure) ---"
    printf '%s\n' "cargo clippy --workspace"
    return 137
}

# (d) A marker-complete dump from a child that DIED is an incomplete capture:
#     retry, then return non-zero on exhaustion.
printf '0' > "$_COUNTER_FILE"
_OUT_D=""
assert "capture_print_plan (d): marker-complete dump from a non-zero-exit child returns non-zero" \
    refute capture_print_plan _OUT_D 3 _fake_emit_complete_but_killed

_cnt_d=$(cat "$_COUNTER_FILE")
assert "capture_print_plan (d): a dead child is RETRIED to max_attempts (counter == 3)" \
    test "$_cnt_d" = "3"

assert "capture_print_plan (d): OUT is still assigned on exhaustion (caller's assertion stays the failure surface)" \
    test -n "$_OUT_D"

# Fixture: complete dump AND an explicit clean exit — the healthy producer.
_fake_emit_complete_and_exits_zero() {
    local cnt
    cnt=$(cat "$_COUNTER_FILE" 2>/dev/null || echo 0)
    cnt=$((cnt + 1))
    printf '%s' "$cnt" > "$_COUNTER_FILE"
    printf '%s\n' "# verify.sh plan — action=all profile=debug scope=staged include_infra=1 nextest=cargo-nextest role=task"
    printf '%s\n' "# narrowing — NARROW_ACTIVE=0 affected=ALL"
    printf '%s\n' "# --- commands (executed in order; '&&' semantics — stop on first failure) ---"
    printf '%s\n' "cargo clippy --workspace"
    return 0
}

# (e) Companion to (d): the rc check must not degrade into "always retry" — a
#     complete dump from a child that exited 0 is accepted on the FIRST attempt.
printf '0' > "$_COUNTER_FILE"
_OUT_E=""
assert "capture_print_plan (e): complete dump from a zero-exit child returns 0" \
    capture_print_plan _OUT_E 3 _fake_emit_complete_and_exits_zero

_cnt_e=$(cat "$_COUNTER_FILE")
assert "capture_print_plan (e): accepted on the first attempt (counter == 1)" \
    test "$_cnt_e" = "1"

assert "capture_print_plan (e): OUT holds the complete dump" \
    plan_capture_complete "$_OUT_E"

# (f) Task 5260 (moved from test_tree_sitter_pipeline.sh by #8725): a
#     truncated/SIGPIPE-class capture holding only the '# verify.sh plan'
#     header, without the '# --- commands' marker, is retried to completion.
#     Its fake emitter keeps its own counter file and passes it as an explicit
#     argument, with no reliance on dynamic scope.
test_print_plan_capture_retries_on_truncation() {
    local counter out="" rc=0
    counter=$(mktemp) || return 1
    printf '0' > "$counter"
    _fake_plan_emit() {
        local _cf="$1" _n
        _n=$(cat "$_cf")
        _n=$((_n + 1))
        printf '%s' "$_n" > "$_cf"
        echo "# verify.sh plan"
        if [ "$_n" -ge 2 ]; then
            # Marker BEFORE the command line, as verify.sh emits it:
            # plan_capture_complete requires a line after it, so do not reorder.
            echo "# --- commands"
            echo "./scripts/tree-sitter-generate.sh"
        fi
    }
    capture_print_plan out 3 _fake_plan_emit "$counter" || rc=$?
    rm -f "$counter"
    if [ "$rc" -ne 0 ]; then
        echo "capture_print_plan returned $rc (expected 0: retry to a complete capture)"
        return 1
    fi
    if ! plan_capture_complete "$out"; then
        echo "capture is not complete after retries: <<<$out>>>"
        return 1
    fi
    if [[ "$out" != *"# verify.sh plan"* ]] || [[ "$out" != *"# --- commands"* ]]; then
        echo "capture missing a structural marker: <<<$out>>>"
        return 1
    fi
}
assert "capture_print_plan (f): a header-only truncated first dump is retried to a complete capture (task 5260)" \
    test_print_plan_capture_retries_on_truncation

# ---------------------------------------------------------------------------
# Section 5: plan_count_noncomment_lines — fork-free non-comment line counter
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_count_noncomment_lines: non-comment line count ---"

# (a) Empty dump -> 0 (grep -cE '^[^#]' on empty input returns 0).
assert "plan_count_noncomment_lines: empty dump -> 0" \
    test "$(plan_count_noncomment_lines "")" = "0"

# (b) All comment lines -> 0 (including '# --- commands' header).
_ALL_COMMENTS="# verify.sh plan — action=all
# narrowing — NARROW_ACTIVE=0 affected=ALL
# --- commands ---"
assert "plan_count_noncomment_lines: all comment lines -> 0" \
    test "$(plan_count_noncomment_lines "$_ALL_COMMENTS")" = "0"

# (c) Mix of comment and command lines -> correct count.
_MIXED_PLAN="# verify.sh plan — action=all
# narrowing — NARROW_ACTIVE=0 affected=ALL
# --- commands ---
cargo clippy --workspace
cargo nextest run --workspace"
assert "plan_count_noncomment_lines: two command lines -> 2" \
    test "$(plan_count_noncomment_lines "$_MIXED_PLAN")" = "2"

# (d) Single command line -> 1.
assert "plan_count_noncomment_lines: single command line -> 1" \
    test "$(plan_count_noncomment_lines "cargo clippy --workspace")" = "1"

# ---------------------------------------------------------------------------
# Section 6: plan_is_narrowing_axis_line — narrowing-axis classification
# ---------------------------------------------------------------------------
# Contract (task #6391): rc 0 iff the line's ` -p <crate>` selector is the one
# substituted from verify.sh's AFFECTED_ALL_FLAGS — i.e. the line sits on the
# axis that REIFY_AFFECTED_CRATES_OVERRIDE / branch-diff narrowing can move.
# Every other ` -p `-bearing plan line is a fixed-crate or independently-scoped
# axis and must classify as OFF-axis.
#
# Every case below is a VERBATIM line shape captured from `verify.sh --print-plan`
# (merge-gate `--profile both --scope all` and narrowing-active `--profile both
# --scope branch` runs of the same fixture) — not invented. The `cargo test`
# twin in (g) is the former NEXTEST=0 fallback twin, removed by #11182.
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_is_narrowing_axis_line: narrowing-axis classification ---"

# --- ON-AXIS: one case per AFFECTED_ALL_FLAGS consumption site --------------

# (a) clippy site (build_plan's lint add), non-narrowed twin — scope=all -> --workspace.
assert "plan_is_narrowing_axis_line (a): clippy --workspace is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 45m nice -n 5 cargo clippy --workspace --all-targets -- -D warnings"

# (b) clippy site, narrowed — the override's crates substituted in.
assert "plan_is_narrowing_axis_line (b): clippy -p <affected> is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 45m nice -n 15 ionice -c 2 -n 7 cargo clippy -p reify-doc -p reify-ir --all-targets -- -D warnings"

# (c) DEBUG nextest site (add_test_passes's debug arm), non-narrowed twin.
assert "plan_is_narrowing_axis_line (c): nextest --workspace (debug) is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 60m nice -n 5 cargo nextest run --workspace --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> 9<&-"

# (d) DEBUG nextest site, narrowed.
assert "plan_is_narrowing_axis_line (d): nextest -p <affected> (debug) is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 60m nice -n 15 ionice -c 2 -n 7 cargo nextest run -p reify-doc -p reify-ir --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> 9<&-"

# (e) typecheck site (build_plan's typecheck add), narrowed.
assert "plan_is_narrowing_axis_line (e): cargo check -p <affected> --tests is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 20m cargo check -p reify-doc -p reify-ir --tests"

# (f) typecheck site, non-narrowed twin.
assert "plan_is_narrowing_axis_line (f): cargo check --workspace --tests is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 20m cargo check --workspace --tests"

# (g) DEBUG nextest site, the former NEXTEST=0 `cargo test` fallback twin (removed by #11182).
assert "plan_is_narrowing_axis_line (g): cargo test -p <affected> fallback is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 60m nice -n 15 ionice -c 2 -n 7 cargo test -p reify-doc -p reify-ir -- --test-threads=1 9<&-"

# (g2)-(g5) Task 12926: a test pass's selector sits on its naming and build lines.
assert "plan_is_narrowing_axis_line (g2): the debug pass's naming over -p <affected> is ON-axis" \
    plan_is_narrowing_axis_line 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; python3 -I -B scripts/name-test-programs.py --programs target/reify-verify/debug/programs.txt --left-out target/reify-verify/debug/left-out.txt -- -p reify-doc -p reify-ir'
assert "plan_is_narrowing_axis_line (g3): the debug pass's build over -p <affected> is ON-axis" \
    plan_is_narrowing_axis_line "timeout --kill-after=60 60m nice -n 5 python3 -I -B scripts/build-test-programs.py --programs target/reify-verify/debug/programs.txt --binaries-metadata target/reify-verify/debug/binaries.json --cargo-metadata target/reify-verify/debug/cargo-metadata.json -- -p reify-doc -p reify-ir --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> 9<&-"
assert "plan_is_narrowing_axis_line (g4): the release pass's build is OFF-axis" \
    refute plan_is_narrowing_axis_line "timeout --kill-after=60 60m nice -n 5 python3 -I -B scripts/build-test-programs.py --programs target/reify-verify/release/programs.txt --binaries-metadata target/reify-verify/release/binaries.json --cargo-metadata target/reify-verify/release/cargo-metadata.json -- -p reify-eval -p reify-ir --release --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> 9<&-"
assert "plan_is_narrowing_axis_line (g5): the gui-feature pass's naming is OFF-axis" \
    refute plan_is_narrowing_axis_line 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; if test -f gui/src-tauri/Cargo.toml; then python3 -I -B scripts/name-test-programs.py --programs target/reify-verify/debug+gui/programs.txt --left-out target/reify-verify/debug+gui/left-out.txt -- -p reify-gui --features gui; fi'

# (g6)-(g9) Task 12928: a pass's describe-begin line carries its selector too; its describe-open line none.
assert "plan_is_narrowing_axis_line (g6): the debug pass's describe begin over -p <affected> is ON-axis" \
    plan_is_narrowing_axis_line 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; python3 -I -B scripts/describe-test-programs.py begin --pass debug --programs target/reify-verify/debug/programs.txt --document target/reify-verify/debug/begin.json --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> --heavy "not (H)" -- -p reify-doc -p reify-ir'
assert "plan_is_narrowing_axis_line (g7): the release pass's describe begin is OFF-axis" \
    refute plan_is_narrowing_axis_line 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; python3 -I -B scripts/describe-test-programs.py begin --pass release --programs target/reify-verify/release/programs.txt --document target/reify-verify/release/begin.json --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> --heavy "not (H)" -- -p reify-eval -p reify-ir --release'
assert "plan_is_narrowing_axis_line (g8): the gui-feature pass's describe begin is OFF-axis" \
    refute plan_is_narrowing_axis_line 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; if test -f gui/src-tauri/Cargo.toml; then python3 -I -B scripts/describe-test-programs.py begin --pass debug+gui --programs target/reify-verify/debug+gui/programs.txt --document target/reify-verify/debug+gui/begin.json --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> -- -p reify-gui --features gui; fi'
assert "plan_is_narrowing_axis_line (g9): a describe open names files only and is OFF-axis" \
    refute plan_is_narrowing_axis_line 'export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; python3 -I -B scripts/describe-test-programs.py open --begin target/reify-verify/debug/begin.json --binaries-metadata target/reify-verify/debug/binaries.json --cargo-metadata target/reify-verify/debug/cargo-metadata.json --tests target/reify-verify/debug/tests.json --document target/reify-verify/debug/open.json'

# --- OFF-AXIS: one case per non-narrowed ` -p `-bearing axis ----------------

# (h) THE load-bearing case. The release-sensitivity pass (add_test_passes's
# release arm) is scoped by the crates that declare release_sensitive and is
# deliberately NOT narrowed. Its ` -p reify-ir` is exactly what a blanket whole-plan
# `! grep -qE " -p reify-ir"` conflated with a narrowing leak — the conflation
# that stalled task 5166 (2026-07-20 -> 2026-08-20).
assert "plan_is_narrowing_axis_line (h): release-sensitivity nextest pass is OFF-axis" \
    refute plan_is_narrowing_axis_line "timeout --kill-after=60 90m nice -n 5 cargo nextest run -p reify-eval -p reify-eval-fea-tests -p reify-gui -p reify-ir -p reify-solver-elastic --release --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> 9<&-"

# (i) Fixed gui-feature clippy pass — always `-p reify-gui`, never narrowed.
assert "plan_is_narrowing_axis_line (i): fixed gui-feature cargo clippy is OFF-axis" \
    refute plan_is_narrowing_axis_line "if test -f gui/src-tauri/Cargo.toml; then ./scripts/ensure-gui-sidecar-placeholder.sh && timeout --kill-after=60 45m nice -n 5 cargo clippy -p reify-gui --features gui --all-targets -- -D warnings; fi"

# (j) Fixed gui-feature nextest pass — always `-p reify-gui`, never narrowed.
assert "plan_is_narrowing_axis_line (j): fixed gui-feature nextest pass is OFF-axis" \
    refute plan_is_narrowing_axis_line "if test -f gui/src-tauri/Cargo.toml; then ./scripts/ensure-gui-sidecar-placeholder.sh && timeout --kill-after=60 45m nice -n 5 cargo nextest run -p reify-gui --features gui --config-file /tmp/reify-nextest-occt.<print-plan-placeholder>; fi 9<&-"

# (k) Fixed release pre-build — always `-p reify-audit`, never narrowed.
assert "plan_is_narrowing_axis_line (k): fixed reify-audit release pre-build is OFF-axis" \
    refute plan_is_narrowing_axis_line "if test -f crates/reify-audit/Cargo.toml; then timeout --kill-after=60 45m nice -n 5 cargo build --release -p reify-audit 2>&1; fi"

# (l) Fixed release pre-build — always `-p reify-cli`, never narrowed.
assert "plan_is_narrowing_axis_line (l): fixed reify-cli release pre-build is OFF-axis" \
    refute plan_is_narrowing_axis_line "if test -f crates/reify-cli/Cargo.toml; then timeout --kill-after=60 45m nice -n 5 cargo build --release -p reify-cli 2>&1; fi"

# (m) Non-cargo tool line — no cargo subcommand at all.
assert "plan_is_narrowing_axis_line (m): non-cargo tool line is OFF-axis" \
    refute plan_is_narrowing_axis_line "export LD_LIBRARY_PATH=\"\${REIFY_AMBIENT_LD_LIBRARY_PATH-}\"; ./scripts/check-manifold-deps.sh"

# (n) Comment line (the narrowing header itself).
assert "plan_is_narrowing_axis_line (n): comment line is OFF-axis" \
    refute plan_is_narrowing_axis_line "# narrowing — NARROW_ACTIVE=0 affected= closure="

# (o) Empty line.
assert "plan_is_narrowing_axis_line (o): empty line is OFF-axis" \
    refute plan_is_narrowing_axis_line ""

# (p) ORDERING CONTRACT — the one KNOWN LIMITATION of the classifier, pinned
# here so it is discoverable rather than implicit. Unlike (a)-(o) this line shape
# is SYNTHETIC: verify.sh emits nothing like it today. The ` --release` exclusion
# runs BEFORE the cargo-subcommand allowlist, so a narrowable subcommand that
# ALSO carries ` --release` classifies OFF-axis. That is correct for verify.sh as
# it stands — $AFFECTED_ALL_FLAGS reaches nextest only in the DEBUG branch
# (add_test_passes's debug arm, rel=""), and the check/clippy sites never take
# --release — but it is an assumption about verify.sh, not a property of the
# line, and it is
# fragile in exactly one direction: a future --release-bearing narrowing site
# would be silently misclassified as off-axis, quietly emptying the axis subset
# that MG-B5/MG-B6a assert an absence over.
#
# The BEHAVIOURAL backstop is test_verify_scope_narrowing.sh Scenario MG-B5-control: with
# narrowing active it requires the override's crates ON the axis and ABSENT off
# it, so such a site would RED there. This unit case does not defend the
# ordering; it records that the ordering is deliberate and names what does. (#6391)
assert "plan_is_narrowing_axis_line (p): a --release-bearing clippy classifies OFF-axis (flag exclusion precedes the subcommand allowlist — known limitation, backstopped by MG-B5-control)" \
    refute plan_is_narrowing_axis_line "timeout --kill-after=60 45m nice -n 5 cargo clippy -p reify-doc --release --all-targets -- -D warnings"

# ---------------------------------------------------------------------------
# Section 7: plan_narrowing_axis_match / plan_offaxis_match /
#            plan_narrowing_axis_count — dump-level axis predicates
# ---------------------------------------------------------------------------
# The dump-level helpers built on plan_is_narrowing_axis_line (#6391). They are
# what lets a scenario assert "no ` -p ` reached the NARROWING AXIS" without
# forbidding the ` -p ` selectors that other axes emit legitimately.
#
# _AXIS_SAMPLE_PLAN is assembled from the same verbatim capture as Section 6:
# a narrowing-ACTIVE `--profile both --scope branch` run (narrowed clippy +
# narrowed debug nextest, release-sensitivity pass, fixed gui-feature clippy,
# non-cargo tool line) plus a merge-gate release pre-build line.
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_narrowing_axis_match / plan_offaxis_match / plan_narrowing_axis_count ---"

_AXIS_SAMPLE_PLAN="# verify.sh plan — action=all profile=both scope=branch include_infra=1 nextest=1 role=task
# narrowing — NARROW_ACTIVE=1 affected=reify-doc,reify-ir closure=reify-doc,reify-ir
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
export LD_LIBRARY_PATH=\"\${REIFY_AMBIENT_LD_LIBRARY_PATH-}\"; ./scripts/check-manifold-deps.sh
timeout --kill-after=60 45m nice -n 15 ionice -c 2 -n 7 cargo clippy -p reify-doc -p reify-ir --all-targets -- -D warnings
if test -f gui/src-tauri/Cargo.toml; then ./scripts/ensure-gui-sidecar-placeholder.sh && timeout --kill-after=60 45m nice -n 15 ionice -c 2 -n 7 cargo clippy -p reify-gui --features gui --all-targets -- -D warnings; fi
if test -f crates/reify-audit/Cargo.toml; then timeout --kill-after=60 45m nice -n 5 cargo build --release -p reify-audit 2>&1; fi
timeout --kill-after=60 60m nice -n 15 ionice -c 2 -n 7 cargo nextest run -p reify-doc -p reify-ir --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> 9<&-
timeout --kill-after=60 90m nice -n 15 ionice -c 2 -n 7 cargo nextest run -p reify-eval -p reify-eval-fea-tests -p reify-gui -p reify-ir -p reify-solver-elastic --release --config-file /tmp/reify-nextest-occt.<print-plan-placeholder> 9<&-"

_AXIS_COMMENTS_ONLY="# verify.sh plan — action=all profile=both scope=all
# narrowing — NARROW_ACTIVE=0 affected= closure=
# --- commands ---"

# --- plan_narrowing_axis_match ---------------------------------------------

# (a) The override's crates DO reach the narrowing axis (narrowed clippy +
# narrowed debug nextest both carry ` -p reify-doc`).
assert "plan_narrowing_axis_match (a): ' -p reify-doc' matches on the narrowing axis" \
    plan_narrowing_axis_match "$_AXIS_SAMPLE_PLAN" " -p reify-doc"

# (b) THE assertion that encodes the whole point of #6391. reify-solver-elastic
# appears ONLY on the release-sensitivity pass — present in the plan, but never
# via narrowing. A blanket whole-plan grep cannot make this distinction.
assert "plan_narrowing_axis_match (b): ' -p reify-solver-elastic' (release pass only) does NOT match the axis" \
    refute plan_narrowing_axis_match "$_AXIS_SAMPLE_PLAN" " -p reify-solver-elastic"

# (c) reify-audit appears only on the fixed release pre-build.
assert "plan_narrowing_axis_match (c): ' -p reify-audit' (fixed pre-build only) does NOT match the axis" \
    refute plan_narrowing_axis_match "$_AXIS_SAMPLE_PLAN" " -p reify-audit"

# (d) Empty dump has no axis lines, so nothing can match.
assert "plan_narrowing_axis_match (d): empty dump matches nothing" \
    refute plan_narrowing_axis_match "" " -p reify-"

# --- plan_offaxis_match (the exact complement) ------------------------------

# (e) The release-sensitivity pass is off-axis and carries reify-solver-elastic.
assert "plan_offaxis_match (e): ' -p reify-solver-elastic' matches off-axis" \
    plan_offaxis_match "$_AXIS_SAMPLE_PLAN" " -p reify-solver-elastic"

# (f) reify-doc reaches ONLY narrowing-axis lines, so it is absent off-axis.
# (This is the shape MG-B5-control uses as its classifier drift guard.)
assert "plan_offaxis_match (f): ' -p reify-doc' does NOT match off-axis" \
    refute plan_offaxis_match "$_AXIS_SAMPLE_PLAN" " -p reify-doc"

# (g) Complement property, asserted directly on a pattern present on BOTH kinds
# of line: ` -p reify-ir` is on the narrowed clippy AND on the release pass, so
# both matchers must return 0. This is exactly the case that made the pre-#6391
# blanket assertion unusable.
assert "plan_offaxis_match (g1): ' -p reify-ir' matches ON-axis (narrowed clippy)" \
    plan_narrowing_axis_match "$_AXIS_SAMPLE_PLAN" " -p reify-ir"
assert "plan_offaxis_match (g2): ' -p reify-ir' ALSO matches OFF-axis (release pass)" \
    plan_offaxis_match "$_AXIS_SAMPLE_PLAN" " -p reify-ir"

# --- plan_narrowing_axis_count ----------------------------------------------

# (h) The sample has exactly two narrowing-axis lines: the narrowed clippy and
# the narrowed debug nextest. Everything else is comment, non-cargo, gui-feature,
# release pre-build, or the release pass.
assert "plan_narrowing_axis_count (h): sample dump -> 2" \
    test "$(plan_narrowing_axis_count "$_AXIS_SAMPLE_PLAN")" = "2"

# (i) Empty dump -> 0.
assert "plan_narrowing_axis_count (i): empty dump -> 0" \
    test "$(plan_narrowing_axis_count "")" = "0"

# (j) Comment-only dump -> 0.
assert "plan_narrowing_axis_count (j): comment-only dump -> 0" \
    test "$(plan_narrowing_axis_count "$_AXIS_COMMENTS_ONLY")" = "0"

# ---------------------------------------------------------------------------
# Section 9: plan_strip_comments — fork-free comment stripper (#6247)
#
# WHY THIS EXISTS: the occt suite's --print-plan captures ran
# `verify.sh --print-plan | grep -v '^#'` in a single shot, and that post-filter
# strips BOTH structural markers plan_capture_complete looks for
# (`# verify.sh plan`, `# --- commands`).  A truncated capture therefore could
# not be DETECTED — it just read as "pattern absent" and fired a misleading
# assertion failure.  The two operations only compose one way round: certify
# completeness on the RAW dump first, THEN reduce to command lines.  This helper
# is the second half, kept fork-free for the same esc-4574-42 reason as the rest
# of the lib (see the fork-free rationale in plan_capture_lib.sh's header).
#
# Comment stripping is load-bearing for the migration, not cosmetic: several of
# those assertions (now test_verify_timeout_knobs.sh's comment-stripped absence
# checks) assert a pattern is ABSENT, and a retained comment line could satisfy
# the pattern and flip them.
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_strip_comments: fork-free comment stripping ---"

# (a) Mixed dump -> only the non-comment, non-empty lines survive, in order.
_STRIP_MIXED="# verify.sh plan — action=all profile=debug scope=all
# --- commands (executed in order) ---
cargo clippy --workspace --all-targets
./scripts/check-manifold-deps.sh
# trailing comment"
assert "plan_strip_comments (a): mixed dump keeps only command lines, in order" \
    test "$(plan_strip_comments "$_STRIP_MIXED")" = "cargo clippy --workspace --all-targets
./scripts/check-manifold-deps.sh"

# (b) Comment-only dump -> empty.
_STRIP_ALLCOMMENT="# verify.sh plan — action=all
# scope decision — RUN_RUST=1
# --- commands ---"
assert "plan_strip_comments (b): comment-only dump -> empty" \
    test "$(plan_strip_comments "$_STRIP_ALLCOMMENT")" = ""

# (c) Empty dump -> empty.
assert "plan_strip_comments (c): empty dump -> empty" \
    test "$(plan_strip_comments "")" = ""

# (d) A '#' that is not in column 1 does NOT make the line a comment. Real
# --print-plan command lines carry inline '#' (shell comments inside a quoted
# `bash -c`, fragment identifiers in paths), and dropping them would silently
# shrink the plan a caller is asserting over.
_STRIP_INLINE_HASH="# --- commands ---
timeout 45m bash -c 'echo \"#not-a-comment\" && cargo check'"
assert "plan_strip_comments (d): '#' outside column 1 keeps the line" \
    test "$(plan_strip_comments "$_STRIP_INLINE_HASH")" = "timeout 45m bash -c 'echo \"#not-a-comment\" && cargo check'"

# (e) EQUIVALENCE CONTROL — the case that actually licenses the migration.
# On a REAL captured dump the fork-free stripper must be byte-identical to the
# `grep -v '^#'` post-filter the occt call sites use today, so replacing them
# cannot change what their absence assertions see.
_REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
_real_print_plan() { ( cd "$_REPO_ROOT" && bash scripts/verify.sh lint --print-plan 2>/dev/null ); }
_REAL_DUMP=""
capture_print_plan _REAL_DUMP 3 _real_print_plan || true

assert "plan_strip_comments (e0): the real --print-plan capture is complete (precondition)" \
    plan_capture_complete "$_REAL_DUMP"

# `|| true` for the same reason capture_print_plan documents: a failing capture
# must leave the ASSERTIONS below as the visible failure surface, not abort the
# suite under `set -e` and hide every case after this point.
_STRIP_FORKFREE="$(plan_strip_comments "$_REAL_DUMP")" || true
_STRIP_VIA_GREP="$(printf '%s\n' "$_REAL_DUMP" | grep -v '^#')" || true
assert "plan_strip_comments (e): real dump -> byte-identical to the grep -v '^#' post-filter" \
    test "$_STRIP_FORKFREE" = "$_STRIP_VIA_GREP"

# (e2) Non-vacuity for (e): the real dump really does carry both comment and
# command lines, so (e) is not comparing two empty strings.
assert "plan_strip_comments (e2): the real dump has command lines left after stripping" \
    test "$(plan_count_noncomment_lines "$_REAL_DUMP")" -gt 0
assert "plan_strip_comments (e3): stripping the real dump removed something" \
    refute test "$_STRIP_FORKFREE" = "$_REAL_DUMP"

# (f) FORK-FREEDOM. The lib's whole rationale is that a pipe forks a subshell
# and a filter which, under concurrent load, can fail with EINTR even when the
# content matches (esc-4574-42). What LICENSES the migration is the behavioural
# equivalence control (e) above; (f1) and (f2) keep a future "simplification"
# back to `| grep` from silently reintroducing the fork that (e) alone would
# still accept, since a forking implementation can be byte-identical in output.
#
# (f1) is BEHAVIOURAL, not a scan of the rendered source: each external filter
# is shadowed by a marker-writing function, so a real call is recorded however
# it is spelled, while a body that merely mentions `grep` in a local name or a
# comment records nothing. A source-text scan gets both of those backwards.
# The shadows live inside a subshell so they cannot leak into later cases --
# `_body_has` below itself runs `grep`.
_STRIP_FILTER_CALLS="$(mktemp)"
(
    grep() { printf 'grep\n' >> "$_STRIP_FILTER_CALLS"; }
    sed()  { printf 'sed\n'  >> "$_STRIP_FILTER_CALLS"; }
    awk()  { printf 'awk\n'  >> "$_STRIP_FILTER_CALLS"; }
    plan_strip_comments "$_STRIP_MIXED" >/dev/null
)
assert "plan_strip_comments (f1): invokes no external filter (grep/sed/awk shadowed and never called)" \
    test ! -s "$_STRIP_FILTER_CALLS"

# NON-VACUITY for (f1): the shadows really do fire when something calls them,
# so the empty marker above is evidence of absence rather than of a probe that
# never worked.
#
# The shadow DRAINS stdin before returning. It is the read end of the pipeline
# below, and a reader that returns without reading closes the pipe under a
# `printf` that may still be mid-write — which kills it with SIGPIPE (141) and,
# under this file's `set -euo pipefail`, aborts the whole suite with no FAIL
# line to name the case. That is a race on write timing, so it fires only under
# load: reproduced once in two runs at load 117, and it reddened task 5417's
# merge gate on 2026-09-17. Same pipefail+SIGPIPE class as the `| grep -q`
# sites task #7115 sweeps, reached through a non-`-q` spelling.
(
    grep() { while IFS= read -r _; do :; done; printf 'grep\n' >> "$_STRIP_FILTER_CALLS"; }
    printf '%s\n' "$_STRIP_MIXED" | grep -v '^#' >/dev/null
)
assert "plan_strip_comments (f1n): the filter shadows DO record a real call (f1 is not vacuous)" \
    test -s "$_STRIP_FILTER_CALLS"
rm -f "$_STRIP_FILTER_CALLS"

# (f2) The one STRUCTURAL check worth keeping: a command substitution is a
# subshell by definition, so its absence is exactly the property (f1) cannot
# observe (a `$( ... )` that forks but calls no external filter).
_body_has() { declare -f "$1" | grep -qF -- "$2"; }

assert "plan_strip_comments (f2): body contains no command substitution" \
    refute _body_has plan_strip_comments '$('

# ---------------------------------------------------------------------------
# Section 10: plan_header_field — typed plan header field reader
#
# Callers used to classify the header with ordered substrings over the whole
# dump, which a reordering or a newly inserted field silently breaks and which a
# lookalike token on any other line satisfies. plan_header_field locates the one
# header line of a kind by its label and reads a field by exact name, so every
# case below is about that contract: order-independence, exact names, content
# keying, and an absent field that reads differently from an empty one.
#
# Every header fixture line starts its physical line with '#', and none of the
# case labels repeats the ordered scope adjacency: the ordered-scope-grep
# ratchet counts code lines only.
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_header_field: typed header field reader ---"

# _field_is <dump> <kind> <NAME> <want> — the field is present (rc 0) and reads
# exactly <want>.
_field_is() {
    local _got _rc=0
    _got="$(plan_header_field "$1" "$2" "$3")" || _rc=$?
    printf 'got [%s] rc=%s, want [%s] rc=0\n' "$_got" "$_rc" "$4"
    [ "$_rc" -eq 0 ] && [ "$_got" = "$4" ]
}

# _field_absent <dump> <kind> <NAME> — rc is exactly 1 and stdout is empty.
_field_absent() {
    local _got _rc=0
    _got="$(plan_header_field "$1" "$2" "$3")" || _rc=$?
    printf 'got [%s] rc=%s, want [] rc=1\n' "$_got" "$_rc"
    [ "$_rc" -eq 1 ] && [ -z "$_got" ]
}

# _field_is_bit <dump> <kind> <NAME> — the field is present and reads 0 or 1.
_field_is_bit() {
    local _got _rc=0
    _got="$(plan_header_field "$1" "$2" "$3")" || _rc=$?
    printf 'got [%s] rc=%s, want [0|1] rc=0\n' "$_got" "$_rc"
    [ "$_rc" -eq 0 ] && [[ "$_got" == [01] ]]
}

# _refused_naming <needle>... -- <cmd...> — <cmd> returns exactly 2, prints
# nothing on stdout, and its stderr contains every needle.
_refused_naming() {
    local -a _needles=()
    while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do _needles+=("$1"); shift; done
    shift
    local _out _err _rc=0 _n
    _err="$("$@" 2>&1 >/dev/null)" || true
    _out="$("$@" 2>/dev/null)" || _rc=$?
    printf 'rc=%s stdout [%s] stderr [%s]\n' "$_rc" "$_out" "$_err"
    [ "$_rc" -eq 2 ] && [ -z "$_out" ] || return 1
    for _n in "${_needles[@]}"; do
        [[ "$_err" == *"$_n"* ]] || { printf 'stderr lacks [%s]\n' "$_n"; return 1; }
    done
}

# _ran_fork_free <fn> <calls-file> — <fn> is defined AND the shadowed filters
# recorded no call, so an undefined function cannot pass by recording nothing.
_ran_fork_free() { declare -F "$1" >/dev/null && [ ! -s "$2" ]; }

# _defined_without <fn> <needle> — <fn> is defined AND its body lacks <needle>.
_defined_without() { declare -F "$1" >/dev/null && refute _body_has "$1" "$2"; }

# A realistic dump in today's field order, with a lookalike on every line that
# is not the header being read: the preamble, the retry marker printed BEFORE
# the header (nextest_debug=), a NOTE carrying role=, and a command line that
# repeats RUN_RUST=, HEAVY= and nextest= with other values.
_HDR_DUMP="warning: apply_env — REIFY_TEST_SEMAPHORE_WAIT unset, using the default
@@REIFY_RETRY_SCOPE=failed_only@@ nextest_debug=0 nextest_release=0 run_all=0 gui=0
# verify.sh plan — action=all profile=both scope=branch include_infra=1 nextest=1 role=merge
# NOTE: include_infra=1 under role=task gets the selective per-artifact infra subset only
# scope decision — RUN_RUST=1 RUN_GUI=0 RUN_OCCT_GATE=1 RUN_GUI_VITEST=0
# narrowing — NARROW_ACTIVE=1 affected=reify-doc,reify-ir closure=reify-doc,reify-ir from_diff=1
# heavy partition — HEAVY=excluded
# --- environment (process-level; inherited by every command below) ---
# CARGO_INCREMENTAL=0
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
echo RUN_RUST=0 HEAVY=only nextest=0"

# (a) plan header: first field, last field, and a name another line shadows.
assert "plan_header_field (a1): plan action -> all" \
    _field_is "$_HDR_DUMP" plan action all
assert "plan_header_field (a2): plan role -> merge (the line's last token; the NOTE's role= is not the header)" \
    _field_is "$_HDR_DUMP" plan role merge
assert "plan_header_field (a3): plan nextest -> 1 (not the retry marker's nextest_debug, not the command line's nextest=0)" \
    _field_is "$_HDR_DUMP" plan nextest 1

# (b) scope decision header.
assert "plan_header_field (b1): scope RUN_RUST -> 1 (not the command line's RUN_RUST=0)" \
    _field_is "$_HDR_DUMP" scope RUN_RUST 1
assert "plan_header_field (b2): scope RUN_GUI -> 0" \
    _field_is "$_HDR_DUMP" scope RUN_GUI 0
assert "plan_header_field (b3): scope RUN_GUI_VITEST -> 0" \
    _field_is "$_HDR_DUMP" scope RUN_GUI_VITEST 0

# (c) heavy partition header.
assert "plan_header_field (c): heavy HEAVY -> excluded (not the command line's HEAVY=only)" \
    _field_is "$_HDR_DUMP" heavy HEAVY excluded

# (d) narrowing header: one line, its crate lists comma-joined.
assert "plan_header_field (d1): narrowing NARROW_ACTIVE -> 1" \
    _field_is "$_HDR_DUMP" narrowing NARROW_ACTIVE 1
assert "plan_header_field (d2): narrowing from_diff -> 1" \
    _field_is "$_HDR_DUMP" narrowing from_diff 1
assert "plan_header_field (d3): narrowing affected -> the comma-joined crate list, one token" \
    _field_is "$_HDR_DUMP" narrowing affected "reify-doc,reify-ir"
assert "plan_header_field (d4): narrowing closure -> the comma-joined crate list, one token" \
    _field_is "$_HDR_DUMP" narrowing closure "reify-doc,reify-ir"

_HDR_BARE_NEXT_LINE="# narrowing — NARROW_ACTIVE=1 affected=reify-doc
reify-ir from_diff=1
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy -p reify-doc --all-targets"
assert "plan_header_field (d5): a bare line right after the header is not part of it" \
    _field_absent "$_HDR_BARE_NEXT_LINE" narrowing from_diff

_HDR_SPACED_LIST="# narrowing — NARROW_ACTIVE=1 affected=reify-doc reify-ir closure="
assert "plan_header_field (d6): a field's value is one token" \
    _field_is "$_HDR_SPACED_LIST" narrowing affected reify-doc

# (e) PRESENT BUT EMPTY is not ABSENT: verify.sh prints `closure=` with nothing
# after it when no closure was computed, and a caller asserting on "" must not
# pass against a plan that lacks the field altogether.
_HDR_EMPTY_FIELDS="# verify.sh plan — action=lint profile=debug scope=all include_infra=0 nextest=1 role=task
# narrowing — NARROW_ACTIVE=0 affected= closure= from_diff=0
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets"
assert "plan_header_field (e1): narrowing closure= -> present and empty (rc 0)" \
    _field_is "$_HDR_EMPTY_FIELDS" narrowing closure ""
assert "plan_header_field (e2): narrowing affected= -> present and empty (rc 0)" \
    _field_is "$_HDR_EMPTY_FIELDS" narrowing affected ""
assert "plan_header_field (e3): an empty field does not swallow the next one (from_diff -> 0)" \
    _field_is "$_HDR_EMPTY_FIELDS" narrowing from_diff 0

# (f) ABSENT: rc 1 and nothing on stdout.
assert "plan_header_field (f1): an unknown NAME on a present header line is absent" \
    _field_absent "$_HDR_DUMP" scope RUN_MISSING
assert "plan_header_field (f2): a NAME that is only a prefix of real fields (RUN) is absent" \
    _field_absent "$_HDR_DUMP" scope RUN
assert "plan_header_field (f3): heavy on a dump with no heavy partition line is absent" \
    _field_absent "$_HDR_EMPTY_FIELDS" heavy HEAVY
assert "plan_header_field (f4): any field of an empty dump is absent" \
    _field_absent "" plan action

# (g) REORDERED scope header. The values are chosen so that a positional reader
# and a prefix-matching reader each read a different, wrong value.
_HDR_REORDERED="# verify.sh plan — action=all profile=debug scope=all include_infra=0 nextest=1 role=task
# scope decision — RUN_GUI_VITEST=1 RUN_OCCT_GATE=1 RUN_GUI=0 RUN_RUST=0
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets"
assert "plan_header_field (g1): reordered scope RUN_RUST -> 0" \
    _field_is "$_HDR_REORDERED" scope RUN_RUST 0
assert "plan_header_field (g2): reordered scope RUN_GUI -> 0 (exact name: not RUN_GUI_VITEST)" \
    _field_is "$_HDR_REORDERED" scope RUN_GUI 0
assert "plan_header_field (g3): reordered scope RUN_GUI_VITEST -> 1" \
    _field_is "$_HDR_REORDERED" scope RUN_GUI_VITEST 1

# (h) THE USER-OBSERVABLE SIGNAL: a field added to the scope decision — at the
# front, or between two existing fields — leaves every existing read unchanged.
_HDR_FRONT_INSERT="# verify.sh plan — action=all profile=debug scope=all include_infra=0 nextest=1 role=task
# scope decision — RUN_NEW_AXIS=1 RUN_RUST=0 RUN_GUI=1 RUN_OCCT_GATE=0 RUN_GUI_VITEST=0
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets"
_HDR_MID_INSERT="# verify.sh plan — action=all profile=debug scope=all include_infra=0 nextest=1 role=task
# scope decision — RUN_RUST=0 RUN_NEW_AXIS=0 RUN_GUI=1 RUN_OCCT_GATE=0 RUN_GUI_VITEST=0
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets"
assert "plan_header_field (h1): a field inserted at the front leaves RUN_RUST -> 0" \
    _field_is "$_HDR_FRONT_INSERT" scope RUN_RUST 0
assert "plan_header_field (h2): a field inserted at the front leaves RUN_GUI -> 1" \
    _field_is "$_HDR_FRONT_INSERT" scope RUN_GUI 1
assert "plan_header_field (h3): a field inserted between two fields leaves RUN_RUST -> 0" \
    _field_is "$_HDR_MID_INSERT" scope RUN_RUST 0
assert "plan_header_field (h4): a field inserted between two fields leaves RUN_GUI -> 1" \
    _field_is "$_HDR_MID_INSERT" scope RUN_GUI 1

# (i) CONTENT-KEYED, NOT POSITIONAL: the header is found by its label wherever it
# sits — (a) already reads it from under a preamble and a retry marker — and
# when a kind's label starts two lines, the first one is the header.
_HDR_TWO_SCOPE="# verify.sh plan — action=all profile=debug scope=all include_infra=0 nextest=1 role=task
# scope decision — RUN_RUST=1
# scope decision — RUN_RUST=0
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets"
assert "plan_header_field (i): the first line carrying a kind's label wins" \
    _field_is "$_HDR_TWO_SCOPE" scope RUN_RUST 1

# (j) An unknown line-kind is refused, naming the kind and the accepted set.
assert "plan_header_field (j): unknown line-kind -> rc 2, empty stdout, stderr naming it and the accepted kinds" \
    _refused_naming plan_header_field "'bogus'" plan scope narrowing heavy -- \
        plan_header_field "$_HDR_DUMP" bogus action

# (k) REAL-PRINTER CONTROL on Section 9's certified `verify.sh lint` capture: the
# labels the reader keys on are pinned against verify.sh's actual output, not
# only against fixtures written by the reader's author.
assert "plan_header_field (k1): real plan header action -> lint" \
    _field_is "$_REAL_DUMP" plan action lint
for _scope_field in RUN_RUST RUN_GUI RUN_OCCT_GATE RUN_GUI_VITEST; do
    assert "plan_header_field (k2): real scope decision $_scope_field is present and reads 0 or 1" \
        _field_is_bit "$_REAL_DUMP" scope "$_scope_field"
done
for _narrowing_field in NARROW_ACTIVE from_diff; do
    assert "plan_header_field (k3): real narrowing header $_narrowing_field is present and reads 0 or 1" \
        _field_is_bit "$_REAL_DUMP" narrowing "$_narrowing_field"
done

# (l) FORK-FREEDOM, by Section 9's (f1)/(f2) technique. Neither check subsumes the
# other: (l1) alone sees an uncaptured `printf … | grep …` pipeline, (l2) alone
# sees a `$( … )` that calls no filter.
assert "plan_header_field (l0): is defined (precondition for l1/l2)" \
    declare -F plan_header_field
_HDR_FILTER_CALLS="$(mktemp)"
(
    grep() { printf 'grep\n' >> "$_HDR_FILTER_CALLS"; }
    sed()  { printf 'sed\n'  >> "$_HDR_FILTER_CALLS"; }
    awk()  { printf 'awk\n'  >> "$_HDR_FILTER_CALLS"; }
    plan_header_field "$_HDR_DUMP" narrowing closure >/dev/null
) || true
assert "plan_header_field (l1): invokes no external filter (grep/sed/awk shadowed and never called)" \
    _ran_fork_free plan_header_field "$_HDR_FILTER_CALLS"
rm -f "$_HDR_FILTER_CALLS"
assert "plan_header_field (l2): body contains no command substitution" \
    _defined_without plan_header_field '$('

# ---------------------------------------------------------------------------
# Section 10b: plan_header_fields_are — several header fields in one predicate
#
# A scope classification is several fields of one header line. Callers assert it
# as ONE assertion, so the predicate reads every named field through
# plan_header_field and passes only when each reads exactly its value. On a
# failure its output names every field that differs and shows the header line it
# read, so assert's FAIL dump carries the classification the plan really had.
#
# Fields are passed as separate NAME and value words, never as NAME=value, and
# every fixture header line starts its physical line with '#': the
# ordered-scope-grep ratchet counts code lines only.
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_header_fields_are: multi-field header predicate ---"

# _fields_rc <want-rc> <needle>... -- <args...> — plan_header_fields_are <args>
# returns exactly <want-rc>, and its output (stdout and stderr together) contains
# every needle.
_fields_rc() {
    local _want="$1"; shift
    local -a _needles=()
    while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do _needles+=("$1"); shift; done
    shift
    local _got _rc=0 _n
    _got="$(plan_header_fields_are "$@" 2>&1)" || _rc=$?
    printf 'rc=%s, want rc=%s; output [%s]\n' "$_rc" "$_want" "$_got"
    [ "$_rc" -eq "$_want" ] || return 1
    for _n in ${_needles[@]+"${_needles[@]}"}; do
        [[ "$_got" == *"$_n"* ]] || { printf 'output lacks [%s]\n' "$_n"; return 1; }
    done
}

_HFA_FOUR="# verify.sh plan — action=all profile=both scope=branch include_infra=1 nextest=1 role=merge
# scope decision — RUN_RUST=1 RUN_GUI=0 RUN_OCCT_GATE=1 RUN_GUI_VITEST=0
# narrowing — NARROW_ACTIVE=0 affected=ALL closure= from_diff=0
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
echo RUN_GUI=1 RUN_RUST=0"

# (a) every named field matches, on a four-field scope header.
assert "plan_header_fields_are (a1): scope RUN_RUST 1, RUN_GUI 0, RUN_OCCT_GATE 1 -> rc 0" \
    _fields_rc 0 -- "$_HFA_FOUR" scope RUN_RUST 1 RUN_GUI 0 RUN_OCCT_GATE 1
assert "plan_header_fields_are (a2): the same plus RUN_GUI_VITEST 0 -> rc 0" \
    _fields_rc 0 -- "$_HFA_FOUR" scope RUN_RUST 1 RUN_GUI 0 RUN_OCCT_GATE 1 RUN_GUI_VITEST 0

# (b) ORDER-INDEPENDENCE, the reason the ratchet exists: a reordered header with
# an extra leading field (Section 10 (h)'s RUN_NEW_AXIS shape) reads the same.
_HFA_REORDERED="# verify.sh plan — action=all profile=debug scope=all include_infra=0 nextest=1 role=task
# scope decision — RUN_NEW_AXIS=1 RUN_GUI_VITEST=0 RUN_OCCT_GATE=1 RUN_GUI=0 RUN_RUST=1
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets"
assert "plan_header_fields_are (b): a reordered header with a new leading field reads the same -> rc 0" \
    _fields_rc 0 -- "$_HFA_REORDERED" scope RUN_RUST 1 RUN_GUI 0 RUN_OCCT_GATE 1 RUN_GUI_VITEST 0

# (c) one value differs: rc 1, and the output names the field, the value wanted,
# the value read, and shows the header line.
assert "plan_header_fields_are (c): RUN_GUI wanted 1 but reads 0 -> rc 1 naming field, want, got and the header" \
    _fields_rc 1 "scope RUN_GUI" "want '1'" "got '0'" "# scope decision — " -- \
        "$_HFA_FOUR" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

# (d) a named field is absent from a present header line.
assert "plan_header_fields_are (d): RUN_MISSING on a present scope header -> rc 1, output says absent" \
    _fields_rc 1 "scope RUN_MISSING" "absent" "# scope decision — " -- \
        "$_HFA_FOUR" scope RUN_RUST 1 RUN_MISSING 0

# (e) the header line itself is absent.
_HFA_NO_SCOPE="# verify.sh plan — action=all profile=debug scope=all include_infra=0 nextest=1 role=task
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
cargo clippy --workspace --all-targets"
assert "plan_header_fields_are (e): no scope header line -> rc 1, output says so" \
    _fields_rc 1 "(no scope header line)" -- "$_HFA_NO_SCOPE" scope RUN_RUST 1

# (f) the plan and narrowing line kinds.
assert "plan_header_fields_are (f1): plan scope branch -> rc 0" \
    _fields_rc 0 -- "$_HFA_FOUR" plan scope branch
assert "plan_header_fields_are (f2): plan scope all on a branch plan -> rc 1" \
    _fields_rc 1 "plan scope" "want 'all'" "got 'branch'" -- "$_HFA_FOUR" plan scope all
assert "plan_header_fields_are (f3): narrowing NARROW_ACTIVE 0 affected ALL -> rc 0" \
    _fields_rc 0 -- "$_HFA_FOUR" narrowing NARROW_ACTIVE 0 affected ALL
assert "plan_header_fields_are (f4): narrowing affected reify-doc on an ALL plan -> rc 1" \
    _fields_rc 1 "narrowing affected" "got 'ALL'" -- "$_HFA_FOUR" narrowing NARROW_ACTIVE 0 affected reify-doc

# (g) an unknown line-kind is refused with plan_header_field's rc 2.
assert "plan_header_fields_are (g): unknown line-kind -> rc 2, naming it" \
    _fields_rc 2 "'bogus'" -- "$_HFA_FOUR" bogus RUN_RUST 1

# (h) usage errors: an odd NAME/value count, or no pairs at all.
assert "plan_header_fields_are (h1): a NAME with no value -> rc 2 with a usage line" \
    _fields_rc 2 "usage: plan_header_fields_are" -- "$_HFA_FOUR" scope RUN_RUST 1 RUN_GUI
assert "plan_header_fields_are (h2): no NAME/value pair at all -> rc 2 with a usage line" \
    _fields_rc 2 "usage: plan_header_fields_are" -- "$_HFA_FOUR" scope

# (i) no external filter, by Section 10 (l1)'s technique.
assert "plan_header_fields_are (i0): is defined (precondition for i1)" \
    declare -F plan_header_fields_are
_HFA_FILTER_CALLS="$(mktemp)"
(
    grep() { printf 'grep\n' >> "$_HFA_FILTER_CALLS"; }
    sed()  { printf 'sed\n'  >> "$_HFA_FILTER_CALLS"; }
    awk()  { printf 'awk\n'  >> "$_HFA_FILTER_CALLS"; }
    plan_header_fields_are "$_HFA_FOUR" scope RUN_RUST 1 RUN_GUI 1 >/dev/null 2>&1
) || true
assert "plan_header_fields_are (i1): invokes no external filter (grep/sed/awk shadowed and never called)" \
    _ran_fork_free plan_header_fields_are "$_HFA_FILTER_CALLS"
rm -f "$_HFA_FILTER_CALLS"

# ---------------------------------------------------------------------------
# Section 11: plan_step_index — step order without byte offsets
#
# Ordering claims ("generate runs before the first cargo leaf", "the freshness
# check runs after every cargo leaf") used to compare byte offsets into a slice
# of the dump. plan_step_index names the unit those claims are about: the plan's
# steps, i.e. the non-empty, non-comment lines after the commands marker.
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_step_index: step order ---"

# _step_is <dump> <ERE> <from-or-empty> <want> — rc 0 and the index reads <want>.
_step_is() {
    local _got _rc=0
    if [ -n "$3" ]; then
        _got="$(plan_step_index "$1" "$2" "$3")" || _rc=$?
    else
        _got="$(plan_step_index "$1" "$2")" || _rc=$?
    fi
    printf 'got [%s] rc=%s, want [%s] rc=0\n' "$_got" "$_rc" "$4"
    [ "$_rc" -eq 0 ] && [ "$_got" = "$4" ]
}

# Above the commands marker sit a preamble line and the retry marker the printer
# puts before the header, neither a step though both are non-comment lines. Inside
# the block, a comment line and an empty line must not advance the index.
_STEP_DUMP="warning: cargo nextest availability probe retried once
@@REIFY_RETRY_SCOPE=failed_only@@ nextest_debug=0 nextest_release=0 run_all=0 gui=0
# verify.sh plan — action=all profile=debug scope=branch include_infra=0 nextest=1 role=task
# narrowing — NARROW_ACTIVE=1 affected=reify-doc,reify-ir closure=reify-doc,reify-ir from_diff=1
# --- commands (executed in order; '&&' semantics — stop on first failure) ---
./scripts/tree-sitter-generate.sh
./scripts/tree-sitter-freshness.sh ensure
# ---- test region: cargo nextest run -p reify-ir runs below ----

timeout --kill-after=60 45m cargo clippy -p reify-doc -p reify-ir --all-targets -- -D warnings
timeout --kill-after=60 60m cargo nextest run -p reify-doc -p reify-ir 9<&-
./scripts/tree-sitter-freshness.sh check"

assert "plan_step_index (a): tree-sitter-generate -> step 0" \
    _step_is "$_STEP_DUMP" 'tree-sitter-generate' '' 0
assert "plan_step_index (b): tree-sitter-freshness -> step 1 (the first of two)" \
    _step_is "$_STEP_DUMP" 'tree-sitter-freshness' '' 1
assert "plan_step_index (c): 'cargo ' -> step 2 (the in-block comment and the blank line are not steps)" \
    _step_is "$_STEP_DUMP" 'cargo ' '' 2
assert "plan_step_index (d): cargo nextest run -> step 3" \
    _step_is "$_STEP_DUMP" 'cargo nextest run' '' 3
assert "plan_step_index (e): an absent ERE -> -1" \
    _step_is "$_STEP_DUMP" 'cargo build --release' '' -1

# (f) Lines above the commands marker are never steps.
assert "plan_step_index (f1): the retry marker is not a step -> -1" \
    _step_is "$_STEP_DUMP" '^@@REIFY_RETRY_SCOPE=' '' -1
assert "plan_step_index (f2): the preamble's 'cargo nextest' is not a step -> step 3" \
    _step_is "$_STEP_DUMP" 'cargo nextest' '' 3

# (g) <from> asks for the first match at or after a step index. "X after every Y"
# is (Y, i_X) -> -1: no Y at or after X.
assert "plan_step_index (g1): ('cargo ', from 3) -> step 3 (from is inclusive)" \
    _step_is "$_STEP_DUMP" 'cargo ' 3 3
assert "plan_step_index (g2): ('cargo ', from 4) -> -1 (no cargo step at or after the check)" \
    _step_is "$_STEP_DUMP" 'cargo ' 4 -1
assert "plan_step_index (g3): ('tree-sitter-freshness', from 2) -> step 4 (the check, not the ensure)" \
    _step_is "$_STEP_DUMP" 'tree-sitter-freshness' 2 4

# (h) Per-line matching, like plan_match: '.' never crosses a line.
assert "plan_step_index (h): 'clippy.*nextest' spans two steps -> -1" \
    _step_is "$_STEP_DUMP" 'clippy.*nextest' '' -1

# (i) No commands marker means no steps, whatever the lines say.
_STEP_NO_MARKER="# verify.sh plan — action=all profile=debug scope=all include_infra=0 nextest=1 role=task
./scripts/tree-sitter-generate.sh
timeout --kill-after=60 45m cargo clippy --workspace --all-targets -- -D warnings"
assert "plan_step_index (i1): a dump with no commands marker -> -1 although its lines match" \
    _step_is "$_STEP_NO_MARKER" 'cargo ' '' -1
assert "plan_step_index (i2): an empty dump -> -1 even for the match-anything ERE" \
    _step_is "" '' '' -1

# (j) An invalid <from> is refused, naming the function and the bad value.
assert "plan_step_index (j1): from 'x' -> rc 2, empty stdout, stderr naming it" \
    _refused_naming plan_step_index "'x'" -- plan_step_index "$_STEP_DUMP" 'cargo ' x
assert "plan_step_index (j2): from '-1' -> rc 2, empty stdout, stderr naming it" \
    _refused_naming plan_step_index "'-1'" -- plan_step_index "$_STEP_DUMP" 'cargo ' -1

# A malformed ERE is refused, not read as "no such step": -1 is the passing answer
# of "X after every Y", so a typo in Y would otherwise pass vacuously. (j4) is that
# idiom's own shape, a <from> past the last step, where no step is ever matched.
assert "plan_step_index (j3): ERE 'cargo (' -> rc 2, empty stdout, stderr naming it" \
    _refused_naming plan_step_index "'cargo ('" -- plan_step_index "$_STEP_DUMP" 'cargo ('
assert "plan_step_index (j4): ERE 'cargo (' from past the last step -> still rc 2" \
    _refused_naming plan_step_index "'cargo ('" -- plan_step_index "$_STEP_DUMP" 'cargo (' 5

# (k) REAL-PRINTER CONTROL on Section 9's certified `verify.sh lint` capture.
# That plan has no retry marker, so every non-comment line is a step and
# plan_count_noncomment_lines counts the steps.
_REAL_STEPS="$(plan_count_noncomment_lines "$_REAL_DUMP")"
assert "plan_step_index (k1): the real plan's first step -> 0" \
    _step_is "$_REAL_DUMP" '' '' 0
assert "plan_step_index (k2): the real plan's last step -> plan_count_noncomment_lines - 1" \
    _step_is "$_REAL_DUMP" '' "$((_REAL_STEPS - 1))" "$((_REAL_STEPS - 1))"
assert "plan_step_index (k3): from the real plan's step count -> -1 (no step past the last)" \
    _step_is "$_REAL_DUMP" '' "$_REAL_STEPS" -1

# (l) FORK-FREEDOM, by Section 9's (f1)/(f2) technique.
assert "plan_step_index (l0): is defined (precondition for l1/l2)" \
    declare -F plan_step_index
_STEP_FILTER_CALLS="$(mktemp)"
(
    grep() { printf 'grep\n' >> "$_STEP_FILTER_CALLS"; }
    sed()  { printf 'sed\n'  >> "$_STEP_FILTER_CALLS"; }
    awk()  { printf 'awk\n'  >> "$_STEP_FILTER_CALLS"; }
    plan_step_index "$_STEP_DUMP" 'tree-sitter-freshness' 2 >/dev/null
) || true
assert "plan_step_index (l1): invokes no external filter (grep/sed/awk shadowed and never called)" \
    _ran_fork_free plan_step_index "$_STEP_FILTER_CALLS"
rm -f "$_STEP_FILTER_CALLS"
assert "plan_step_index (l2): body contains no command substitution" \
    _defined_without plan_step_index '$('

# ---------------------------------------------------------------------------
# Section 12: plan_grep_or_dump — plan grep with a self-attributing no-match dump
#
# Synthetic plans only: no verify.sh, no sleeps. Matches a plan string against an
# ERE; on no match it echoes the pattern, the plan and the captured child-plan
# stderr (errfile) to STDOUT, so the assert() on-FAIL capture-dump
# (test_helpers.sh, esc-4959-57) surfaces them, and returns non-zero
# (PRD docs/prds/merge-gate-health.md W4d tail, task 5258).
# ---------------------------------------------------------------------------
echo ""
echo "--- plan_grep_or_dump: plan grep with a self-attributing no-match dump ---"

# (a) pattern present in the plan → returns 0 (no dump).
assert "plan_grep_or_dump: pattern present => returns 0" \
    plan_grep_or_dump 'nextest run --workspace' 'x timeout 60m cargo nextest run --workspace y' /dev/null

# (b) pattern absent → non-zero.  `bash -c "! ..."` runs the EXPORTED helper so
#     the negation reflects the real return, not a vacuous command-not-found.
assert "plan_grep_or_dump: pattern absent => non-zero" \
    bash -c "! plan_grep_or_dump 'ABSENT_XYZ' 'some plan text' /dev/null"

# (c) DUMP proof: on no-match the captured child stderr (errfile) is echoed to
#     stdout, so a real assert failure would surface it via the on-FAIL dump.
_errf="$(mktemp)"
printf 'SENTINEL_DIAG_XYZ\n' > "$_errf"
_dumpf="$(mktemp)"
plan_grep_or_dump 'ABSENT_XYZ' 'some plan text' "$_errf" > "$_dumpf" 2>&1 || true
assert "plan_grep_or_dump: no-match dumps captured child stderr (sentinel present)" \
    grep -q SENTINEL_DIAG_XYZ "$_dumpf"

# (d) NO spurious dump: on a MATCH the errfile is NOT echoed (sentinel absent),
#     so an all-green run stays byte-for-byte unchanged.
_dumpf2="$(mktemp)"
plan_grep_or_dump 'plan' 'some plan text' "$_errf" > "$_dumpf2" 2>&1 || true
assert "plan_grep_or_dump: match => no stderr dump (sentinel absent)" \
    bash -c "! grep -q SENTINEL_DIAG_XYZ '$_dumpf2'"

# (e) FORK-FREE MATCHING. A `printf | grep -qE` match is not a pure predicate on
#     the plan string: grep -q exits on its FIRST match and closes the pipe, so
#     once the plan exceeds the 64 KiB pipe buffer the printf still writing on
#     the other end takes SIGPIPE — and under `set -o pipefail` the pipeline
#     yields 141 for a pattern that is PRESENT. The race needs the match to land
#     EARLY relative to the writer's remaining bytes, which is why this fixture
#     puts the needle on LINE 1 of an oversize haystack; a needle at the END
#     forces grep to read everything and the writer always finishes first.
#
#     THIS CASE MUST RUN IN THIS SHELL, NOT UNDER `bash -c`. SHELLOPTS is not
#     exported, so a `bash -c` child does not inherit this file's
#     `set -o pipefail` and the pipeline's 141 would be masked by grep's own 0 —
#     making the assertion vacuous. assert() runs "$@" directly in this shell
#     (test_helpers.sh, the no-subshell tmpfile idiom), so pipefail is live here.
_OVERSIZE_NEEDLE='timeout --kill-after=60 45m cargo build --release -p reify-cli'
_OVERSIZE_PLAN="$_OVERSIZE_NEEDLE"
_filler='cargo nextest run --workspace --profile debug --filler-pad-to-exceed-the-64KiB-pipe-buffer'
for _i in $(seq 1 3000); do
    _OVERSIZE_PLAN+="
$_filler $_i"
done
assert "plan_grep_or_dump: oversize plan, match on line 1 => returns 0 (no SIGPIPE/pipefail race)" \
    plan_grep_or_dump "$_OVERSIZE_NEEDLE" "$_OVERSIZE_PLAN" /dev/null

# (f) DIAGNOSTIC: the on-no-match dump must be SELF-ATTRIBUTING — it must name
#     the PATTERN that failed and carry the PLAN that was searched, not only the
#     child stderr. Motivation is measured: verify.sh --print-plan writes EMPTY
#     stderr on a healthy run (25/25), so a failing plan assertion archives the
#     literal "(child stderr was empty)" and nothing whatsoever about the plan —
#     which is why such failures arrive unattributable and recur.
_dumpf3="$(mktemp)"
plan_grep_or_dump 'ABSENT_PATTERN_QQQ' 'plan line one
plan line two SENTINEL_PLAN_TEXT_QQQ' /dev/null > "$_dumpf3" 2>&1 || true

assert "plan_grep_or_dump: no-match dump names the PATTERN that failed" \
    grep -q 'ABSENT_PATTERN_QQQ' "$_dumpf3"

assert "plan_grep_or_dump: no-match dump carries the PLAN that was searched" \
    grep -q 'SENTINEL_PLAN_TEXT_QQQ' "$_dumpf3"

# (f2) BOUNDED: the plan dump must not swamp the archived verify log with a
#      whole oversize plan, and must say so rather than truncate silently.
_dumpf4="$(mktemp)"
plan_grep_or_dump 'ABSENT_PATTERN_QQQ' "$_OVERSIZE_PLAN" /dev/null > "$_dumpf4" 2>&1 || true
assert "plan_grep_or_dump: an oversize plan dump is bounded (fewer lines than the plan)" \
    test "$(wc -l < "$_dumpf4")" -lt 3000
assert "plan_grep_or_dump: a bounded dump says it is truncated" \
    grep -qi 'truncat' "$_dumpf4"

# (f3) THE BOUND MUST HOLD IN THE EXPORTED-FUNCTION CHILD TOO — the path case
#      (b) already uses, and the one a `bash -c` caller gets. `bash -c` inherits
#      the exported FUNCTION but NOT a plain shell variable, so a bound read
#      from a source-time global is unset there: the comparison emits
#      "integer expression expected" once per plan line and the plan dumps
#      whole. (f2) cannot see that — it runs in THIS shell, where such a global
#      is in scope — which is why the bound needs its own child-side pin.
#      Measured before the fix: 208 dump lines + 201 stderr lines in the child
#      against 128 and 0 in-shell, on the same plan.
#      THE PLAN GOES THROUGH A FILE, NOT ARGV. Linux caps a SINGLE argv element
#      at MAX_ARG_STRLEN (128 KiB) independently of the total ARG_MAX, and this
#      fixture is ~218 KB, so passing it directly to `bash -c` fails E2BIG: the
#      child never runs, its dump is EMPTY, and a "fewer lines than the plan"
#      assert then passes for the wrong reason. Observed while writing this case.
#      Comparing against (f2)'s in-shell dump rather than counting lines keeps it
#      non-vacuous by construction — an absent child cannot match a 128-line dump
#      — and states the real invariant: the bound is not path-dependent.
_dumpf6="$(mktemp)"
_errf6="$(mktemp)"
_planf6="$(mktemp)"
printf '%s' "$_OVERSIZE_PLAN" > "$_planf6"
bash -c 'plan_grep_or_dump "ABSENT_PATTERN_QQQ" "$(cat "$1")" /dev/null' \
    _ "$_planf6" > "$_dumpf6" 2> "$_errf6" || true
assert "plan_grep_or_dump: exported-function child produces the SAME bounded dump as in-shell" \
    cmp -s "$_dumpf4" "$_dumpf6"
assert "plan_grep_or_dump: exported-function child leaks NO stderr (bound is live, not inert)" \
    test ! -s "$_errf6"

# (g) RE-PIN (d) against the (f) enrichment: on a MATCH the helper emits NOTHING
#     AT ALL. (d) only proves the errfile sentinel is absent; the pattern and the
#     plan are now dumped too, and neither may leak into the passing path or
#     every green run grows a diff.
_dumpf5="$(mktemp)"
plan_grep_or_dump 'plan' 'some plan text' "$_errf" > "$_dumpf5" 2>&1 || true
assert "plan_grep_or_dump: match => emits nothing at all (dump enrichment stays off the passing path)" \
    test ! -s "$_dumpf5"

rm -f "$_errf" "$_dumpf" "$_dumpf2" "$_dumpf3" "$_dumpf4" "$_dumpf5" "$_dumpf6" "$_errf6" "$_planf6"

test_summary
