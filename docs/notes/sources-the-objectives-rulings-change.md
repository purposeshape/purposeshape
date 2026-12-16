# Tracked sources the objectives rulings change

A dated list: made on 2026-12-16 at main `76e793ee5d`
(`76e793ee5dc11418bdadac16b49c9dccea3c367d`) by leaf ψ₆ (#12088) of
`docs/prds/solve-on-the-core.md`; not maintained afterwards. Every search
below ran against that commit. A later move of main does not re-date it;
the switch re-derives what it needs rather than editing this file.

## Who reads it

- **Task #10551, the switch.** It makes every change listed here. Nothing
  in this document changes a source: until the switch every tracked source
  keeps compiling and meaning what it does, and the new refusals are the
  second output's only (`docs/prds/solve-on-the-core.md`, decision D14).
- **Leaf ρ (#11853), the sweep.** It puts each source the second output
  refuses for one of these rulings in a class of its own, "changes at the
  switch, by a ruling", and reads this list for which sources those are.

For each source whose change is more than deletion, an entry of the corpus
theme `solve-sources` (`crates/reify-eval-instances/tests/corpus/solve-sources/`)
holds the source as it will read after the switch, with its answers by the
rulings. The entry is named for the source's file stem in kebab case. A
source an existing entry already holds verbatim (comments and the `module`
line aside) gets no entry of its own; its row names the carrying entry.

## The rulings

Each is named by its label in Part 6 of the solve specification
(`docs/solve-specification.md`) and the date Leo picked it.

- **"Change to: remove it"** (2026-12-14 and 2026-12-15): `auto(free)` is not
  accepted for a value; a value written `auto(free)` is written `auto`.
- **"Keep both as they are"** (2026-12-15): the type-argument form
  (`Bearing<auto(free): Seal>`) and the placement form (`at auto(free)`) stay.
- **"Remove both"** (2026-12-15): a `Money` objective is an objective like any
  other, with no margin; `cost_robustness_tradeoff` is not accepted.
- **"Claim by path"** (2026-12-13): an `auto` written as an argument is its
  writer's unknown; nothing is inherited and nothing is taken by reading.
- **"User before used"** (2026-12-13): an objective's writer is the instance
  whose definition's text holds the line, a line in a sub's braces counting as
  its writer's; the user's rank comes before the used part's.
- **"By what fits"** (2026-12-14): the default for one real unknown no
  objective reads directly is the midpoint of the widest unbroken stretch of
  values that fit; for several tied real unknowns, rooms ("Rooms, confirmed
  when built"), answering "not built yet" naming μ₂ (#12086) until built.

## How it was derived

Every command ran at `76e793ee5d` from the checkout root over tracked `.ri`
files. Comment lines (a hit whose line starts with `//`) were removed by
reading each hit; the corpus tree `crates/reify-eval-instances/tests/corpus/`
is excluded, since its entries are the solve plan's own.

- **(a) `auto(free)` for a value.**
  `git grep -nP 'auto\s*\(\s*free\s*\)' -- '*.ri' ':!crates/reify-eval-instances/tests/corpus/'`
  gives 103 lines, 49 of them code. Each code hit was placed by its slot:
  the whole value of a `param` or `let`, or an argument written in a call or
  in braces (a value: class (a)); inside `<...>` of a type (a type argument);
  after `at` (a placement).
- **(b) `cost_robustness_tradeoff`.** `git grep -n cost_robustness_tradeoff -- '*.ri'`,
  the corpus excluded: 4 objective lines in 2 files (and their two `module`
  lines, which name the file, not the form).
- **(c) a `Money` objective in a definition with an inequality.**
  `git grep -nE '\b(minimize|maximize)\b' -- '*.ri'`, the corpus excluded:
  46 objective lines in code. Each was read for the dimension of its
  expression and for an inequality in its definition.
- **(d) a container's objective that reads or governs a child's own
  unknown.** Every file with an objective and a `sub` or `connect` line
  (8 files) was read for an objective that reads a child's unknown or, under
  the old inheritance, governs one.
- **(e) an objective in a sub's braces.** Read in the same 8 files.

The seat return the PRD names as the starting list
(`/home/leo/.claude/spawn-briefs/sitting-2026-12-13/objectives-11678/prd-session/seats/removal-sources.md`,
at main `54147859b3`) was re-derived here, never taken alone. Its class
letters differ: its (b) is the type-argument form, listed here as unchanged;
its (c), (d), (e), (f) are this list's (b), (c), (d), (e).

**Who reads a source** was found by `git grep -n -F <file stem>` over `*.rs`,
`*.sh`, `*.py`, `*.ts`, `*.json`, `examples/best_practices/INDEX.md`,
`crates/reify-mcp/src/tools/chunks/`, `.claude/skills/`, `scripts/` and
`tests/`, then reading the reader; and by parsing every
`docs/prds/**/*.capability-manifest.yaml` for a `delivered_check` naming the
file. Prose in PRDs and notes is not a reader. Two readers read every file of
a tree and are not repeated in each row: every `examples/**/*.ri` is compiled
by `crates/reify-compiler/tests/harness_compilation_surface/examples_smoke.rs`,
and every `examples/` and `crates/reify-eval/tests/fixtures/` file is
compiled and evaluated by
`crates/reify-eval/tests/harness_corpus_gates/eval_invariant_corpus_sweep.rs`.
Neither asserts anything one listed source would lose by an edit, and neither
fails when a file is deleted. The GUI pin is
`gui/src/__tests__/reifyGrammarCorpus.expected-clean.json`: a pinned file must
still parse clean under the Lezer grammar after an edit, and a deleted one
drops out by itself (`reifyGrammarCorpusLedger.test.ts`).

## What a source needs, and the two rules applied

The kinds are closed: "drop the word `free`"; "an objective"; "a bound"; "a
claim line"; "deleted, with the tests that read it"; "a number that changes
(old → new)"; or a combination written as such.

- **Deleted or edited.** A source is "deleted, with the tests that read it"
  only when every Rust or infra test that reads it asserts a removed thing (so
  no reader is left), or when it holds nothing but a removed form. Otherwise
  it takes the smallest edit that keeps it compiling with an answer under the
  rulings. The two tree-wide readers above are not counted.
- **Claim lines** are written in braces at depth one, replacing the call
  form: `sub plate : Plate { quantity_produced = auto }`, never
  `Plate(quantity_produced: auto)`. The corpus's accepted precedent is
  `PanelAtUse` (`sub r : Rivet { n = auto }`) in
  `solve-objectives/container-claims-a-child-unknown-at-the-use-site`.

## The sources

Columns: the path; its classes, with line numbers at `76e793ee5d`; what it
needs; who reads it; the second output's code where it refuses the source
today (from the workspace sweep, section "The generator's check"); the corpus
entry that holds it as it will read.

| path | classes | what it needs | who reads it | second-output code | corpus entry |
|---|---|---|---|---|---|
| `crates/reify-cli/tests/fixtures/explain_inherited.ri` | (a) 37 `param k: Length = auto(free)`; (d) `P`'s `minimize w` (31) governs `C.k` through `sub c : C {}` by inheritance | deleted, with the tests that read it | `crates/reify-cli/tests/harness_cli/cli_explain.rs::explain_inherited_objective_prints_inherited_from` (the `C.k` line holds "inherited from P"). GUI pin: no | `FreeAutoOnValue` line 37 | none (deleted) |
| `crates/reify-cli/tests/fixtures/objective_no_conflict.ri` | (a) 11, 12 | drop the word `free` (lines 11 and 12) | `crates/reify-cli/tests/harness_cli_check/cli_check.rs::check_objective_no_conflict_exits_success_without_mnemonic` (exit 0, no `E_OBJECTIVE_CONFLICT`): stands. GUI pin: no | `FreeAutoOnValue` lines 11, 12 |  `solve-sources/objective-no-conflict` |
| `crates/reify-eval/tests/fixtures/cost_min_robustness_floor.ri` | (a) 30; (c) 35 `minimize unit_cost * (thickness / 1mm)` beside `thickness > 1mm` | deleted, with the tests that read it | `crates/reify-eval/tests/robustness_floor_signal.rs::money_floor_resolves_off_boundary_and_emits_info` via `include_str!` (`floor_fixture_source`: one `RobustnessFloorApplied`). GUI pin: no (not a GUI-walked tree) | `FreeAutoOnValue` line 30 | none (deleted) |
| `crates/reify-eval/tests/fixtures/cost_min_floor_infeasible.ri` | (c) 40 `minimize unit_cost * (x / 1mm)` beside `x > 10mm`, `x < 10.3mm` | deleted, with the tests that read it | `crates/reify-eval/tests/robustness_floor_signal.rs::floor_infeasible_surfaces_distinct_diagnostic` and `::floor_infeasible_message_names_the_margin_not_an_empty_region` via `include_str!` (`floor_infeasible_fixture_source`: a `RobustnessFloorInfeasible` error). GUI pin: no | none today: the second output accepts it (class (c) changes its answer, not its compile) | none (deleted) |
| `examples/best_practices/discrete_choice.ri` | (a) 81 `param side : Real = auto(free)` | drop the word `free`; a bound: `    constraint side > 0` after line 82 (`constraint side * side == 1` has the two roots ±1) | `crates/reify-eval/tests/harness_corpus_gates/best_practices_constraint_gate.rs::best_practices_corpus_satisfies_every_constraint` (its `EXPECTED_INDETERMINATE` row for `discrete_choice.ri` keeps its place; its reason text names `auto(free)` and the SHARP EDGE paragraph and is reworded). `examples/best_practices/INDEX.md` line 59 (the row quotes `param b : Bool = auto(free)`). `.claude/skills/reify-design/SKILL.md` lines 95-97. Manifest `solution-set-completeness` grep `what CP-SAT will bring` expect absent: stays true. GUI pin: yes | `FreeAutoOnValue` line 81 |  `solve-sources/discrete-choice` |
| `examples/continuous_cost_min.ri` | (a) 70; (c) 81 `minimize unit_cost * (thickness / 1mm)` beside `thickness > 2mm` | drop the word `free`; a number that changes: `CostMinBracket.thickness` 2.040 mm → above 2 mm and at most 2.001 mm, with the note that the bound is strict | `crates/reify-eval/tests/continuous_cost_min_example_e2e.rs::continuous_cost_min_example_resolves_off_boundary_and_emits_info` (its range 2 mm < t < 2.5 mm stands; its `RobustnessFloorApplied` asserts go). GUI pin: yes | `FreeAutoOnValue` line 70 | carried: `solve-searches/cost-objective-on-a-strict-bound-decided-just-inside` (`CostMinBracket` verbatim, plain `auto`) |
| `examples/cost_robustness_tradeoff.ri` | (a) 154, 164, 174, 187; (b) 160, 170, 180; (c) 160, 170, 180 | deleted, with the tests that read it | `crates/reify-eval/tests/cost_robustness_tradeoff_example_e2e.rs` (every test reads `EXAMPLE_PATH` or asserts the form). GUI pin: yes | `FreeAutoOnValue` lines 154, 164, 174, 187; `CostRobustnessTradeoffNotAccepted` lines 160, 170, 180 | none (deleted) |
| `examples/fea_bracket_minimize_mass.ri` | (a) 90 | drop the word `free` | `crates/reify-compiler/tests/harness_compilation_surface/fea_bracket_minimize_mass_example.rs::fea_bracket_minimize_mass_example_compiles_and_pins_the_design_loop` (zero Errors; the template found): stands. `crates/reify-eval/tests/harness_fea_solver_e2e/fea_bracket_minimize_mass_e2e.rs::fea_bracket_minimize_mass_example_converges_to_an_interior_thickness` (thickness strictly interior): stands. `crates/reify-eval/tests/no_stale_undef_invariant_gate.rs` (names its template at line 1255). `scripts/heavy-test-filter-lib.sh` and `tests/infra/test_heavy_filter_atoms.sh` name the e2e module only. GUI pin: yes | `FreeAutoOnValue` line 90 |  `solve-sources/fea-bracket-minimize-mass` |
| `examples/integration_corner_cases.ri` | (a) 174, 175 (`AutoFreeMulti.x`, `.y`) | drop the word `free` (lines 174 and 175); its other features keep their tests | `crates/reify-eval/tests/integration_corner_cases.rs::auto_free_multiple_solutions` and `crates/reify-eval/tests/m11_full_integration.rs::corner_auto_free` (at least two `Satisfied` results for `AutoFreeMulti`, the `constrained(x)`/`constrained(y)` lines); `m11_full_integration.rs::corner_determinacy_states` (`AutoFreeMulti.x`, `.y` are `DeterminacyState::Auto`). Both run the solver-less checker, where a plain `auto` is `Auto` too. GUI pin: yes | `FreeAutoOnValue` lines 174, 175 |  `solve-sources/integration-corner-cases` |
| `examples/integration_full_v01.ri` | (a) 137 `param load_free : Length = auto(free)` | drop the word `free` | `crates/reify-eval/tests/integration_full_v01.rs`, `incremental_integration.rs` and `m11_full_integration.rs` read the whole file (`full_v01_determinacy_auto_cells`: `load_auto`, `load_free` are `Auto`; `full_v01_all_constraints_satisfied`: the `load_free` brackets are the expected Indeterminates of the solver-less checker), and `crates/reify-cli/tests/harness_cli/cli_integration_smoke.rs::check_integration_full_v01_succeeds`, `::build_integration_full_v01_compiles_without_panic`. `crates/reify-doc/tests/fmt_html_tests.rs` and `fmt_markdown_tests.rs` mirror its structure inline and do not read it. GUI pin: yes; `gui/src/__tests__/reifyGrammarCorpus.test.ts` cites its line numbers in comments | `FreeAutoOnValue` line 137 |  `solve-sources/integration-full-v01` (disputed, esc-12088-1) |
| `examples/interpolation.ri` | (a) 33 `let gap : Length = auto(free)` | OPEN (section "Open") | `crates/reify-cli/tests/harness_cli/cli_string_interp_eval.rs` (`Demo.undef_demo = "gap is undef"`, exit 0). GUI pin: yes | `FreeAutoOnValue` line 33 | none (open) |
| `examples/multi_aspect_objective.ri` | (a) 67 | drop the word `free`; a number that changes: `MultiAspectPart.thickness` → above 2 mm and at most 2.001 mm, with the note that the bound is strict (the objective is dimensionless, divided by `1USD` and `1kg`, so it is not class (c)) | `crates/reify-eval/tests/harness_fea_solver_e2e/multi_aspect_objective_example_e2e.rs::multi_aspect_objective_positive_resolves_and_is_dimension_coherent` (no Errors, thickness strictly off 2 mm). GUI pin: yes | `FreeAutoOnValue` line 67 |  `solve-sources/multi-aspect-objective` |
| `examples/objective_inheritance.ri` | (a) 30; (d) `P`'s `minimize w` (24) governs `C.k` through `sub c : C {}` by inheritance | deleted, with the tests that read it | `crates/reify-cli/tests/harness_cli/cli_objective_inheritance_golden.rs::bt5_example_eval_resolves_under_inherited_governance` and `::bt5_example_explain_shows_inherited_provenance` (the D2 tests: "inherited from P"). GUI pin: yes | `FreeAutoOnValue` line 30 (its class (d) objective gives no code) | none (deleted) |
| `examples/whole_model_cost_min.ri` | (a) 204, 221 (`Plate.quantity_produced`, `Spacer.quantity_produced`); (c) 238 `minimize cost(self.descendants)` beside `>=`/`<=` bounds; (d) the same objective reads both children's unknowns through `cost(...)` | drop the word `free` (lines 204 and 221); a claim line: line 227 `sub plate  = Plate()` becomes `    sub plate : Plate { quantity_produced = auto }` and line 228 `sub spacer = Spacer()` becomes `    sub spacer : Spacer { quantity_produced = auto }`; a number that changes: each `quantity_produced` 1e-9 → 0 | `crates/reify-eval/tests/joint_drive_expansion_boundary.rs` via `whole_model_cost_min_example_path`: `mwhole_bt4_parent_objective_jointly_drives_both_child_autos_below_the_frozen_cascade`, `mwhole_bt4_merged_whole_assembly_cost_is_strictly_below_the_frozen_baseline`, `mwhole_bt4b_both_merged_autos_land_on_the_robustness_floored_lower_bound` (1e-9 each), `mwhole_bt3_cross_scope_surface_read_surfaces_the_co_solved_value`. GUI pin: yes | `FreeAutoOnValue` lines 204, 221 (its class (c) and (d) objective gives no code today; leaf ψ₅ (#12089) names these examples as ones its "can choose nothing" error refuses until the claim lines) |  `solve-sources/whole-model-cost-min` |
| `examples/whole_model_joint_drive.ri` | (a) 171; (c) 180 `minimize cost(self.descendants)`; (d) the same objective reads `Rivet.quantity_produced` | drop the word `free` (line 171); a claim line: line 177 `sub rivets = Rivet()` becomes `    sub rivets : Rivet { quantity_produced = auto }`; a number that changes: `quantity_produced` 1e-9 → 0, `line_cost` 5e-10 USD → 0 USD | `crates/reify-eval/tests/joint_drive_expansion_boundary.rs` via `joint_drive_example_path`: `bt5_parent_objective_drives_child_auto_strictly_below_the_frozen_cascade`, `bt5b_merged_auto_lands_on_the_robustness_floored_lower_bound` (`floored_lo(0.0)` = 1e-9, and a text edit of `constraint quantity_produced >= 0.0`), `parent_let_total_cost_is_declared_but_stays_unresolved_in_both_halves`; `crates/reify-eval/tests/harness_constraint_verdicts/objective_consumption_e2e.rs::joint_drive_example_stays_quiet_because_its_auto_is_bound`. GUI pin: yes | `FreeAutoOnValue` line 171 (as `whole_model_cost_min.ri` for its objective) |  `solve-sources/whole-model-joint-drive` |
| `tests/prd-gate/fixtures/auto_reach_conn_constrained_free_type.ri` | (a) 5 `param gain : Length = auto(free)` | drop the word `free` | no test reads it (the stem is in no code file); manifest `auto-reach-relation` prose only. GUI pin: no | `FreeAutoOnValue` line 5 |  `solve-sources/auto-reach-conn-constrained-free-type` |
| `tests/prd-gate/fixtures/auto_reach_conn_free_connect_param.ri` | (a) 12 `connect a -> b : ConnAuto { gain = auto(free) }` | drop the word `free` | no test reads it; manifest `auto-reach-relation` prose only. GUI pin: no | `FreeAutoOnValue` line 12 |  `solve-sources/auto-reach-conn-free-connect-param` |
| `tests/prd-gate/fixtures/dic_min_unconstrained.ri` | (a) 9 | drop the word `free` | no test reads it; comment-stripped inline mirrors in `crates/reify-compiler/tests/harness_result_annotation/objective_conflict.rs` (~702) and `crates/reify-eval/tests/harness_constraint_verdicts/objective_consumption_e2e.rs` (~221), marked `pg-drift:allow`, counted by `tests/infra/test_verify_scope.sh` line 713. GUI pin: no | `FreeAutoOnValue` line 9 |  `solve-sources/dic-min-unconstrained` |
| `tests/prd-gate/fixtures/dic_min_unread.ri` | (a) 8 | drop the word `free` (the file stays a compile error: `minimize k * k` reads no unknown) | no test reads it; inline mirror in `objective_conflict.rs` (~672), marked `pg-drift:allow`. GUI pin: no | `FreeAutoOnValue` line 8, in the list beside part 1: the existing compile refuses the file too (`E_OBJECTIVE_INERT`) |  `solve-sources/dic-min-unread` |
| `tests/prd-gate/fixtures/discrete_balance_inline.ri` | (a) 9-14 (six Bools) | drop the word `free` (lines 9-14); an objective: `    maximize (if up1 then 1.0 else -1.0)` after line 33 | no test reads it; manifest `discrete-cost-minimisation` prose only. GUI pin: no | `FreeAutoOnValue` lines 9-14 |  `solve-sources/discrete-balance-inline` |
| `tests/prd-gate/fixtures/discrete_balance_lets.ri` | (a) 9-14 (six Bools) | drop the word `free` (lines 9-14); an objective: `    maximize f1` after line 25 | `crates/reify-eval/tests/harness_engine/discrete_default_on_e2e.rs` via `BALANCE_FIXTURE_PATH`: `discrete_balance_lets_fixture_resolves_to_exact_balancing_bools` and `discrete_balance_lets_fixture_resolves_identically_across_evals` (`[true,false,true,false,true,false]`): the numbers stand; the stated reason (declaration order) becomes the objective. GUI pin: yes | `FreeAutoOnValue` lines 9-14 |  `solve-sources/discrete-balance-lets` |
| `tests/prd-gate/fixtures/discrete_balance_min.ri` | (a) 8-13 (six Bools) | drop the word `free` (lines 8-13); its `minimize (if up1 ...)` already leaves one of the two balancing configurations | no test reads it. GUI pin: no | `FreeAutoOnValue` lines 8-13 |  `solve-sources/discrete-balance-min` |
| `tests/prd-gate/fixtures/driver_parity_one_sided_auto_free.ri` | (a) 16 `sub rod = Rod(length: auto(free))` | deleted, with the tests that read it (its subject is that a one-sided `auto(free)` is not refused; without `free` it is `driver_parity_one_sided_auto.ri`) | `crates/reify-compiler/tests/harness_auto_binding/one_sided_auto_tests.rs::f2_one_sided_auto_free_fixture_compiles_clean` (`include_str!`), `crates/reify-eval/tests/harness_auto_resolution/one_sided_auto_refusal_e2e.rs::f2_one_sided_auto_free_is_not_refused` (`include_str!`; the "resolved via auto(free)" warning), `crates/reify-cli/tests/harness_cli/cli_one_sided_auto.rs` (`ONE_SIDED_FREE`: the check and eval twins). GUI pin: yes | `FreeAutoOnValue` line 16 | none (deleted) |
| `tests/prd-gate/fixtures/ssc_single_root_free.ri` | (a) 11 `sub rod = Rod(length: auto(free))` | drop the word `free` | no test reads it; manifest `solution-set-completeness` binding prose. GUI pin: yes | `FreeAutoOnValue` line 11 |  `solve-sources/ssc-single-root-free` |
| `tests/prd-gate/fixtures/ssc_two_roots_free.ri` | (a) 13 `sub rod = Rod(length: auto(free))` | drop the word `free`; a bound: `    constraint self.rod.length > 12mm` after line 14 (`abs(self.rod.length - 12mm) == 2mm` has the two roots 10 mm and 14 mm) | no test reads it; manifest `solution-set-completeness` binding prose. GUI pin: yes | `FreeAutoOnValue` line 13 |  `solve-sources/ssc-two-roots-free` |
| `tests/prd-gate/fixtures/cost_robustness_tradeoff_form.ri` | (b) 30; (c) 30 | deleted, with the tests that read it | `crates/reify-eval/tests/harness_auto_resolution/cost_robustness_tradeoff_underdetermined_diagnostic.rs::underdetermined_gamma_model_names_param_side_and_fallback_bound` (reads the file; "not uniquely determined", "consider using auto(free) for exploration"). GUI pin: yes | `CostRobustnessTradeoffNotAccepted` line 30 | none (deleted) |
| `tests/prd-gate/fixtures/discrete_mixed_money.ri` | (c) 15 `minimize unit_cost * t` beside `t >= (if up then 3.0 else 5.0)`, `t <= 10.0` | a number that changes: `DCM4Money.t` 3.06 → 3.0 (the bound is closed; no margin); no source edit | `crates/reify-eval/tests/harness_engine/discrete_mixed_e2e.rs::discrete_mixed_money_twin_composes_the_robustness_floor` via `MONEY_FIXTURE_PATH` (`(t - 3.06).abs() <= 1e-6`, one `RobustnessFloorApplied`). GUI pin: no | none today: the second output accepts it (class (c) changes its number, not its compile) | carried: `solve-searches/discrete-and-real-unknowns-in-one-part-money` |
| `tests/prd-gate/fixtures/objective_inherit_ambiguous.ri` | (d) `A`'s `minimize x` (21) and `B`'s `maximize y` (31) both govern `C.k` through `sub c : C {}` | deleted, with the tests that read it | `tests/prd-gate/objective-inheritance-probe-set.json` probe BT8 (stderr holds `W_OBJECTIVE_INHERIT_AMBIGUOUS`), run by `tests/infra/test_prd_gate_objective_inheritance.sh`. GUI pin: yes | none today: the second output accepts it (no inheritance on the second output; nothing in it is refused) | none (deleted) |
| `tests/prd-gate/fixtures/subbody_objective_ignored.ri` | (e) 16 `minimize a` inside `sub x : T { }` | deleted, with the tests that read it (its subject is `W_SUBBODY_OBJECTIVE_IGNORED`; under "User before used" the line is the writer's objective, and it reads only `T.a`, a literal, so it is the compile error for an objective that reads no unknown) | `tests/prd-gate/objective-inheritance-probe-set.json` probe BT9 (stderr holds `W_SUBBODY_OBJECTIVE_IGNORED`), run by `tests/infra/test_prd_gate_objective_inheritance.sh`. GUI pin: yes | none today: the second output accepts it (the line reads no unknown, the error leaf ψ₅ (#12089) ports to the second output as `ObjectiveInert`) | none (deleted) |

The answers each entry pins, and the trace behind each, are in the entry's
`answer_basis`. In short: `objective_no_conflict` 1 mm each (two `minimize`
lines of one writer, one sense, one dimension: one rank, added; the `>=`
bounds are closed); `discrete_choice` 1, pinned by the `==`; the balance
fixtures (true, false, true, false, true, false) for `inline` and `lets`, and
(false, true, false, true, false, true) for `min` (exactly two of the 64
configurations balance, and they differ in every Bool); `dic_min_unconstrained`
3; `dic_min_unread` the compile error `ObjectiveInert`; the two `auto_reach`
fixtures 10 mm, pinned; `ssc_single_root_free` 10 mm and `ssc_two_roots_free`
14 mm, pinned; `AutoFreeMulti` "not built yet" naming μ₂ (#12086), then by
rooms; `load_free` 0 mm, the closed bound; the FEA bracket decided by its
objective, with no value a hand trace gives; the whole-model examples 0 for
every `quantity_produced`.

## Unchanged by the rulings ("Keep both as they are")

| path | form |
|---|---|
| `crates/reify-cli/tests/fixtures/multi_file_crossing/trait_main.ri` | type argument, line 16 `sub b = Bearing<auto(free): Seal>()` |
| `examples/auto/bearing_resolved_value.ri` | type argument, line 58 `sub b = Bearing<auto(free): Seal>()` |
| `examples/bearing_auto_seal.ri` | type argument, line 78 `sub bearing = Bearing<auto(free): Seal>()` |
| `tree-sitter-reify/test/fixtures/gr-03-auto-param.ri` | placement, line 13 `sub a : Part at auto(free)` |

**Comment-only mentions** of `auto(free)` (prose to reword at the switch; no
compile effect): `examples/auto/bearing_computed_default_unevaluated.ri`,
`examples/auto/bearing_constraint_select.ri`, `examples/auto_binding_sites.ri`,
`tests/prd-gate/fixtures/driver_parity_one_sided_auto.ri`,
`tests/prd-gate/fixtures/ssc_two_roots_strict.ri`. The comments of most files
in the table above also name `auto(free)`, the margin or inheritance; they are
reworded with the source.

## Open

A row whose change is not one of the kinds, or whose answer no ruling gives.

- **`examples/interpolation.ri`**, line 33 `let gap : Length = auto(free)`.
  Read as "drop the word `free`": `gap` is one real unknown that no objective
  reads and no constraint bounds, so by "By what fits" its stretch reaches the
  edge of the range setting and it answers "none found"; and the example's
  pinned text `Demo.undef_demo = "gap is undef"`
  (`crates/reify-cli/tests/harness_cli/cli_string_interp_eval.rs`) changes to
  whatever the interpolation of a "none found" cell renders, which no
  objectives ruling gives. Read as the change that keeps the example (it only
  needs a `Length` with no value): `let gap : Length = undef`, which is not
  one of the kinds. Neither reading is this leaf's to pick.

## (f) Numbers a test pins that the default by stretch changes

The old engine's default, where no objective is written, is centrality: the
point of greatest smallest slack, each constraint's slack measured in its own
residual. The new default is the midpoint of the widest unbroken stretch of
values that fit, measured in the unknown's own value (specification 2.2,
"Third"; "By what fits", 2026-12-14). The two agree for one unknown bounded
only by lines `x op constant` with unit coefficient; they differ where a
constraint scales the unknown, is not linear in it, ties two unknowns, or
where an `!=` or an `==` shapes the stretch.

**Method.** (1) Tracked sources: every structure of a tracked `.ri` outside
the corpus with a value `auto` (plain or `free`) and no `minimize` or
`maximize` (81 structures in all, by a script over the comment-stripped
text), split by whether each constraint reading one of its unknowns is a
unit-coefficient bound; the 32 with another constraint and the 32 with none
were read, and for each a test that pins a value was looked for
(`git grep -n -F <file stem>` in `*.rs`, `*.sh`, `*.py`). (2) Rust tests on
inline sources: the 21 test files `git grep -liE 'centrality|max.min.slack|min_slack|default objective' -- '*/tests/*.rs' '*/tests/**/*.rs'`
gives, `crates/reify-eval/tests/centrality_default.rs` first, were read for a
pinned number of an unknown no objective reads; and every test source was
searched for a scaled, tied or `!=` constraint
(`git grep -n -E 'constraint [a-z_.]+ ?[*] ?[0-9.]+ ?[<>]|constraint [0-9.]+ ?[*] ?[a-z_.]+ ?[<>]|constraint [a-z_]+ [+-] [a-z_]+ [<>]|constraint [a-z_.]+ != [0-9]'`).

**Rows** (only where the two numbers differ):

| test | unknown | old → new | why |
|---|---|---|---|
| `crates/reify-eval/tests/cost_robustness_tradeoff_example_e2e.rs::example_lambda_sweep_cost_optimum_blend_centre` | `CentralityReference.thickness` of `examples/cost_robustness_tradeoff.ri` | 31/3 mm → 8 mm | `thickness > 1mm` and `thickness * 2 < 30mm`: centrality equalises the residuals, t − 1 mm = 30 mm − 2t, so t = 31/3 mm; the stretch that fits is (1 mm, 15 mm), whose midpoint is 8 mm. The test and the file go with the tradeoff form (section "The sources"), so no entry holds it |

**What the search found that is not a row.** Every other pinned default is
of a unit-coefficient box, where the two agree: `centrality_default.rs`
(`CentredBar.x` 5 mm in [2 mm, 8 mm]), the backcompat goldens BT2 and BT7
read by `crates/reify-cli/tests/harness_cli/cli_objective_inheritance_golden.rs`
(boxes [1 mm, 5 mm], [2 mm, 9 mm], [2 mm, 8 mm]),
`crates/reify-cli/tests/fixtures/test_auto_resolves.ri` (`x > 1mm && x < 10mm`),
`crates/reify-cli/tests/fixtures/registry_determinism_multi_component.ri` (`w`,
`h` pinned by two `==`; `d` in [3 mm, 4 mm]), and the solver-level problems of
`crates/reify-constraints/tests/solver_integration.rs` (27.5 mm in [5 mm,
50 mm]) and `solver_integration/solves.rs` (5 mm in [2 mm, 8 mm]).
`tests/prd-gate/fixtures/discrete_let_cont.ri` (6 and 4) is pinned by two
`==`. The tied pair `AutoFreeMulti` of `examples/integration_corner_cases.ri`
is in "The sources" already (its tests pin verdicts and states, no value).
`crates/reify-constraints/tests/solver_toleranced_acceptance.rs::optimizer_is_pushed_out_of_an_ne_band_around_the_centre`
has an `!=` inside a box but pins no number (it asserts the checker accepts the
solved point). No class-(f) tracked source was found, so no `solve-sources`
entry is added for this class.

## Refused by the second output for a reason not of these rulings

A source whose `solve-sources` entry the whole-corpus scenarios of the corpus
runner (C1, C2, C3, C6) cannot pass for a reason no objectives ruling gives.
Its source is not rewritten to pass; the entry is on
`crates/reify-eval-instances/tests/corpus/disputed.toml` (plan
"solve-on-the-core"), which takes it out of those scenarios, and the
escalation carries the question (`docs/prds/solve-on-the-core.md`, section 6).

| source | entry | what the runner found | escalation |
|---|---|---|---|
| `examples/integration_full_v01.ri` | `solve-sources/integration-full-v01` | scenario C1: `Assembly`'s copy under another name differs in its units. With the `meta { ... }` block and the two lets reading `meta.project` and `meta.version` removed, C1 passes; removing instead the lambda, the ports and connect, the `where` block, the field lets or the quantified constraints does not. Nothing of it is a ruling's: the rulings change only `load_free`'s `auto(free)` | esc-12088-1 (design_concern) |

Every other entry's source compiles on the second output and passes C1, C2,
C3 and C6 (`cargo test -p reify-eval-instances --test corpus_runner`, 249
tests, at the commit adding this section).

## Changed by a ruling outside this list

Found while reading the 46 objective lines; not a survey of these rulings (PRD
5.12's rows "where an objective presses on a strict bound" and "where an
objective runs to a side no constraint bounds" count them, and leaf ρ's sweep
is the check). None has a `solve-sources` entry.

| path | why | reader |
|---|---|---|
| `tests/prd-gate/fixtures/cost_min_money_objective.ri` | class (c) (`minimize unit_cost * (thickness / 1mm)` beside `thickness < 50mm`), but the margin's removal changes nothing: the objective runs to the lower side, which no constraint bounds, so the answer is "none found", naming the range setting (the 2026-12-13 ruling; leaf λ) | `gui/src/__tests__/reifyGrammarCorpus.test.ts` line 195 (parses clean) and the GUI pin; no test pins a value |
| `crates/reify-cli/tests/fixtures/auto_minimize.ri` | `minimize thickness` beside `thickness < 20mm` only: "none found" by the same ruling | `crates/reify-cli/tests/harness_cli/cli_eval_auto_resolve.rs` (exit 0) |
| `crates/reify-cli/tests/fixtures/explain_weighted.ri` and `crates/reify-eval/tests/fixtures/objective_set_weighted.ri` | `minimize 0.7 * mass - 0.3 * stiffness` beside `mass < 50mm` and `stiffness > 1mm`: both terms run to an unbounded side, "none found" by the same ruling | `crates/reify-cli/tests/harness_cli/cli_explain.rs` (explain_weighted); `crates/reify-eval/tests/harness_fea_solver_e2e/objective_provenance.rs`, `objective_set_signal.rs` and `crates/reify-eval/tests/robustness_floor_signal.rs::non_money_objective_emits_no_floor_diagnostic` (objective_set_weighted) |

## Counts

Each figure at `76e793ee5d`, outside the corpus, comment lines removed, each
written occurrence counted once, beside the PRD's figure (5.12, at
`54147859b3`).

| what | here | PRD 5.12 | difference |
|---|---|---|---|
| tracked `.ri` files outside the corpus | 1,332 (1,666 in all) | 1,331 (1,610 in all) | main moved; no new file holds a listed form |
| (a) written `auto(free)` | 49: 45 for a value in 24 files; 3 type arguments in 3 files; 1 placement | 49: 45 in 24 files; 3; 1 | none |
| (b) `cost_robustness_tradeoff` objectives | 4 in 2 files | not given (the seat: 4 in 2) | none |
| (c) `Money` objectives in a definition with an inequality | 11 in 9 files | 11 in 9 files | none |
| (d) files with a container objective over a child's own unknown | 5 | 5 | none |
| (e) files with an objective in a sub's braces | 1 | 1 | none |
| objective lines | 46 | not given (the seat: 46) | none |

The 24 class-(a) value files, by what they need (a file in two kinds is
counted under the first that applies, top down):

| what it needs | files |
|---|---|
| deleted, with the tests that read it | 5: `explain_inherited`, `cost_min_robustness_floor`, `cost_robustness_tradeoff`, `objective_inheritance`, `driver_parity_one_sided_auto_free` |
| open | 1: `interpolation` |
| drop the word `free` and claim lines | 2 files, 3 claim lines: the two whole-model examples (PRD 5.12: "3 claim lines at depth one") |
| drop the word `free` and an objective | 2: `discrete_balance_inline`, `discrete_balance_lets` |
| drop the word `free` and a bound | 2: `discrete_choice`, `ssc_two_roots_free` |
| drop the word `free` and a number that changes | 2: `continuous_cost_min`, `multi_aspect_objective` |
| drop the word `free` only | 10: `objective_no_conflict`, `fea_bracket_minimize_mass`, `integration_corner_cases`, `integration_full_v01`, the two `auto_reach` fixtures, the two `dic_min` fixtures, `discrete_balance_min`, `ssc_single_root_free` |

5 + 1 + 2 + 2 + 2 + 2 + 10 = 24. Inside the corpus, 3 code lines still write
`auto(free)`: the solve plan's own entries of the type-argument and placement
forms (`solve-default/free-auto-type-argument-and-placement-forms-*`) and of
the refused value form (`solve-objectives/free-auto-on-a-value-is-a-compile-error`),
not tracked sources to change.

## The generator's check

The generator of `docs/notes/instances-sources-that-stop-compiling.md`
(`crates/reify-eval-source/tests/sources_that_stop_compiling/`) was run over
the workspace:
`REIFY_SOURCES_SWEEP_OUT=<file> cargo test --release -p reify-eval-source --test sources_that_stop_compiling -- --nocapture the_list`.
It ran on 2026-12-16 at this leaf's branch with the generator change below,
on main `b0a9efd592`. No tracked `.ri` file differs between `76e793ee5d` and
`b0a9efd592`, and the branch adds only corpus files (excluded), so it swept
the same 1,332 files outside the corpus as this list (1,683 in all, 351 under
the corpus tree). Its rendering was read and not committed; the dated note
it generates was not edited.

**The generator change (this leaf).** Before it, a file the existing compile
refuses went to the census row "the existing compile refuses, and the
second output refuses too" with the second output's refusals of it
discarded, so a ruling's refusal in such a file was never classed by its
ruling. `tests/prd-gate/fixtures/dic_min_unread.ri` is such a file: the
existing compile refuses its `minimize k * k` (`E_OBJECTIVE_INERT`, an error),
and the second output refuses its `auto(free)`. The sweep now keeps a second
list, `refused_by_both` (`sweep.rs`), rendered as the section "Beside part 1:
the existing compile refuses too, and the second output refuses by a
ruling" (`report.rs`): each such file's refusals a ruling names, grouped by
ruling as part 1 is. The file's census category is unchanged, and its
refusals no ruling names are dropped, since it does not compile today
either. Pinned by `both_refuse_tests.rs`.

**The two sets.**

- `FreeAutoOnValue` ("`auto(free)` written for a value is a compile error"):
  part 1 lists 23 files and 44 refusals; the list beside part 1 lists
  `tests/prd-gate/fixtures/dic_min_unread.ri`, line 8. Together, 24 files and
  45 refusals, each at the line this list gives: the class (a) value files of
  "The sources", exactly. None of the three type-argument files or the
  placement fixture of "Unchanged by the rulings" is refused.
- `CostRobustnessTradeoffNotAccepted` ("`cost_robustness_tradeoff` is not
  accepted"): part 1 lists 2 files and 4 refusals,
  `examples/cost_robustness_tradeoff.ri` lines 160, 170, 180 and
  `tests/prd-gate/fixtures/cost_robustness_tradeoff_form.ri` line 30: class
  (b), exactly.

**Differences.** None, once the generator change is counted: without it,
`dic_min_unread.ri` would be the one class (a) file not classed by its
ruling. The sweep's Unexplained section names three files, none of them a
source of this list: `crates/reify-compiler/tests/fixtures/specialization_scope_permitted.ri`
(line 21, `UnresolvedName`), `examples/process/std_process_dfm.ri` (lines
187 and 197, `ConstraintExpressionNotBool`) and
`tests/prd-gate/fixtures/placement_b9_no_undeclared.ri` (line 9,
`ConstraintExpressionNotBool`). No file was refused as a program.

**Classes (c) to (e).** The second output accepts the sources that are in
those classes only (`cost_min_floor_infeasible.ri`, `discrete_mixed_money.ri`,
`objective_inherit_ambiguous.ri`, `subbody_objective_ignored.ri`): no ruling
of this list is a refusal there. A margin removed, an inheritance not made
and a line in braces counted as its writer's change an answer, not a
compile. The reports of an objective that reaches below, including the port
of `ObjectiveInert`, are leaf ψ₅'s (#12089), not yet built; the class (c) to
(e) sources in the table say what each would meet.
