#!/usr/bin/env bash
# run-all-bucket: pool
# test_tree_sitter_pipeline.sh (tasks #8725, #11181): every case reads verify.sh
# --print-plan text, the infra-test routing map, or a mk_verify_fixture copy;
# none writes the lane's tree.
#
# Where the tree-sitter pipeline sits in the gate, read from scripts/verify.sh's
# emitted --print-plan text and from the infra-test routing map:
#   1. every verify action's plan, and the main-branch hook's `verify.sh all`,
#      runs ./scripts/tree-sitter-generate.sh;
#   2. the freshness guard's two leaves bracket the cargo wave (`ensure` before
#      the first cargo leaf, `check` after the last), are LD-scrubbed tool lines,
#      and are RUN_RUST-guarded (on a mk_verify_fixture repo);
#   3. scripts/verify-pipeline-infra-tests.txt routes each tree-sitter artifact
#      to the members that exercise it.
#
# Every case reads plans or fixture copies; none touches this lane's tree. The
# scripts themselves are their own members' subjects:
# test_tree_sitter_freshness.sh (scripts/tree-sitter-freshness.sh),
# test_tree_sitter_generate_stamp.sh (scripts/tree-sitter-generate.sh) and
# test_tree_sitter_build_rs.sh (build.rs, on a fixture crate). The case runner
# is tree_sitter_test_lib.sh's, pinned by test_tree_sitter_test_lib.sh.
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -f "$SCRIPT_DIR/tree_sitter_test_lib.sh" ] || { echo "ERROR: tree_sitter_test_lib.sh not found at $SCRIPT_DIR/tree_sitter_test_lib.sh"; exit 1; }
source "$SCRIPT_DIR/tree_sitter_test_lib.sh"
# capture_print_plan / plan_capture_complete: the retrying, completeness-guarded
# --print-plan capture (task 5260), plus plan_step_index and plan_header_field.
[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"
[ -f "$SCRIPT_DIR/copy_list_preflight_lib.sh" ] || { echo "ERROR: copy_list_preflight_lib.sh not found at $SCRIPT_DIR/copy_list_preflight_lib.sh"; exit 1; }
source "$SCRIPT_DIR/copy_list_preflight_lib.sh"
trap cleanup EXIT

VERIFY="$REPO_ROOT/scripts/verify.sh"

# The verify actions whose plans carry the freshness leaves (every RUN_RUST plan).
TS_FRESHNESS_ACTIONS=(
    "all --profile debug --scope all --include-infra"
    "test --profile both --scope all --include-infra"
    "lint --scope all --include-infra"
    "typecheck --scope all"
)

# --- Helpers ---

# mk_verify_fixture <dir>
#
# Fill the empty <dir>, which the caller created and registered for cleanup,
# with a throwaway git repo holding a verify sandbox, enough for
# `verify.sh ... --print-plan` to classify scope from a staged file list without
# touching the real worktree's index.
mk_verify_fixture() {
    local dir="$1"
    copy_verify_sandbox "$dir" || return 1
    mkdir -p "$dir/docs"
    git -C "$dir" init -q || return 1
    git -C "$dir" config user.email "test@test.com"
    git -C "$dir" config user.name "Test"
}

_ts_plan_is_complete() {
    plan_capture_complete "$1" && return 0
    echo "the capture is still truncated after the retries:"
    printf '%s\n' "$1"
    return 1
}

# ts_capture_plan <var> <label> <cmd...> || <skip what reads the plan>
#
# <cmd...>'s --print-plan output into <var> through capture_print_plan, which
# retries a truncated capture under load, and asserts the result complete under
# <label>. Returns 1 for a capture still truncated, which no later step can read.
ts_capture_plan() {
    local _var="$1" _label="$2"
    shift 2
    capture_print_plan "$_var" "${REIFY_PLAN_CAPTURE_RETRIES:-3}" "$@" || true
    assert "$_label: the --print-plan capture is complete" _ts_plan_is_complete "${!_var}"
    plan_capture_complete "${!_var}"
}

# ts_capture_verify_plan <var> <action> — ts_capture_plan of this lane's
# `verify.sh <action> --print-plan`. <action> word-splits into flags inside the
# inner bash -c (its unquoted $2).
ts_capture_verify_plan() {
    ts_capture_plan "$1" "verify.sh $2" \
        bash -c 'exec bash "$1" $2 --print-plan 2>/dev/null' _ "$VERIFY" "$2"
}

# ts_capture_fixture_plan <var> <label> <fixture> — ts_capture_plan of the
# fixture's staged-scope `verify.sh all` plan.
ts_capture_fixture_plan() {
    ts_capture_plan "$1" "$2" \
        bash -c 'cd "$1" && exec bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan 2>/dev/null' \
        _ "$3"
}

# ts_plan_commands <plan> — the plan's commands block: the environment preamble
# above the marker carries commented-out lines that are not plan leaves.
ts_plan_commands() {
    printf '%s' "${1#*# --- commands}"
}

# ts_has_step <index> — a plan_step_index result names a step.
ts_has_step() {
    [ "$1" -ge 0 ] && return 0
    echo "no such step (plan_step_index printed $1)"
    return 1
}

# ts_step_precedes <a> <b> — plan step <a> exists and comes before step <b>.
ts_step_precedes() {
    [ "$1" -ge 0 ] && [ "$1" -lt "$2" ] && return 0
    echo "step $1 does not come before step $2"
    return 1
}

# ts_no_cargo_step_after <plan> <index> — step <index> exists and no cargo step
# is at or after it.
ts_no_cargo_step_after() {
    local after
    ts_has_step "$2" || return 1
    after=$(plan_step_index "$1" 'cargo ' "$2")
    [ "$after" -eq -1 ] && return 0
    echo "cargo step $after runs after step $2"
    return 1
}

# ts_scope_field_is <plan> <field> <value> — the plan's scope decision sets
# <field> to <value>.
ts_scope_field_is() {
    local got
    got=$(plan_header_field "$1" scope "$2") || got="(absent)"
    [ "$got" = "$3" ] && return 0
    echo "scope $2 is $got, expected $3"
    printf '%s\n' "$1"
    return 1
}

# ts_index_holds <repo> <relpath> — <relpath> is staged in <repo>'s index.
ts_index_holds() {
    local staged
    staged=$(git -C "$1" diff --cached --name-only) || return 1
    [[ $'\n'"$staged"$'\n' == *$'\n'"$2"$'\n'* ]] && return 0
    echo "the index does not hold $2; staged:"
    printf '%s\n' "$staged"
    return 1
}

# ts_stage_into_fixture <fixture> <relpath> <label> || return 1
#
# Stages <relpath> and asserts the index holds it. Returns 1 when it does not: a
# plan classified from an index without it proves nothing about the guard.
ts_stage_into_fixture() {
    assert "$3: git add $2 succeeds in the fixture" git -C "$1" add "$2"
    assert "$3: the fixture index holds $2" ts_index_holds "$1" "$2"
    ts_index_holds "$1" "$2" >/dev/null
}

# ts_lines_with <text> <substring> — how many of <text>'s lines hold <substring>.
ts_lines_with() {
    local line n=0
    while IFS= read -r line; do
        [[ "$line" == *"$2"* ]] && n=$((n + 1))
    done <<< "$1"
    printf '%s' "$n"
}

# ts_lines_with_begin_with <text> <substring> <prefix> — every line of <text>
# holding <substring> begins with <prefix>; prints those that do not.
ts_lines_with_begin_with() {
    local line bad=""
    while IFS= read -r line; do
        [[ "$line" == *"$2"* ]] || continue
        [[ "$line" == "$3"* ]] || bad+="  |$line"$'\n'
    done <<< "$1"
    [ -z "$bad" ] && return 0
    echo "lines holding '$2' that do not begin with the literal"
    echo "  |$3"
    printf '%s' "$bad"
    return 1
}

# ts_has_a_line_with <text> <substring> <what> — at least one line holds it.
ts_has_a_line_with() {
    [ "$(ts_lines_with "$1" "$2")" -gt 0 ] && return 0
    echo "no line holds '$2': $3"
    return 1
}

# ts_routing_map_has_row <map> <artifact> <member>
#
# <map> holds a row routing <artifact> to <member>, parsed with
# scripts/reify_verify/selection.py::select_infra's OWN shape — the same
# comment/blank filter and the same two-field split — so a row the selector would
# not parse (commented out, or with the fields transposed) does not count.
ts_routing_map_has_row() {
    local map="$1" artifact="$2" want="$3" _line _a _g
    while IFS= read -r _line; do
        read -r _a _g <<< "$_line"
        [ -n "$_a" ] || continue
        [ -n "$_g" ] || continue
        if [ "$_a" = "$artifact" ] && [ "$_g" = "$want" ]; then
            return 0
        fi
    done < <(grep -v '^\s*#' "$map" | grep -v '^\s*$')
    return 1
}

# --- Test Cases ---

test_orchestrator_includes_generation() {
    # Since task 3766 the orchestrator runs scripts/verify.sh, so each verify
    # action's plan (not dark-factory-orchestrator.yaml literals) must include
    # tree-sitter generation. --scope all forces the full plan.
    assert "orchestrator: scripts/verify.sh exists" test -f "$VERIFY"
    local action plan
    for action in "test --profile both --scope all --include-infra" \
                  "lint --scope all --include-infra" \
                  "typecheck --scope all"; do
        ts_capture_verify_plan plan "$action" || continue
        # tree-sitter-generate is emitted only as a command leaf, never in a
        # preamble comment, so the raw capture cannot match a marker or env line.
        assert "verify.sh $action: the plan runs tree-sitter-generate" \
            ts_text_has "$plan" "tree-sitter-generate"
    done
}

test_hooks_include_generation() {
    # The main-branch git hook runs `verify.sh all`; that plan (not the hook
    # file's literals) must include tree-sitter generation.
    assert "hooks: scripts/verify.sh exists" test -f "$VERIFY"
    local action="all --profile debug --scope all --include-infra" plan
    ts_capture_verify_plan plan "$action" || return 1
    assert "verify.sh $action (the hook's gate): the plan runs tree-sitter-generate" \
        ts_text_has "$plan" "tree-sitter-generate"
}

test_freshness_leaves_are_ld_scrubbed() {
    # Both freshness leaves must be emitted through verify.sh's SCRUBBED tool
    # emitter (add_tool), i.e. the plan line itself must literally begin with
    # `export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; `.
    #
    # WHY: /opt/reify-deps/lib is a whole conda prefix that shadows hundreds of
    # system sonames and outranks DT_RUNPATH, so any non-cargo tool inheriting
    # it gets conda libraries substituted underneath it. verify.sh states the
    # rule at its add_tool() definition: "If the line reaches cargo at all, use
    # `add` ... Everything else (shell scripts, npm, git, node) uses `add_tool`".
    # scripts/tree-sitter-freshness.sh is pure shell (sha256sum/shasum/stat/
    # find/touch via scripts/lib.sh) — no cargo, no reify binary — so it is a
    # TOOL line and genuinely wants the scrub, exactly like its neighbour
    # ./scripts/tree-sitter-generate.sh. A '# ld-ok:' marker does not satisfy
    # this case: the scrub itself is the property under assertion.
    #
    # WHY THIS EXISTS IN ADDITION TO tests/infra/test_verify_ld_library_path_scope.sh:
    # that guard ENUMERATES plain-`add` call sites in verify.sh SOURCE and accepts
    # EITHER add_tool() OR a trailing `# ld-ok: <reason>` marker. A future edit
    # could satisfy it by bolting on a marker while silently dropping the scrub.
    # This case pins the SCRUB ITSELF, on emitted plan text, and it is routed from
    # scripts/tree-sitter-freshness.sh (see the routing case below), so it also
    # fires on a task-scope verify that touches only the freshness script.
    assert "LD scrub: scripts/verify.sh exists" test -f "$VERIFY"

    # The literal head every add_tool() line carries. Spelled out here rather
    # than sourced from verify.sh so this file is an INDEPENDENT oracle. The
    # `${VAR-}` form is matched LITERALLY: _LD_SCRUB is single-quoted in
    # verify.sh precisely so the variable NAME, not a host-specific value, lands
    # in the plan and --print-plan stays a hermetic, host-independent oracle.
    local scrub='export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; '

    local action plan cmds
    for action in "${TS_FRESHNESS_ACTIONS[@]}"; do
        ts_capture_verify_plan plan "$action" || continue
        cmds=$(ts_plan_commands "$plan")
        # Control: the generate leaf is an ESTABLISHED add_tool() site. A drift in
        # _LD_SCRUB's spelling then reports here, as "the literal moved", rather
        # than as a false accusation against the freshness leaves.
        assert "verify.sh $action: the control leaf ./scripts/tree-sitter-generate.sh is present" \
            ts_has_a_line_with "$cmds" "./scripts/tree-sitter-generate.sh" \
            "a drift in _LD_SCRUB would be indistinguishable from an unscrubbed freshness leaf"
        assert "verify.sh $action: the control leaf carries the scrub literal this case matches" \
            ts_lines_with_begin_with "$cmds" "./scripts/tree-sitter-generate.sh" "$scrub"
        assert "verify.sh $action: the freshness ensure leaf is LD-scrubbed (add_tool, not add)" \
            ts_lines_with_begin_with "$cmds" "./scripts/tree-sitter-freshness.sh ensure" "$scrub"
        assert "verify.sh $action: the freshness check leaf is LD-scrubbed (add_tool, not add)" \
            ts_lines_with_begin_with "$cmds" "./scripts/tree-sitter-freshness.sh check" "$scrub"
        # Non-vacuity: a plan with no freshness leaf passes the two scrub steps
        # above having asserted nothing.
        assert "verify.sh $action: the plan has a freshness ensure leaf to assert the scrub on" \
            ts_has_a_line_with "$cmds" "./scripts/tree-sitter-freshness.sh ensure" \
            "both leaves are required on every RUN_RUST plan"
        assert "verify.sh $action: the plan has a freshness check leaf to assert the scrub on" \
            ts_has_a_line_with "$cmds" "./scripts/tree-sitter-freshness.sh check" \
            "both leaves are required on every RUN_RUST plan"
    done
}

# ts_assert_freshness_brackets_the_cargo_wave <action>
#
# `ensure` before the first cargo leaf, since a force applied after the compile
# repairs nothing (cargo has already linked the stale archive); `check` after
# the last. Ordering is read as plan_step_index step indices, which never count
# a line above the commands marker or a comment line.
ts_assert_freshness_brackets_the_cargo_wave() {
    local action="$1" plan cmds i_gen i_fresh i_cargo i_check
    ts_capture_verify_plan plan "$action" || return 0
    cmds=$(ts_plan_commands "$plan")

    # `ensure` (self-healing), not bare and not `check` (hard-fail): the merge
    # gate must repair a repairable condition rather than refuse to run.
    assert "verify.sh $action: the plan runs the freshness guard in ensure mode" \
        ts_text_has "$cmds" "./scripts/tree-sitter-freshness.sh ensure"

    i_gen=$(plan_step_index "$plan" 'tree-sitter-generate')
    i_fresh=$(plan_step_index "$plan" 'tree-sitter-freshness')
    i_cargo=$(plan_step_index "$plan" 'cargo ')
    i_check=$(plan_step_index "$plan" 'tree-sitter-freshness\.sh check')
    assert "verify.sh $action: the plan has a tree-sitter-generate leaf" ts_has_step "$i_gen"
    assert "verify.sh $action: the plan has a cargo leaf to order against" ts_has_step "$i_cargo"
    assert "verify.sh $action: freshness ensure comes before the first cargo leaf" \
        ts_step_precedes "$i_fresh" "$i_cargo"

    # The POST-CONDITION leaf (#5629 review round 2). `ensure` only ATTEMPTS
    # the repair: it bumps mtimes and trusts cargo to act on them, and never
    # fails for a condition it believes it fixed. `check` after the cargo wave
    # turns the attempt into an assertion. Required on EVERY RUN_RUST plan,
    # action=test included (#5629 amendment pass): on an action=test plan
    # add_test_passes emits `cargo nextest run --workspace`, which compiles the
    # parser.
    assert "verify.sh $action: the plan has a post-cargo freshness check leaf" \
        ts_has_step "$i_check"
    # Against the LAST cargo leaf, not the first (#5629 review round 3): clippy
    # compiles into a different fingerprint dir than the nextest builds that
    # follow, so a check right after the clippy wave attests an archive no test
    # binary links. An assertion placed before the build would also hard-fail
    # the very staleness `ensure` had just queued a repair for.
    assert "verify.sh $action: no cargo leaf runs after the freshness check" \
        ts_no_cargo_step_after "$plan" "$i_check"
    assert "verify.sh $action: the freshness check comes after the first cargo leaf" \
        ts_step_precedes "$i_cargo" "$i_check"
    # ...and it must be a DIFFERENT leaf from the ensure one, not a rename.
    assert "verify.sh $action: the freshness check is a later leaf than ensure" \
        ts_step_precedes "$i_fresh" "$i_check"
}

# ts_assert_freshness_is_run_rust_guarded
#
# A docs-only scope classifies RUN_RUST=0 and must keep ZERO freshness leaves,
# exactly as the generate leaf is guarded, or every docs-only landing grows a
# command. Then the positive control on the same fixture: a staged Rust file
# classifies RUN_RUST=1 and brings both leaves, so the docs-only result is the
# guard working rather than the classifier idling.
#
# The index is inspected before each plan is read (#5629 review round 4):
# MEASURED with nothing staged, the scope fields all read 0 and the plan has no
# commands at all, so an EMPTY index satisfies the docs-only arm whatever the
# guard does.
ts_assert_freshness_is_run_rust_guarded() {
    local fix plan cmds
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_verify_fixture "$fix" || return 1

    printf 'docs\n' > "$fix/docs/note.md" || return 1
    ts_stage_into_fixture "$fix" docs/note.md "docs-only fixture" || return 1
    ts_capture_fixture_plan plan "docs-only fixture" "$fix" || return 1
    assert "docs-only fixture: the scope classifies RUN_RUST=0" \
        ts_scope_field_is "$plan" RUN_RUST 0
    cmds=$(ts_plan_commands "$plan")
    assert "docs-only fixture: the plan has no freshness leaf (RUN_RUST-guarded like tree-sitter-generate)" \
        ts_text_lacks "$cmds" "tree-sitter-freshness"

    mkdir -p "$fix/crates/probe/src" || return 1
    printf 'pub fn probe() -> u8 {\n    0\n}\n' > "$fix/crates/probe/src/lib.rs" || return 1
    ts_stage_into_fixture "$fix" crates/probe/src/lib.rs "Rust-file fixture" || return 1
    ts_capture_fixture_plan plan "Rust-file fixture" "$fix" || return 1
    assert "Rust-file fixture: staging a Rust file classifies RUN_RUST=1" \
        ts_scope_field_is "$plan" RUN_RUST 1
    cmds=$(ts_plan_commands "$plan")
    assert "Rust-file fixture: the staged-scope plan has the freshness ensure leaf" \
        ts_text_has "$cmds" "./scripts/tree-sitter-freshness.sh ensure"
    assert "Rust-file fixture: the staged-scope plan has the freshness check leaf" \
        ts_text_has "$cmds" "./scripts/tree-sitter-freshness.sh check"
}

test_verify_plan_brackets_the_cargo_wave_with_freshness() {
    # The guard is only worth anything if the gate RUNS it, and runs it in the
    # right place. The generate leaf must still be present for the
    # `tree-sitter parse` CLI consumers, but its position relative to freshness
    # no longer matters: the fingerprint covers tracked files only (#9896).
    # Asserted on the emitted plan, not on verify.sh source text.
    assert "cargo wave: scripts/verify.sh exists" test -f "$VERIFY"
    local action
    for action in "${TS_FRESHNESS_ACTIONS[@]}"; do
        ts_assert_freshness_brackets_the_cargo_wave "$action"
    done
    ts_assert_freshness_is_run_rust_guarded
}

test_each_tree_sitter_artifact_routes_to_its_members() {
    # A guard nothing selects is dead on arrival.
    # scripts/reify_verify/selection.py::select_infra matches the changed-file
    # list against the LEFT column of scripts/verify-pipeline-infra-tests.txt by
    # EXACT path and selects the right column. Without a row per artifact and
    # member, a task-scope verify of an edit to that artifact never runs the
    # member that exercises it.
    local map="$REPO_ROOT/scripts/verify-pipeline-infra-tests.txt"
    assert "routing: scripts/verify-pipeline-infra-tests.txt exists" test -f "$map"

    # <artifact> <member>: every member with a case that exercises the artifact,
    # and for tree_sitter_test_lib.sh every member that sources it, by name: a
    # glob over test_tree_sitter_*.sh would also select the members that do not.
    # test_tree_sitter_tmp_hygiene.sh runs one case of each member that sources the
    # lib, so the lib and each of those members route to it.
    # build_support.rs holds the generation and attestation predicates that
    # build.rs include!s, so an edit to it alone must route too.
    local routes
    routes=$(cat <<'ROUTES'
tree-sitter-reify/build.rs tests/infra/test_tree_sitter_build_rs.sh
tree-sitter-reify/build_support.rs tests/infra/test_tree_sitter_build_rs.sh
tree-sitter-reify/src/scanner.c tests/infra/test_tree_sitter_freshness.sh
scripts/tree-sitter-generate.sh tests/infra/test_tree_sitter_generate_stamp.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_pipeline.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_freshness.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_build_rs.sh
tests/infra/tree_sitter_test_lib.sh tests/infra/test_tree_sitter_freshness.sh
tests/infra/tree_sitter_test_lib.sh tests/infra/test_tree_sitter_generate_stamp.sh
tests/infra/tree_sitter_test_lib.sh tests/infra/test_tree_sitter_build_rs.sh
tests/infra/tree_sitter_test_lib.sh tests/infra/test_tree_sitter_pipeline.sh
tests/infra/tree_sitter_test_lib.sh tests/infra/test_tree_sitter_test_lib.sh
tests/infra/tree_sitter_test_lib.sh tests/infra/test_tree_sitter_tmp_hygiene.sh
tests/infra/test_tree_sitter_freshness.sh tests/infra/test_tree_sitter_tmp_hygiene.sh
tests/infra/test_tree_sitter_generate_stamp.sh tests/infra/test_tree_sitter_tmp_hygiene.sh
tests/infra/test_tree_sitter_build_rs.sh tests/infra/test_tree_sitter_tmp_hygiene.sh
tests/infra/test_tree_sitter_pipeline.sh tests/infra/test_tree_sitter_tmp_hygiene.sh
ROUTES
)
    # <artifact> <member> pairs that must NOT route: no case of the member
    # exercises the artifact, so the row would buy a task-scope verify a member
    # run that proves nothing about the edit.
    local unrouted
    unrouted=$(cat <<'ROUTES'
tree-sitter-reify/build.rs tests/infra/test_tree_sitter_pipeline.sh
tree-sitter-reify/build_support.rs tests/infra/test_tree_sitter_pipeline.sh
tree-sitter-reify/src/scanner.c tests/infra/test_tree_sitter_pipeline.sh
ROUTES
)
    local artifact want
    while read -r artifact want <&3; do
        # A row that points at a path which no longer exists is a silently
        # disabled route: select_infra compares against real changed files, so a
        # rename orphans the row with no other signal.
        assert "routing: the routed artifact $artifact exists" test -f "$REPO_ROOT/$artifact"
        assert "routing: $artifact routes to $want" \
            ts_routing_map_has_row "$map" "$artifact" "$want"
    done 3<<< "$routes"
    while read -r artifact want <&3; do
        assert "routing: $artifact does not route to $want, no case of which exercises it" \
            ts_fails ts_routing_map_has_row "$map" "$artifact" "$want"
    done 3<<< "$unrouted"
}

test_verify_fixture_helper_allocates_no_temp_of_its_own() {
    # The same contract as test_tree_sitter_generate_stamp.sh's
    # test_generate_fixture_helper_allocates_no_temp_of_its_own,
    # for the verify fixture. Its dir must also come out a git repo with docs/:
    # the cases that stage files into it need both.
    local target
    target=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$target'")

    ts_assert_fills_only_given_dir "$target" mk_verify_fixture "$target" || return 1
    assert "mk_verify_fixture copied scripts/verify.sh" test -f "$target/scripts/verify.sh"
    assert "mk_verify_fixture made a docs/ directory" test -d "$target/docs"
    assert "mk_verify_fixture made a git repo" git -C "$target" rev-parse --git-dir
}

# --- Main ---
ts_run_cases \
    test_orchestrator_includes_generation \
    test_hooks_include_generation \
    test_freshness_leaves_are_ld_scrubbed \
    test_verify_plan_brackets_the_cargo_wave_with_freshness \
    test_each_tree_sitter_artifact_routes_to_its_members \
    test_verify_fixture_helper_allocates_no_temp_of_its_own \
    -- "$@"
test_summary
