#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 3766.
# Drift catcher for scripts/verify.sh's --scope staged picker.
#
# verify.sh's scope decision reads only the index (`git diff --cached`, and for
# a staged prd-gate fixture the tracked *.rs and the GUI pins JSON) + the
# declared OCCT-touching crate list (scripts/occt-touching-crates.txt) — it does
# NOT need a real cargo workspace. So each scenario runs in an isolated throwaway
# git repo holding only a verify sandbox (copy_verify_sandbox), and we drive
# it with `--print-plan` (which runs nothing). This keeps the test hermetic
# and, in particular, never mutates the real repository index.
#
# Assertions encode the scope contract:
#   docs/md/yaml only      -> nothing heavy (RUN_RUST=0 RUN_GUI=0)
#   prd-gate .ri fixture   -> nothing heavy, UNLESS a tracked *.rs names it
#                             (the planner derives the coupling, task 5536:
#                             scripts/reify_verify/scope.py::derive_fixture_coupling);
#                             for a rename, the R entry's SOURCE basename counts too
#   gui/src (frontend TS)  -> GUI only, no cargo (RUN_RUST=0 RUN_GUI=1)
#   non-OCCT crate         -> Rust+GUI, NO gated pass (RUN_OCCT_GATE=0)
#   OCCT-touching crate    -> gated + ungated (RUN_OCCT_GATE=1)
#   gui/src-tauri          -> Rust+GUI, OCCT-clean (RUN_OCCT_GATE=0)
#   Cargo.lock / unknown   -> conservative gate (RUN_OCCT_GATE=1)
#   MERGE_HEAD present     -> forces --scope all regardless of stage
#   vitest lane            -> tsc/npm-ci run whenever RUN_GUI=1, but the vitest runner (`gui-vitest-run.sh`)
#                             runs only when RUN_GUI_VITEST=1: a frontend-read
#                             path changed, or the affected-crate closure
#                             reaches reify-gui (or is unavailable) — task 7427
#
# Selective-infra wall: see scripts/reify_verify/selection.py (LONG_LEAF_WALLS) and docs/notes/verify-pipeline-knobs.md, "Selective-infra leaf walls".
#
# This member holds the staged-scope family (Scenarios 1-9, PG-*, PT-*, CT-*,
# CANON-*, DS-*, GEC-*, EX-*) and its --scope branch twins. Its siblings hold
# the rest: test_verify_scope_branch.sh, test_verify_scope_narrowing.sh,
# test_verify_scope_infra_map.sh and test_verify_scope_gui_vitest.sh.
#
# Helpers come from tests/infra/verify_scope_fixture_lib.sh, which defines them
# all and builds nothing when sourced; each helper takes the fixture it acts on
# as its first argument. Source contract pinned by
# tests/infra/test_verify_scope_source_mode.py.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

[ -f "$SCRIPT_DIR/verify_scope_fixture_lib.sh" ] || { echo "ERROR: verify_scope_fixture_lib.sh not found at $SCRIPT_DIR/verify_scope_fixture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/verify_scope_fixture_lib.sh"

trap cleanup EXIT

echo "=== verify.sh scope picker tests ==="

FIX=""
make_fixture FIX
FIX_B=""
make_branch_fixture FIX_B

# ---------------------------------------------------------------------------
# Scenario 1: docs/markdown/yaml only -> nothing heavy
#
# "Nothing heavy" is about CLASSIFICATION (RUN_RUST/RUN_GUI/RUN_OCCT_GATE), and
# that is what this scenario owns. Since task #7831 the staged docs case is no
# longer a ZERO-command plan: select_cited_test_path_gate and, since task #7797,
# select_canonical_config_path_gate each emit one cheap selective-infra leaf for
# any staged change whatever its extension, which is the whole point of those
# gates (see the CT-* and CANON-* families below, which own those signals). The
# count is pinned at exactly two so a future re-escalation of the docs arm still
# reds here.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 1: docs/*.md + *.yaml only -> no Rust, no GUI ---"
plan_for "$FIX" staged docs/note.md config/thing.yaml
assert "docs/yaml-only: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0
assert "docs/yaml-only: exactly two command leaves — the cited-test-path and canonical-config-path gates (tasks #7831, #7797), nothing heavy" \
    test "$(plan_cmdcount)" -eq 2
assert "docs/yaml-only: one leaf IS tests/infra/test_cited_test_paths_resolve.sh" \
    plan_has 'tests/infra/test_cited_test_paths_resolve\.sh'
assert "docs/yaml-only: the other leaf IS tests/infra/test_orchestrator_config_canonical_path.sh" \
    plan_has 'tests/infra/test_orchestrator_config_canonical_path\.sh'

# ---------------------------------------------------------------------------
# Scenario PG-*: PRD-gate .ri fixture classification (task 5536).
#
# The /prd SOP lands a PRD's .md + .capability-manifest.yaml + its .ri probe
# fixtures directly on `main` in ONE commit, gated by hooks/pre-commit ->
# hooks/project-checks -> `verify.sh all --profile debug --scope staged
# --include-infra`. Before 5536 a `tests/prd-gate/fixtures/*.ri` path matched
# no case arm and fell to decide_scope's conservative `*)` catch-all, so a
# docs-landing commit that included fixtures escalated to a full workspace
# nextest run (measured RED baseline: RUN_RUST=1 RUN_GUI=1 RUN_OCCT_GATE=1,
# 16 command leaves) — which is why both 2026-07-25 PRD sessions split their
# fixtures out into implementation tasks instead.
#
# PG-1's staged case is now THREE cheap leaves, not a zero-command plan — the
# PT-* family below (task 6817) owns the PTODO one (PT-1), the CT-* family
# (task #7831) owns the cited-test-path one (CT-1) and the CANON-* family
# (task #7797) owns the canonical-config-path one (CANON-1). None is a
# re-escalation: all are seconds-long hermetic bash, and the assertion that
# no cargo workspace pass appears is what pins that.
# PG-1b's branch case stays zero: task 5125's merge-tier-only PTODO stands
# for --scope branch, which PT-CTRL-BRANCH (beside PG-1b) pins. PG-2..PG-5
# are CONTROLS: green before AND after, they pin the carve-out as narrow and
# never-subtracting, so any later widening has to be a deliberate, reviewed
# act rather than a silent side effect. PG-1b, right after it, is its
# --scope branch twin.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PG-1: docs + manifest + NEW prd-gate .ri fixture -> no heavy checks, THREE cheap leaves (tasks 6817, #7831, #7797) ---"
plan_for "$FIX" staged docs/prds/v0_6/foo.md docs/prds/v0_6/foo.capability-manifest.yaml \
    tests/prd-gate/fixtures/new_prd_fixture.ri
assert "PG-1/docs+fixture: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0
assert "PG-1/docs+fixture: exactly three command leaves — the cheap PTODO, cited-test-path and canonical-config-path gates, not a re-escalation" \
    test "$(plan_cmdcount)" -eq 3
assert "PG-1/docs+fixture: hook still completes in seconds — no cargo nextest --workspace" \
    plan_lacks '(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace'

# ---------------------------------------------------------------------------
# Scenario PG-1b: branch-scope twin of PG-1 (task 5536).
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PG-1b: docs + manifest + NEW prd-gate .ri fixture on a BRANCH -> no heavy checks ---"
plan_for_branch "$FIX_B" docs/prds/v0_6/foo.md docs/prds/v0_6/foo.capability-manifest.yaml \
    tests/prd-gate/fixtures/new_prd_fixture.ri
assert "PG-1b/branch docs+fixture: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0
assert "PG-1b/branch docs+fixture: zero command leaves (empty plan)" \
    test "$(plan_cmdcount)" -eq 0

echo ""
echo "--- Scenario PG-2: Rust-consumed prd-gate fixture -> stays conservative (control, green before AND after) ---"
# geometry_let_selector_consumer.ri is pushed into corpus_files() by
# crates/reify-eval/tests/harness_corpus_gates/eval_invariant_corpus_sweep.rs
# (no line number: the previous cite had already drifted, so a fresh one would
# only re-drift) — it is a runtime input to a compiled test target, so EDITING it
# must keep today's conservative classification even though ADDING an unrelated
# fixture is inert. The planner derives that coupling from the tracked *.rs
# naming the fixture, and the sandbox holds no crate sources, so a committed
# probe *.rs stands in for the real reference.
mkdir -p "$FIX/tests/pg_probe"
printf '// scope probe: a compiled test reads %s\n' tests/prd-gate/fixtures/geometry_let_selector_consumer.ri \
    > "$FIX/tests/pg_probe/coupled_fixture_probe.rs"
git -C "$FIX" add tests/pg_probe/coupled_fixture_probe.rs
git -C "$FIX" commit -q -m "probe: a *.rs naming a prd-gate fixture"
plan_for "$FIX" staged tests/prd-gate/fixtures/geometry_let_selector_consumer.ri
assert "PG-2/coupled fixture: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (a tracked *.rs names it)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

echo ""
echo "--- Scenario PG-3: tests/prd-gate/*.json (non-.ri) -> stays conservative (control) ---"
# The carve-out is tests/prd-gate/fixtures/*.ri, NOT tests/prd-gate/** —
# probe-set JSONs keep the catch-all classification. Widening later must be a
# deliberate act, which this control turns into an explicit test edit.
plan_for "$FIX" staged tests/prd-gate/corpus-probe-set.json
assert "PG-3/probe-set json: RUN_RUST=1 (carve-out is fixtures/*.ri, not tests/prd-gate/**)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1

echo ""
echo "--- Scenario PG-4: examples/**/*.ri -> stays conservative (control) ---"
# The carve-out is path-scoped, not extension-scoped: reify-eval's
# corpus_files() walks examples/ wholesale, so an examples .ri IS a Rust
# test input.
plan_for "$FIX" staged examples/foo/bar.ri
assert "PG-4/examples .ri: RUN_RUST=1 (examples/*.ri is in reify-eval's corpus sweep)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1

echo ""
echo "--- Scenario PG-5: crate change + NEW prd-gate fixture together -> RUN_RUST=1 (control: the arm never subtracts) ---"
# `rust` is a monotone OR accumulator (starts 0, only ever set to 1), so a
# mixed diff can never be masked by the new no-heavy arm.
plan_for "$FIX" staged crates/reify-doc/src/lib.rs tests/prd-gate/fixtures/new_prd_fixture.ri
assert "PG-5/mixed diff: RUN_RUST=1 (monotone accumulator — the fixture arm cannot subtract)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1

# ---------------------------------------------------------------------------
# Scenario PG-RENAME/PG-RENAME-b: the RENAME vector (task 5536 amendment).
#
# `git diff --name-only` prints only a rename's DESTINATION (measured here:
# `git mv a.ri b.ri` yields just `b.ri`, while --name-status shows
# `R100 a.ri b.ri`). So a bare destination-basename exclusion test would let
# `git mv <coupled>.ri <new>.ri` classify no-heavy — breaking the #[test] that
# opens the OLD literal path, on the one route (a hook-gated docs commit on
# `main`) that has no later gate. decide_scope recovers the source side of R
# entries under the carve-out directory; PG-RENAME pins that, PG-RENAME-b pins
# that the recovery does not over-escalate an ordinary uncoupled-fixture
# rename.
#
# Its own fixture: a rename needs its source committed at HEAD, and seeding the
# two sources (and the coupled one's probe *.rs) here keeps them out of
# plan_for's shared FIX tree.
# ---------------------------------------------------------------------------
FIX_PGR=""
make_fixture FIX_PGR
mkdir -p "$FIX_PGR/tests/prd-gate/fixtures"
printf 'seed\n' > "$FIX_PGR/tests/prd-gate/fixtures/geometry_let_selector_consumer.ri"
printf 'seed\n' > "$FIX_PGR/tests/prd-gate/fixtures/uncoupled_probe.ri"
mkdir -p "$FIX_PGR/tests/pg_probe"
printf '// scope probe: a compiled test reads %s\n' tests/prd-gate/fixtures/geometry_let_selector_consumer.ri \
    > "$FIX_PGR/tests/pg_probe/coupled_fixture_probe.rs"
git -C "$FIX_PGR" add tests/prd-gate/fixtures/geometry_let_selector_consumer.ri \
                      tests/prd-gate/fixtures/uncoupled_probe.ri \
                      tests/pg_probe/coupled_fixture_probe.rs
git -C "$FIX_PGR" commit -q -m "seed PG-RENAME sources and the coupled one's probe *.rs"

echo ""
echo "--- Scenario PG-RENAME: git mv of a Rust-consumed fixture -> RUN_RUST=1 (source side recovered from the R entry) ---"
plan_for_staged_rename "$FIX_PGR" tests/prd-gate/fixtures/geometry_let_selector_consumer.ri \
                       tests/prd-gate/fixtures/renamed_probe_v2.ri
assert "PG-RENAME: renaming a coupled fixture still classifies RUN_RUST=1 (destination basename alone would say no-heavy)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1

echo ""
echo "--- Scenario PG-RENAME-b: git mv of an UNCOUPLED fixture -> still no heavy checks (control: recovery does not over-escalate) ---"
plan_for_staged_rename "$FIX_PGR" tests/prd-gate/fixtures/uncoupled_probe.ri \
                       tests/prd-gate/fixtures/uncoupled_probe_v2.ri
assert "PG-RENAME-b: renaming an uncoupled fixture stays RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0

# ---------------------------------------------------------------------------
# Scenario PG-DRIFT-LEDGER / PG-DRIFT-DIR: the coupling premises (task 5536).
#
# A fixture's Rust coupling is derived by the planner from the tracked *.rs
# lines that name it, less those carrying an inline `pg-drift:allow — <reason>`
# (scripts/reify_verify/scope.py::derive_fixture_coupling); its GUI coupling
# from the pins JSON. No list exists to drift. The per-fixture checks (every
# *.rs-referenced fixture runs Rust, every marked one does not, every pinned
# one runs GUI) and the marker's grammar run the planner through the shim in
# the tree-under-test clone: test_verify_scope_record.py::TestDerivedFixtureCoupling.
#
# What stays here is source census, with no planner run:
#
#  PG-DRIFT-LEDGER. The reviewed `pg-drift:allow` mentions are counted, so
#      silently deleting a marked line (or its required reason) is a change
#      this guard notices. The count comes from `| grep … | wc -l` on a PIPE,
#      never from `git grep -c`, which prints `path:count`.
#
#  PG-DRIFT-DIR. The carve-out rests on "nothing globs this directory", which
#      is what makes ADDING a fixture provably inert. A corpus walker
#      (`read_dir("…/tests/prd-gate/fixtures")`, `fixtures_dir.join(name)`,
#      `glob("…/fixtures/*.ri")`, a format!-built path) names the DIRECTORY,
#      never a `<name>.ri` leaf, so the derived coupling would miss every newly
#      added fixture it reads. So: no tracked *.rs may name the directory with
#      a string-literal/format/glob terminator (`"`, `{`, `*`) where the leaf
#      should be. Prose that merely mentions the path (`/// see
#      tests/prd-gate/fixtures/foo.ri`) is untouched. Residual, stated
#      honestly: a path assembled from a non-literal constant is out of reach
#      of any grep. If this fires, the carve-out's premise is void and the
#      planner's prd-gate arm itself has to be re-examined.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PG-DRIFT-LEDGER: the reviewed 'pg-drift:allow' fixture mentions are counted ---"
_PG_ALLOWED_MENTIONS="$(git -C "$REPO_ROOT" grep -h -E "$_PG_FIX_PAT" -- '*.rs' \
    | grep 'pg-drift:allow' | wc -l || true)"
assert "PG-DRIFT-LEDGER: exactly twenty reviewed 'pg-drift:allow' fixture mentions are expected in *.rs (tangent_operand_check_tests.rs x1, the uncoupled-probe sentence; harness_ctor_conformance_survey/render.rs x2, the SYNTHETIC one.ri drift-render inputs; overload.rs + result_combinator_resolution_tests.rs x2, the S-4 witness citations of getar_wildcard_headed_arg_silent.ri, task 8014; sweep_pose_guard_e2e.rs x1, the pose-proxy citation of pnrg_envelope_sweep.ri, task 7248; generic_enum_pattern_binder_tests.rs x1, the structure-param-row mirror of getar_bare_result_annotation_match_panics.ri, task 8013; direction_form_corpus_compile.rs x1, the inline mirror of pnrg_envelope_spline.ri's nested rotate, task 9646; flexure_e2e.rs x1, the inline copy of dcr_material_dimension_correct.ri, task 6941; and eleven citations of fixtures no compiled target reads: inert_objective.rs x2 (dic_min_no_autos, dic_min_unread), objective_conflict.rs x3 (comment-stripped mirrors of dic_min_no_autos, dic_min_unread, dic_min_unconstrained), reify-constraints registry.rs x2 (dic_min_unconstrained), objective_consumption_e2e.rs x2 (dic_min_unconstrained), gui/src-tauri engine_tests.rs x1 (multi_pane_surface, inline mirror), direction_form_corpus_compile.rs x1 (helix_sweep_dep_5342, inline mirror)); found $_PG_ALLOWED_MENTIONS" \
    test "$_PG_ALLOWED_MENTIONS" -eq 20

echo ""
echo "--- Scenario PG-DRIFT-DIR: no tracked *.rs/*.ts walks the fixtures DIRECTORY unreviewed (the carve-out's load-bearing premise) ---"
# A directory-level use materializes the directory path and then appends the
# leaf separately, so the character where a `<name>.ri` leaf should be is a
# string terminator (`"` in Rust, `'` in TS), a format placeholder (`{` for
# Rust's format!, `$` for a TS template literal) or a glob (`*`).
# The class carries `'` as well as `"` because this now sweeps *.ts, where
# single-quoted string literals are the house style (task 6435).
_PG_DIR_PAT='tests/prd-gate/fixtures/?["'"'"'{*$]'
# A directory walk that has been REVIEWED and deliberately accepted carries a
# `pg-drift-dir:allow` marker on its own line, on the PTODO `ptodo:allow` model.
# The marker is required to name a reason, and the grep below drops only lines
# that carry it — so an unreviewed walk still goes RED.
_PG_DIRREF="$(git -C "$REPO_ROOT" grep -n -E "$_PG_DIR_PAT" -- '*.rs' '*.ts' \
    | grep -v 'pg-drift-dir:allow' || true)"
assert "PG-DRIFT-DIR: no *.rs/*.ts names the fixtures directory itself without a reviewed 'pg-drift-dir:allow' marker (an unreviewed walk voids 'adding a fixture is inert' — re-examine the planner's prd-gate arm in scripts/reify_verify/scope.py). Found: ${_PG_DIRREF:-none}" \
    test -z "$_PG_DIRREF"
# The allow-marker must not be a blanket mute: assert the ONE known reviewed
# walk is still present and still marked, so silently deleting the ledger (or
# the marker's reason) is itself a change this guard notices.
_PG_ALLOWED="$(git -C "$REPO_ROOT" grep -h -E "$_PG_DIR_PAT" -- '*.ts' | wc -l)"
assert "PG-DRIFT-DIR: exactly one reviewed *.ts directory walk is expected (the reifyGrammarCorpus ledger); found $_PG_ALLOWED" \
    test "$_PG_ALLOWED" -eq 1
# Non-vacuity for a MUST-BE-EMPTY assertion: an empty result is also exactly
# what a typo'd pattern or pathspec produces. Self-test the pattern against
# synthetic lines — the four directory-level idioms must match, and the two
# benign forms (a well-formed leaf reference, a prose mention) must not.
assert "PG-DRIFT-DIR: pattern self-test — all 7 directory-walk idioms match, Rust and TS (guard is not vacuous)" \
    test "$(printf '%s\n' \
        'let d = Path::new("tests/prd-gate/fixtures");' \
        'let p = base.join("../../tests/prd-gate/fixtures/");' \
        'let p = format!("{}/tests/prd-gate/fixtures/{}", root, name);' \
        'for e in glob("tests/prd-gate/fixtures/*.ri") {}' \
        "const CORPUS_ROOTS = ['examples', 'tests/prd-gate/fixtures'];" \
        "readdirSync(join(REPO_ROOT, 'tests/prd-gate/fixtures'))" \
        'const d = `${repoRoot}/tests/prd-gate/fixtures/${name}`;' \
        | grep -c -E "$_PG_DIR_PAT" || true)" -eq 7
assert "PG-DRIFT-DIR: pattern self-test — a <name>.ri leaf (Rust or TS) and a prose mention do NOT match (no nuisance RED)" \
    test "$(printf '%s\n' \
        'let p = root.join("../../tests/prd-gate/fixtures/geometry_let_selector_consumer.ri");' \
        '/// see tests/prd-gate/fixtures/stdlib_ns_mode_member.ri).' \
        "  'tests/prd-gate/fixtures/arrow_type.ri'," \
        '// the tests/prd-gate/fixtures directory holds probe data' \
        | grep -c -E "$_PG_DIR_PAT" || true)" -eq 0

# PG-DRIFT-GUI (every JSON-pinned fixture runs GUI) is test_verify_scope_record.py::TestDerivedFixtureCoupling.

# ---------------------------------------------------------------------------
# Scenario PT-*: cheap PTODO gate on the hook-gated --scope staged path
# (task 6817).
#
# PG-1 (above) pins that a staged, uncoupled tests/prd-gate/fixtures/*.ri
# keeps RUN_RUST=0 RUN_GUI=0 RUN_OCCT_GATE=0 — task 5536's win. But
# hooks/pre-commit -> hooks/project-checks is the ONLY production caller of
# `--scope staged`, and until this task that classification produced a
# ZERO-command plan: `verify.sh all --profile debug --scope staged
# --include-infra --print-plan` on such a fixture emitted no command leaves
# at all ("nothing to verify (action=all scope=staged) — no commands in
# plan", measured on branch tip 9c1bed42a7). That gap is why 108d1d9226's
# phantom-tracking marker landed on `main` and reddened post-merge
# verification for every task until 9ebebcec22 reworded it: the PTODO ratchet
# (tests/infra/test_reify_audit_ptodo.sh) that would have caught it lives only
# in the MERGE-tier run_all.sh pool (task 5125), and a hook-gated main commit
# is not a merge.
#
# PT-1 is the user-observable signal: the hook-gated path
# must also run the cheap PTODO ratchet as its own selective-infra leaf,
# alongside — not instead of — 5536's no-heavy-checks classification.
# PT-1-vacuity guards the emitted loop's `[ -f "$_vt" ] || continue` from
# silently no-op'ing on a selected path that doesn't resolve (mirrors
# test_verify_scope_infra_map.sh's VS-coverage).
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-1: staged uncoupled prd-gate .ri fixture -> cheap PTODO gate leaf emitted ---"
plan_for "$FIX" staged tests/prd-gate/fixtures/new_prd_fixture.ri
assert "PT-1: plan contains tests/infra/test_reify_audit_ptodo.sh selective leaf" \
    plan_has 'tests/infra/test_reify_audit_ptodo\.sh'
assert "PT-1: leaf runs through the selective-infra timeout+bash loop shape" \
    plan_has 'test_reify_audit_ptodo.*timeout.*bash'
assert "PT-1: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0 unchanged (gate ADDED, not a re-escalation)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0
assert "PT-1: still no cargo test/nextest workspace pass (5536's win preserved)" \
    plan_lacks '(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace'
assert "PT-1: still no cargo clippy (5536's win preserved)" \
    plan_lacks 'cargo clippy'

echo ""
echo "--- Scenario PT-1-vacuity: the selected ptodo gate path resolves in the repo (mirrors test_verify_scope_infra_map.sh's VS-coverage) ---"
assert "PT-1-vacuity: tests/infra/test_reify_audit_ptodo.sh exists (the emitted loop's [ -f ] guard would otherwise silently no-op)" \
    test -f "$REPO_ROOT/tests/infra/test_reify_audit_ptodo.sh"

# ---------------------------------------------------------------------------
# Scenario PT-DRIFT: the extension list in
# scripts/reify_verify/selection.py::PTODO_SWEPT_EXTENSIONS is a DERIVED COPY
# of reify-audit's swept-extension set (crates/reify-audit/src/ptodo.rs::SWEPT_EXTENSIONS,
# the table is_swept_ext looks paths up in). This scenario
# re-derives the set from that table's SOURCE on every infra run and
# asserts every derived member fires the gate (same derive-from-source idiom
# as PG-DRIFT / PG-DRIFT-GUI above): it goes RED if is_swept_ext gains an
# extension the copy lacks. The reverse direction (the copy keeping an
# extension is_swept_ext drops) is asserted by
# tests/infra/test_verify_selector_copies.py's
# test_no_unswept_extension_selects_the_ptodo_gate.
#
# `docs/pt_probe.<ext>` is used because docs/* is a no-heavy-checks path arm
# for EVERY extension (Scenario 1 above), which isolates the extension rule
# from path classification: any gate leaf seen here can only come from
# the PTODO selector's own extension test.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-DRIFT: every is_swept_ext-derived extension fires the cheap PTODO gate under docs/* ---"
_PT_EXTS="$(sed -n '/^const SWEPT_EXTENSIONS/,/^];/p' "$REPO_ROOT/crates/reify-audit/src/ptodo.rs" \
    | grep -o '("\.[a-z]*",' | sed 's/("\.\([a-z]*\)",/\1/' | sort -u)" || true
# Non-empty FIRST: a renamed/reshaped SWEPT_EXTENSIONS or a broken sed range
# must fail loudly here rather than vacuously pass an empty loop (`|| true`
# above keeps an empty scrape from aborting the run under pipefail before
# this assert can name it).
assert "PT-DRIFT: derived swept-extension set is NON-EMPTY (guard is not vacuous)" \
    test -n "$_PT_EXTS"
while IFS= read -r _pt_ext; do
    [ -n "$_pt_ext" ] || continue
    plan_for "$FIX" staged "docs/pt_probe.$_pt_ext"
    assert "PT-DRIFT: docs/pt_probe.$_pt_ext -> cheap PTODO gate leaf emitted (is_swept_ext-derived extension)" \
        plan_has 'tests/infra/test_reify_audit_ptodo\.sh'
done <<< "$_PT_EXTS"

# ---------------------------------------------------------------------------
# Scenario PT-CASE: pins the bash `${_f,,}` case-fold in select_cheap_ptodo_gate
# against is_swept_ext's `path.to_lowercase()` — an uppercase extension must
# still fire the gate.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-CASE: staged uppercase .RI still fires the cheap PTODO gate (case-fold parity with is_swept_ext) ---"
plan_for "$FIX" staged tests/prd-gate/fixtures/Probe.RI
assert "PT-CASE: plan contains tests/infra/test_reify_audit_ptodo.sh (case-insensitive match)" \
    plan_has 'tests/infra/test_reify_audit_ptodo\.sh'

# ---------------------------------------------------------------------------
# Scenario PT-CTRL-DOCS: fence re-asserting Scenario 1's shape under the new
# rule — a genuinely non-swept docs landing must not gain the PTODO leaf.
# Control for the PTODO half.
#
# The COUNT half moved with tasks #7831 and #7797: select_cited_test_path_gate
# and select_canonical_config_path_gate fire on any staged change, so this plan
# now carries exactly two leaves — and pinning them as those two is what keeps
# this a control for the PTODO extension rule rather than a bare count that any
# future leaf would satisfy.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-CTRL-DOCS: non-swept docs/*.md + *.yaml gains NO PTODO leaf (control, green before AND after) ---"
plan_for "$FIX" staged docs/note.md config/thing.yaml
assert "PT-CTRL-DOCS: plan lacks the cheap PTODO gate leaf (neither extension is reify-audit-swept)" \
    plan_lacks 'tests/infra/test_reify_audit_ptodo\.sh'
assert "PT-CTRL-DOCS: exactly two command leaves, the cited-test-path and canonical-config-path gates (5536's no-heavy-checks win is preserved)" \
    test "$(plan_cmdcount)" -eq 2
assert "PT-CTRL-DOCS: one leaf is tests/infra/test_cited_test_paths_resolve.sh, not a re-escalation" \
    plan_has 'tests/infra/test_cited_test_paths_resolve\.sh'
assert "PT-CTRL-DOCS: the other leaf is tests/infra/test_orchestrator_config_canonical_path.sh, not a re-escalation" \
    plan_has 'tests/infra/test_orchestrator_config_canonical_path\.sh'

# ---------------------------------------------------------------------------
# Scenario PT-CTRL-BRANCH: per-task --scope branch lanes are untouched by the
# cheap PTODO gate (task 6817's selector is keyed on SCOPE=staged only — task
# 5125's merge-tier-only PTODO stands deliberately for branch scope).
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-CTRL-BRANCH: staged->branch twin of PT-1 -> NO cheap PTODO gate leaf, still zero command leaves (control) ---"
plan_for_branch "$FIX_B" tests/prd-gate/fixtures/new_prd_fixture.ri
assert "PT-CTRL-BRANCH: plan lacks the cheap PTODO gate leaf (task 5125's merge-tier-only PTODO stands for --scope branch; the merge gate remains the authority there)" \
    plan_lacks 'tests/infra/test_reify_audit_ptodo\.sh'
assert "PT-CTRL-BRANCH: still zero command leaves (--scope branch is untouched by task 6817)" \
    test "$(plan_cmdcount)" -eq 0

# ---------------------------------------------------------------------------
# Scenarios PT-RATCHET-*: the EMITTER half of REIFY_PTODO_RATCHET_REQUIRED
# (task 7006).
#
# The cheap gate PT-1 pins can still exit GREEN with the ratchet unrun. On the
# hook-gated --scope staged path REIFY_AUDIT_NO_COLD_BUILD is deliberately
# unset, so reify_audit_guard degrades to mode=rebuild; when that rebuild is a
# no-op against an on-disk mtime older than the last crates/reify-audit commit
# the guard returns 125 with the binary still executable, and
# test_reify_audit_ptodo.sh sets RATCHET_SKIP=1 — dropping scenarios (a)+(b),
# the fingerprint ratchet this selector exists to run, while the surviving
# (c)-(g) hard gate (High-severity only, where phantom-tracking is MEDIUM)
# still exits 0. The leaf therefore carries REIFY_PTODO_RATCHET_REQUIRED=1,
# under which that file refuses instead of skipping.
#
# A .py path is used because it is BOTH is_swept_ext-swept (so
# select_cheap_ptodo_gate fires) AND has a row in
# scripts/verify-pipeline-infra-tests.txt (so select_infra_tests emits a
# SECOND, sibling selective-infra leaf into the same plan). One capture
# therefore carries both the armed leaf and an un-armed sibling, which is what
# makes PT-RATCHET-SCOPE non-vacuous by construction.
#
# Each scenario extracts its leaf and asserts NON-EMPTINESS FIRST (the _E_LEAF
# idiom from test_infra_git_env_isolation.sh Section E): a capture that
# produced no leaf must fail loudly rather than pass a content pin by accident.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-RATCHET-REQ: staged swept .py -> ptodo gate leaf carries REIFY_PTODO_RATCHET_REQUIRED=1 ---"
plan_for "$FIX" staged scripts/prd-capability-check.py
# `|| true`: under `set -euo pipefail` a no-match grep would abort the suite
# before the vacuity assertion below could report the empty capture.
_PT_REQ_LEAF="$(printf '%s\n' "$PLAN_OUT" | grep 'test_reify_audit_ptodo\.sh' | head -1)" || true
assert "PT-RATCHET-REQ-vacuity: a ptodo gate leaf was captured (content pins below are not vacuous)" \
    test -n "$_PT_REQ_LEAF"
assert "PT-RATCHET-REQ: the ptodo gate leaf carries REIFY_PTODO_RATCHET_REQUIRED=1 (a skipped ratchet is a hard failure on the main-landing gate)" \
    bash -c 'printf "%s\n" "$1" | grep -qF "REIFY_PTODO_RATCHET_REQUIRED=1"' _ "$_PT_REQ_LEAF"

echo ""
echo "--- Scenario PT-RATCHET-SCOPE: the knob is PER-LEAF, not ambient across selected infra tests ---"
# Same capture as PT-RATCHET-REQ. The sibling leaf comes from the .py path's
# verify-pipeline-infra-tests.txt row, so both leaves exist in ONE plan and the
# contrast cannot be an artifact of two different runs. This is the assertion
# that stops a future edit from exporting the knob ahead of the emission loop,
# which would arm it for EVERY selected infra test — the ambient-leak failure
# the REIFY_INFRA_SUITE_ACTIVE rationale at verify.sh's emission site argues
# against.
_PT_SIB_LEAF="$(printf '%s\n' "$PLAN_OUT" | grep 'test_prd_capability_check' | head -1)" || true
assert "PT-RATCHET-SCOPE-vacuity: the sibling selective-infra leaf was captured (the .py infra-map row fired)" \
    test -n "$_PT_SIB_LEAF"
assert "PT-RATCHET-SCOPE: the sibling leaf does NOT carry REIFY_PTODO_RATCHET_REQUIRED (per-leaf, not exported across the loop)" \
    bash -c '! printf "%s\n" "$1" | grep -qF "REIFY_PTODO_RATCHET_REQUIRED"' _ "$_PT_SIB_LEAF"

echo ""
echo "--- Scenario PT-RATCHET-DRIFT: the emitted knob name is the one the reader honours ---"
# The knob is a contract split across two files pinned by two DIFFERENT tests:
# this one pins what verify.sh emits, test_reify_audit_ptodo_budget_skip.sh
# pins what tests/infra/test_reify_audit_ptodo.sh honours. A rename touching
# only one side leaves BOTH green while the staged gate silently stops
# requiring the ratchet — the same silent-hole class task 7006 exists to
# close, one level up. So derive the name from the emitted leaf rather than
# hand-writing it here, exactly as PT-DRIFT above re-derives the swept-extension
# set from is_swept_ext's source.
#
# The pin matches the READER FORM `${NAME:-`, not a bare mention of the name.
# That file names the knob several times in prose (its header floor block, the
# enforcement point's own comment, the refusal diagnostic), so a bare `grep -q
# "$_PT_REQ_VAR"` is satisfied by a COMMENT — a rename that moved the `if` but
# left any stale mention behind would keep this green while the emitter and the
# reader had silently diverged, which is precisely what this scenario exists to
# catch. Pinning the parameter expansion is not a wording pin: that file runs
# under `set -u`, where reading an unset knob without a `:-` default is a hard
# error, so the default form is structural rather than stylistic.
_PT_REQ_VAR="$(printf '%s\n' "$_PT_REQ_LEAF" | grep -o 'REIFY_[A-Z0-9_]*=' | head -1 | sed 's/=$//')" || true
assert "PT-RATCHET-DRIFT-vacuity: an env-assignment token was derived from the emitted leaf" \
    test -n "$_PT_REQ_VAR"
assert "PT-RATCHET-DRIFT: tests/infra/test_reify_audit_ptodo.sh READS the emitted knob name (\${$_PT_REQ_VAR:-...}), not merely mentions it" \
    bash -c 'grep -qF "\${$1:-" "$2/tests/infra/test_reify_audit_ptodo.sh"' _ "$_PT_REQ_VAR" "$REPO_ROOT"

# ---------------------------------------------------------------------------
# Scenario PT-RATCHET-BRANCH: the ratchet-required knob is armed for the
# main-landing gate ONLY, never for a per-task --scope branch lane (task 7006).
#
# A swept .py with an infra-map row, so a selective-infra leaf IS emitted under
# --scope branch and the pin cannot pass merely because the plan is empty.
# Rationale for the asymmetry: on a task branch, guard rc 125 with a PRESENT
# binary is still reachable, because a FAILED rebuild leaves the older binary
# executable (since #7691 a successful no-op rebuild of cargo's own artifact
# returns 0, so a stamped warm-lane target/ alone no longer lands there).
# Arming the knob on branch scope would turn that failed rebuild into a hard
# RED on the lane; the hook-gated --scope staged path is different in kind,
# being the last gate before a commit lands on main.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-RATCHET-BRANCH: staged->branch twin of PT-RATCHET-REQ -> no ratchet-required knob anywhere in the plan (control) ---"
plan_for_branch "$FIX_B" scripts/prd-capability-check.py
_PT_BR_LEAF="$(printf '%s\n' "$PLAN_OUT" | grep 'test_prd_capability_check' | head -1)" || true
assert "PT-RATCHET-BRANCH-vacuity: a selective-infra leaf WAS emitted under --scope branch (the negative pin below is not vacuous)" \
    test -n "$_PT_BR_LEAF"
assert "PT-RATCHET-BRANCH: NO plan line carries REIFY_PTODO_RATCHET_REQUIRED (a FAILED rebuild still reaches rc-125-with-present-binary on a task branch, and a hard refusal would red that lane)" \
    plan_lacks 'REIFY_PTODO_RATCHET_REQUIRED'

# ---------------------------------------------------------------------------
# Scenario PT-RATCHET-FUTUREROW: the branch-scope guard inside
# selected_infra_leaf_env, exercised on the one input that actually reaches it.
#
# PT-RATCHET-BRANCH above is a whole-plan negative, and it passes for the
# uninteresting reason: under --scope branch nothing produces the ptodo glob
# token at all, so the helper's matching case arm is never entered. The arm
# exists SOLELY for the case its own comment describes — a future
# verify-pipeline-infra-tests.txt row mapping some artifact to that exact path,
# which would feed the token to the helper under branch scope — and until that
# row exists, no capture in this file distinguishes "the arm declines to arm
# the knob" from "the arm aborts verify.sh outright". Those are not the same
# outcome: the helper's output is consumed by a plain assignment under
# `set -euo pipefail`, so an arm whose last command is a FALSE test returns 1,
# takes the enclosing function and the whole script down with it, and emits no
# plan at all.
#
# So simulate the row. The fixture's map is a copy, and it is committed on the
# fixture's main BEFORE the capture (rather than left dirty in the working
# tree) because --scope branch diffs merge-base(main, HEAD) against the WORKING
# TREE: a dirty map would enter the changed-file set and select its own guard
# glob, muddying the capture. The artifact is the same crates/reify-doc path
# test_verify_scope_branch.sh's Scenario B2 uses, so its scope classification
# is already pinned there.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-RATCHET-FUTUREROW: a mapped infra-map row for the ptodo path under --scope branch -> un-armed leaf, not an aborted plan ---"
_PT_FR_MAP="scripts/verify-pipeline-infra-tests.txt"
printf 'crates/reify-doc/src/lib.rs\ttests/infra/test_reify_audit_ptodo.sh\n' >> "$FIX_B/$_PT_FR_MAP"
git -C "$FIX_B" add "$_PT_FR_MAP"
git -C "$FIX_B" commit -q -m "simulated future infra-map row"
plan_for_branch "$FIX_B" crates/reify-doc/src/lib.rs
git -C "$FIX_B" reset --hard -q HEAD~1
_PT_FR_LEAF="$(printf '%s\n' "$PLAN_OUT" | grep 'test_reify_audit_ptodo\.sh' | head -1)" || true
assert "PT-RATCHET-FUTUREROW-vacuity: the mapped row DID emit a ptodo leaf under --scope branch (so the helper's case arm was really entered, and the plan is not empty)" \
    test -n "$_PT_FR_LEAF"
assert "PT-RATCHET-FUTUREROW: that leaf is UN-ARMED (the branch-scope guard declines gracefully; it must not abort the plan)" \
    bash -c '! printf "%s\n" "$1" | grep -qF "REIFY_PTODO_RATCHET_REQUIRED"' _ "$_PT_FR_LEAF"

# ---------------------------------------------------------------------------
# Scenarios CT-*: the cited-test-path gate on the hook-gated --scope staged
# path (task #7831).
#
# tests/infra/test_cited_test_paths_resolve.sh — prose naming a
# `crates/<crate>/tests/**/*.rs` file must name a path that still resolves —
# ran ONLY in the merge-tier run_all.sh pool. hooks/pre-commit ->
# hooks/project-checks runs `--scope staged` with DF_VERIFY_ROLE unset (so the
# role defaults to `task`), and a docs-only stage classifies inert
# (RUN_RUST=0) — both of the pool block's preconditions fail. That is a PATH
# ASYMMETRY, not merely latency: a writer whose only landing path is a
# hook-gated commit on `main` could mint content that passed its OWN gate and
# then failed the whole-tree gate for everybody else. Commit f7b607527e (an
# unattended nightly trickle) landed a stale citation at 03:20:36 having
# passed its own hook, and every merge for the next 8 hours failed on it.
#
# CT-1 is the user-observable signal, and it is deliberately posed on a
# NON-CODE stage (a docs/*.md plus a *.yaml): that is the exact shape that
# escaped, and it is precisely the shape select_cheap_ptodo_gate's extension
# filter is built NOT to fire on (PT-CTRL-DOCS above pins that contrast).
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario CT-1: staged docs/*.md + *.yaml (the f7b607527e shape) -> cited-test-path gate leaf emitted ---"
plan_for "$FIX" staged docs/nightly_note.md docs/legibility/ct_probe.yaml
assert "CT-1: plan contains the tests/infra/test_cited_test_paths_resolve.sh selective leaf" \
    plan_has 'tests/infra/test_cited_test_paths_resolve\.sh'
assert "CT-1: leaf runs through the selective-infra timeout+bash loop shape" \
    plan_has 'test_cited_test_paths_resolve.*timeout.*bash'
assert "CT-1: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0 unchanged (gate ADDED, not a re-escalation)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0
assert "CT-1: no cargo test/nextest workspace pass (the gate is hermetic bash — 0.76s of scan inside an 11-18s leaf)" \
    plan_lacks '(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace'
assert "CT-1: no cargo clippy" plan_lacks 'cargo clippy'

echo ""
echo "--- Scenario CT-1-vacuity: the selected gate path resolves in the repo (mirrors PT-1-vacuity) ---"
assert "CT-1-vacuity: tests/infra/test_cited_test_paths_resolve.sh exists (the emitted loop's [ -f ] guard would otherwise silently no-op)" \
    test -f "$REPO_ROOT/tests/infra/test_cited_test_paths_resolve.sh"

# ---------------------------------------------------------------------------
# Scenario CT-CTRL-BRANCH: the staged->branch twin of CT-1. task #7831's
# selector is keyed on SCOPE=staged only, and that narrowness is the POINT,
# not an oversight: what #7831 closes is a PATH ASYMMETRY, and a --scope
# branch lane has no asymmetry to close — a task branch reaches `main` through
# the merge tier, where run_all.sh runs this gate wholesale, so a stale
# citation introduced on a branch already fails at that branch's OWN merge.
# Only the hook-gated `git commit` on `main` had no later gate.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario CT-CTRL-BRANCH: staged->branch twin of CT-1 -> NO cited-test-path gate leaf (control) ---"
plan_for_branch "$FIX_B" docs/ct_branch_probe.md
assert "CT-CTRL-BRANCH: plan lacks the cited-test-path gate leaf (--scope branch keeps the merge tier as the authority)" \
    plan_lacks 'tests/infra/test_cited_test_paths_resolve\.sh'
assert "CT-CTRL-BRANCH: still zero command leaves (--scope branch is untouched by task #7831)" \
    test "$(plan_cmdcount)" -eq 0

# ---------------------------------------------------------------------------
# Scenario CT-EXTLESS: the single cheapest assertion that kills the whole
# extension-filter class. A path with NO extension at all cannot be expressed
# by any `case "$_f" in *.md|*.yaml|…)` allowlist, so this one probe reds the
# moment someone adds one — whatever extensions they chose to include.
#
# hooks/project-checks is a real tracked extension-less path AND is itself a
# plausible carrier of a `crates/<c>/tests/<u>.rs` citation, so the probe is
# representative rather than synthetic.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario CT-EXTLESS: a staged EXTENSION-LESS file still fires the gate ---"
plan_for "$FIX" staged hooks/ct-probe-hook
assert "CT-EXTLESS: extension-less staged path still emits the cited-test-path gate leaf (no allowlist can match it)" \
    plan_has 'tests/infra/test_cited_test_paths_resolve\.sh'

# ---------------------------------------------------------------------------
# Scenario CT-CORPUS-DRIFT: the ANTI-ALLOWLIST ratchet — the analogue of
# PT-DRIFT, for a selector that deliberately has NO set to mirror.
#
# select_cheap_ptodo_gate sits earlier in verify.sh and DOES filter by
# extension, so the standing hazard is a reader who "helpfully" mirrors that
# filter into the trigger the staged gates share — most likely
# select_staged_whole_tree_gate, where CT-EXTLESS and CANON-EXTLESS both catch
# it. It would be a coverage hole, not an optimisation: the scan is
# extension-agnostic by construction, and says so —
# cited_test_path_citations in tests/infra/cited-test-path-lib.sh (cited by
# FUNCTION NAME, not line, since a line cite into another file re-rots on
# every edit to it), "NO EXTENSION FILTER. Extension-agnosticism is the
# ABSENCE of a filter, not an allowlist".
#
# So the extension set is RE-DERIVED from the live citation corpus on every
# infra run — the same derive-from-source idiom as PT-DRIFT and
# test_verify_scope_branch.sh's PDIAG-DRIFT —
# and every member must fire the gate. An allowlist added to the selector reds
# here on whichever extension it forgot; one that happened to cover today's
# whole corpus reds the day the corpus gains its next member. Unlike PT-DRIFT
# this is not one-directional-by-necessity: there is no reverse list to drift.
#
# Deriving through the lib rather than re-running its regex here is deliberate
# — a third copy of CITED_TEST_PATH_REGEX is exactly the drift this guard
# exists to prevent (SPOT).
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario CT-CORPUS-DRIFT: every extension the live citation corpus carries fires the gate ---"
# shellcheck source=tests/infra/cited-test-path-lib.sh
source "$SCRIPT_DIR/cited-test-path-lib.sh"
_CT_EXTS="$(cited_test_path_citations "$REPO_ROOT" \
    | cut -f1 \
    | sed -n 's/.*\.\([A-Za-z0-9]\{1,8\}\)$/\1/p' \
    | sort -u)"
# Non-empty FIRST: a renamed/reshaped cited_test_path_citations, or a scan
# that silently stopped matching, must fail loudly here rather than vacuously
# pass an empty loop (the PT-DRIFT idiom).
assert "CT-CORPUS-DRIFT: derived citation-corpus extension set is NON-EMPTY (guard is not vacuous)" \
    test -n "$_CT_EXTS"
while IFS= read -r _ct_ext; do
    [ -n "$_ct_ext" ] || continue
    # docs/* is a no-heavy-checks path arm for EVERY extension (Scenario 1),
    # which isolates the extension rule from path classification exactly as
    # PT-DRIFT's docs/pt_probe.<ext> does: a gate leaf seen here can only come
    # from select_staged_whole_tree_gate's own (absent) extension test.
    plan_for "$FIX" staged "docs/ct_probe.$_ct_ext"
    assert "CT-CORPUS-DRIFT: docs/ct_probe.$_ct_ext -> cited-test-path gate leaf emitted (corpus-derived extension)" \
        plan_has 'tests/infra/test_cited_test_paths_resolve\.sh'
done <<< "$_CT_EXTS"

# ---------------------------------------------------------------------------
# Scenario CT-MERGE-SUPPRESSED: exactly-once (INV-5). Under DF_VERIFY_ROLE=merge
# this file is run WHOLESALE by the run_all.sh pool, so the selective leaf must
# not also fire. Two independent mechanisms produce that — the merge role
# forces --scope all (contract C2), which empties CHANGED_FILES_RAW and makes
# the selector return early, and the selective emission block is itself
# role-suppressed — and this scenario pins the OUTCOME rather than either
# mechanism, so a refactor of either one still has to keep the leaf away.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario CT-MERGE-SUPPRESSED: DF_VERIFY_ROLE=merge emits NO selective cited-test-path leaf ---"
plan_for_staged_role "$FIX" merge docs/ct_merge_probe.md
assert "CT-MERGE-SUPPRESSED-vacuity: the merge-role plan was captured (the negative pin below is not vacuous)" \
    test -n "$PLAN_OUT"
assert "CT-MERGE-SUPPRESSED: no selective tests/infra/test_cited_test_paths_resolve.sh leaf (run_all.sh owns it wholesale there)" \
    plan_lacks 'test_cited_test_paths_resolve'

# ---------------------------------------------------------------------------
# Scenarios CANON-*: the canonical-config-path gate on the hook-gated --scope
# staged path (task #7797), the sibling of CT-* above.
#
# tests/infra/test_orchestrator_config_canonical_path.sh (task 5242) part (B)
# is a repo-wide absence invariant with no grandfather baseline: any tracked
# line naming the legacy top-level orchestrator config reds it. Everything
# still in charter gets landing-path parity (landing-contract §3 R3,
# docs/legibility/landing-contract.md), so a hook-gated commit on `main` must
# run it; CT-1 owns the shared rationale, and these scenarios pin only that
# this leaf rides the same trigger.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario CANON-1: staged plans/*.md + docs/legibility/*.yaml (the census-commit shape) -> canonical-config-path gate leaf emitted ---"
plan_for "$FIX" staged plans/canon_census_probe.md docs/legibility/canon_probe.yaml
assert "CANON-1: plan contains the tests/infra/test_orchestrator_config_canonical_path.sh selective leaf" \
    plan_has 'tests/infra/test_orchestrator_config_canonical_path\.sh'
assert "CANON-1: leaf runs through the selective-infra timeout+bash loop shape" \
    plan_has 'test_orchestrator_config_canonical_path.*timeout.*bash'
for canon_field in RUN_RUST RUN_GUI RUN_OCCT_GATE; do
    assert "CANON-1: scope decision keeps $canon_field at 0 (gate ADDED, not a re-escalation)" \
        test "$(plan_header_field "$PLAN_OUT" scope "$canon_field")" = 0
done
assert "CANON-1: no cargo test/nextest workspace pass (the gate is hermetic bash — no cargo, no npm)" \
    plan_lacks '(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace'
assert "CANON-1: no cargo clippy" plan_lacks 'cargo clippy'

echo ""
echo "--- Scenario CANON-1-vacuity: the selected gate path resolves in the repo (mirrors CT-1-vacuity) ---"
assert "CANON-1-vacuity: tests/infra/test_orchestrator_config_canonical_path.sh exists (the emitted loop's [ -f ] guard would otherwise silently no-op)" \
    test -f "$REPO_ROOT/tests/infra/test_orchestrator_config_canonical_path.sh"

# ---------------------------------------------------------------------------
# Scenario CANON-CTRL-BRANCH: the staged->branch twin of CANON-1. A task branch
# reaches `main` through the merge tier, where run_all.sh runs this file
# wholesale, so --scope branch has no path asymmetry to close (CT-CTRL-BRANCH
# above argues it in full).
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario CANON-CTRL-BRANCH: staged->branch twin of CANON-1 -> NO canonical-config-path gate leaf (control) ---"
plan_for_branch "$FIX_B" docs/canon_branch_probe.md
assert "CANON-CTRL-BRANCH: plan lacks the canonical-config-path gate leaf (--scope branch keeps the merge tier as the authority)" \
    plan_lacks 'tests/infra/test_orchestrator_config_canonical_path\.sh'
assert "CANON-CTRL-BRANCH: still zero command leaves (--scope branch is untouched by task #7797)" \
    test "$(plan_cmdcount)" -eq 0

# CANON-CONFIG: dark-factory-orchestrator.yaml is classified inert (RUN_RUST=0)
# and its one infra-map row (knob parity) reads the verify_env block with awk,
# so on a hook-gated commit nothing parses it as YAML; part (A) of the gate does.
echo ""
echo "--- Scenario CANON-CONFIG: staged dark-factory-orchestrator.yaml alone (the part (A) subject) -> gate leaf emitted ---"
plan_for "$FIX" staged dark-factory-orchestrator.yaml
assert "CANON-CONFIG: staging the canonical config itself emits the canonical-config-path gate leaf" \
    plan_has 'tests/infra/test_orchestrator_config_canonical_path\.sh'

# CANON-EXTLESS: same single-probe kill of the extension-filter class as
# CT-EXTLESS — no `case` allowlist can match an extension-less path.
echo ""
echo "--- Scenario CANON-EXTLESS: a staged EXTENSION-LESS file still fires the gate ---"
plan_for "$FIX" staged hooks/canon-probe-hook
assert "CANON-EXTLESS: extension-less staged path still emits the canonical-config-path gate leaf (no allowlist can match it)" \
    plan_has 'tests/infra/test_orchestrator_config_canonical_path\.sh'

# CANON-MERGE-SUPPRESSED: exactly-once (INV-5), CT-MERGE-SUPPRESSED's twin —
# under DF_VERIFY_ROLE=merge run_all.sh runs this file wholesale.
echo ""
echo "--- Scenario CANON-MERGE-SUPPRESSED: DF_VERIFY_ROLE=merge emits NO selective canonical-config-path leaf ---"
plan_for_staged_role "$FIX" merge docs/canon_merge_probe.md
assert "CANON-MERGE-SUPPRESSED-vacuity: the merge-role plan was captured (the negative pin below is not vacuous)" \
    test -n "$PLAN_OUT"
assert "CANON-MERGE-SUPPRESSED: no selective tests/infra/test_orchestrator_config_canonical_path.sh leaf (run_all.sh owns it wholesale there)" \
    plan_lacks 'test_orchestrator_config_canonical_path'

# ---------------------------------------------------------------------------
# Scenario 2: gui/src frontend TS -> GUI only, no cargo
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 2: gui/src/*.ts -> GUI only (Rust skipped) ---"
plan_for "$FIX" staged gui/src/editor/foo.ts
assert "gui/src: scope decision RUN_RUST=0, RUN_GUI=1, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 1 RUN_OCCT_GATE 0
assert "gui/src: GUI npm block present" plan_has 'cd gui &&'
assert "gui/src: no cargo clippy" plan_lacks 'cargo clippy'
assert "gui/src: no cargo test/nextest pass" plan_lacks '(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace'
assert "gui/src: no gated OCCT pass" plan_lacks 'cargo-test-occt-gated\.sh'
assert "gui/src: no tree-sitter generate (Rust prereq)" plan_lacks 'tree-sitter-generate'

# ---------------------------------------------------------------------------
# Scenario 3: non-OCCT crate -> Rust+GUI, ungated tail only (no gated pass)
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 3: crates/reify-doc (non-OCCT) -> ungated tail, NO gated ---"
plan_for "$FIX" staged crates/reify-doc/src/lib.rs
assert "reify-doc: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0
assert "reify-doc: clippy present" plan_has 'cargo clippy --workspace'
# Runner identity: verify refuses to plan without cargo-nextest
# (test_verify_plan_cases.py TestStartup).
assert "reify-doc: nextest workspace pass present (no --exclude, OCCT folded in, task 4451)" plan_has 'build-test-programs\.py .* -- --workspace'
assert "reify-doc: nextest workspace pass has NO --exclude (task 4451: OCCT in pool)" plan_lacks 'build-test-programs\.py .* -- --workspace.*--exclude'
assert "reify-doc: gated OCCT pass ABSENT" plan_lacks 'cargo-test-occt-gated\.sh'

# ---------------------------------------------------------------------------
# Scenario 4: OCCT-touching crate -> gated + ungated
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 4: crates/reify-eval (OCCT-touching) -> gated + ungated ---"
plan_for "$FIX" staged crates/reify-eval/src/cache.rs
assert "reify-eval: scope decision RUN_OCCT_GATE=1" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1
assert "reify-eval: no gated OCCT pass (task 4451: OCCT folded into nextest pool)" plan_lacks 'cargo-test-occt-gated\.sh'
assert "reify-eval: nextest workspace pass present (OCCT folded in, task 4451)" plan_has 'build-test-programs\.py .* -- --workspace'
assert "reify-eval: nextest workspace pass has NO --exclude (task 4451)" plan_lacks 'build-test-programs\.py .* -- --workspace.*--exclude'

# ---------------------------------------------------------------------------
# Scenario 5: gui/src-tauri (Rust crate, OCCT-clean) -> Rust+GUI, no gate
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 5: gui/src-tauri -> Rust+GUI, OCCT-clean (no gated pass) ---"
plan_for "$FIX" staged gui/src-tauri/src/main.rs
assert "gui/src-tauri: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0
assert "gui/src-tauri: clippy present" plan_has 'cargo clippy --workspace'
assert "gui/src-tauri: gated OCCT pass ABSENT" plan_lacks 'cargo-test-occt-gated\.sh'

# ---------------------------------------------------------------------------
# Scenario 6: workspace-global (Cargo.lock) -> conservative gate
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 6: Cargo.lock -> workspace-global, gated ---"
plan_for "$FIX" staged Cargo.lock
assert "Cargo.lock: scope decision RUN_OCCT_GATE=1" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1
assert "Cargo.lock: no gated OCCT pass (task 4451: OCCT folded into nextest pool)" plan_lacks 'cargo-test-occt-gated\.sh'
assert "Cargo.lock: nextest workspace pass present with no --exclude (task 4451)" plan_has 'build-test-programs\.py .* -- --workspace'
assert "Cargo.lock: nextest workspace pass has NO --exclude (OCCT folded in)" plan_lacks 'build-test-programs\.py .* -- --workspace.*--exclude'

# ---------------------------------------------------------------------------
# Scenario 7: unrecognised path -> conservative rust+gui+gate
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 7: unknown top-level path -> conservative gate ---"
plan_for "$FIX" staged some_unrecognised_file
assert "unknown path: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

# ---------------------------------------------------------------------------
# Scenario 8: MERGE_HEAD forces --scope all even with a docs-only stage
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 8: MERGE_HEAD present forces --scope all ---"
# Stage a docs-only change (would normally be RUN_RUST=0) but plant a MERGE_HEAD.
printf 'x\n' > "$FIX/docs/note.md" 2>/dev/null || { mkdir -p "$FIX/docs"; printf 'x\n' > "$FIX/docs/note.md"; }
git -C "$FIX" add docs/note.md
: > "$FIX/.git/MERGE_HEAD"
fixture_plan "$FIX" "Scenario 8: MERGE_OUT" MERGE_OUT bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan
rm -f "$FIX/.git/MERGE_HEAD"
git -C "$FIX" reset -q -- . 2>/dev/null || true
rm -f "$FIX/docs/note.md"
assert "MERGE_HEAD: docs-only stage is overridden to full scope (RUN_RUST=1, RUN_OCCT_GATE=1)" \
    plan_header_fields_are "$MERGE_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1
assert "MERGE_HEAD: scope reported as all in plan header" \
    plan_header_fields_are "$MERGE_OUT" plan scope all

# ---------------------------------------------------------------------------
# Scenario 9: --print-plan is a pure dry run (exit 0, no index mutation)
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 9: --print-plan leaves the index untouched ---"
_before="$(git -C "$FIX" status --porcelain)"
(cd "$FIX" && bash scripts/verify.sh test --scope all --print-plan >/dev/null)
_after="$(git -C "$FIX" status --porcelain)"
assert "print-plan does not mutate the working tree/index" \
    test "$_before" = "$_after"

# ===========================================================================
# DS-* scenarios: doc-sync infra-map citing-test subset (task 4955)
#
# scripts/verify-pipeline-infra-tests.txt maps doc-sync docs (task 4955's
# scripts/doc-sync-paths.txt entries) to their citing infra test. When a
# task-scope (staged) diff touches a mapped doc, select_infra_tests() must
# add that test's glob to SELECTED_INFRA_GLOBS -- and since the selective
# leaves (scripts/reify_verify/build.py::_selective_infra, held by
# _runs_selective_infra) gate on the SELECTIVE tier, the test family and the
# selected leaves (NOT on RUN_RUST), this fires even for a docs-only,
# RUN_RUST=0 change.
# Empirically validated pre-implementation (task 4955 plan analysis).
#
# DS-pos: staged doc-sync doc -> citing-test glob selected.
# DS-neg: staged unmapped doc -> no glob selected (control).
# ===========================================================================
echo ""
echo "=== Doc-sync infra-map citing-test subset (task 4955 DS-* scenarios) ==="

echo ""
echo "--- Scenario DS-pos: docs/notes/verify-pipeline-knobs.md staged -> citing infra test pole ---"
plan_for_noinfra "$FIX" staged docs/notes/verify-pipeline-knobs.md
assert "DS-pos: plan contains test_verify_compile_gate glob literal (citing test selected as fail-fast pole)" \
    plan_has 'test_verify_compile_gate'

echo ""
echo "--- Scenario DS-neg: docs/note.md (unmapped) staged -> no citing infra test pole (control) ---"
plan_for_noinfra "$FIX" staged docs/note.md
assert "DS-neg: plan lacks test_verify_compile_gate glob (unmapped doc, no selection)" \
    plan_lacks 'test_verify_compile_gate'

# ---------------------------------------------------------------------------
# Scenario GEC-* (task 6281): docs/gui-event-channels.md is policed by two
# automated consumers that both read it directly —
# scripts/check_event_inventory.sh and
# gui/src/__tests__/eventChannelConsumerCoverage.test.ts (RUN_GUI-gated,
# task 6236) — neither of which ran on a doc-only diff before this carve-out,
# since decide_scope's docs/*|*.md catch-all classified it as no-heavy-checks.
#
# GEC-pos pins the fix AND its outcome (review round 2 point 4): RUN_RUST=1
# alone would not prove check_event_inventory.sh runs (that leaf also needs
# INCLUDE_INFRA=1/DO_LINT=1) — and here it isn't even the mechanism in play,
# since the Rust-side consumer is reached via the infra-test map instead (see
# the decide_scope comment). GEC-neg/-neg2 are controls proving the carve-out
# stays narrow. GEC-RENAME (review round 2 point 2) pins the rename gap.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario GEC-pos: docs/gui-event-channels.md only -> RUN_RUST=0, RUN_GUI=1 (task 6281) ---"
plan_for "$FIX" staged docs/gui-event-channels.md
assert "GEC-pos: scope decision RUN_RUST=0, RUN_GUI=1, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 1 RUN_OCCT_GATE 0
assert "GEC-pos: Rust-side consumer selected via the infra-test map (independent of RUN_RUST)" \
    plan_has 'tests/infra/test_check_event_inventory.sh'
assert "GEC-pos: GUI npm block present (carries eventChannelConsumerCoverage.test.ts)" \
    plan_has 'cd gui &&'

echo ""
echo "--- Scenario GEC-neg: unrelated docs/*.md file -> stays no heavy checks (control) ---"
plan_for "$FIX" staged docs/some-other-doc.md
assert "GEC-neg: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0

echo ""
echo "--- Scenario GEC-neg2: docs/gui-event-channels/solver-progress.md (per-channel spec page) -> stays no heavy checks (control) ---"
# Pins the "exact leaf, not docs/gui-event-channels/*" boundary the arm's
# comment claims: neither consumer reads the per-channel spec pages under
# docs/gui-event-channels/ (8 files today) — only prose cites them. A future
# widening to a `gui-event-channels*` glob would drag the full gate onto
# every one of those pages; this scenario only stays green while the
# carve-out is scoped to the single top-level doc.
plan_for "$FIX" staged docs/gui-event-channels/solver-progress.md
assert "GEC-neg2: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0

# ---------------------------------------------------------------------------
# Scenario GEC-RENAME (task 6281 review round 2): a git mv of
# docs/gui-event-channels.md itself. `git diff --name-only` prints only a
# rename's DESTINATION (same measured behaviour as PG-RENAME above), so
# without decide_scope's rename-source recovery this falls through to the
# docs/*|*.md catch-all and skips both consumers — worse than the plain-edit
# gap this task closes, since check_event_inventory.sh hard-exits when
# docs/gui-event-channels.md goes missing.
#
# Needs its own fixture: a rename requires the source to exist at HEAD (see
# the PG-RENAME comment above for why this can't reuse the shared FIX).
# ---------------------------------------------------------------------------
FIX_GECR=""
make_fixture FIX_GECR
mkdir -p "$FIX_GECR/docs"
printf 'seed\n' > "$FIX_GECR/docs/gui-event-channels.md"
git -C "$FIX_GECR" add docs/gui-event-channels.md
git -C "$FIX_GECR" commit -q -m "seed GEC-RENAME source"

echo ""
echo "--- Scenario GEC-RENAME: git mv of docs/gui-event-channels.md -> RUN_RUST=1, RUN_GUI=1 (source recovered from the R entry) ---"
plan_for_staged_rename "$FIX_GECR" docs/gui-event-channels.md docs/gui-event-channels-v2.md
assert "GEC-RENAME: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=0 (rename source forces rust=1)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0

# ---------------------------------------------------------------------------
# EX-1 (task 7427): examples/**/*.ri keeps today's full classification.
#
# The examples/ tree gains a crate MAPPING on the affected_crates side (ALL ->
# the declared reader closure), but decide_scope's answer must not move: the
# corpus gates are compiled Rust tests (rust), gui/src/__tests__/
# reifyGrammarCorpusLedger.test.ts walks examples/ recursively (gui), and both
# reify-eval and reify-cli are declared OCCT-touching (gate). A control that
# pins the mapping as never-SUBTRACTING heavy checks.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario EX-1: examples/*.ri staged -> RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (control) ---"
plan_for "$FIX" staged examples/foo.ri
assert "EX-1: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

echo ""
echo "--- Scenario EX-1n: NESTED examples/<dir>/*.ri staged -> same classification ---"
plan_for "$FIX" staged examples/auto/probe.ri
assert "EX-1n: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (case glob * spans /)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

test_summary
