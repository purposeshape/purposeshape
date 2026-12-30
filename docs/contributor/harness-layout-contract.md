# Harness-layout contract (C1/C2)

This contract governs the integration tests of the 5 **consolidatable crates**: the crates whose `Cargo.toml` sets `autotests = false` and lists every test target as an explicit `[[test]]` entry. The task-tier selector's crate set still comes from `harness_layout_consolidatable_crates` (the `_HL_CRATES` array in `tests/infra/harness-layout-lib.sh`), and `scripts/harness_layout.py check` reds any crate on which that set and `autotests = false` disagree. C1 says where a consolidated test-harness compile unit lives and how it declares its members; C2 is the anti-re-accretion drift guard, a code-line cap among its rules, that keeps those units bounded and keeps new standalone binaries from creeping back. It comes from PRD [`docs/prds/merge-gate-compile-cost.md`](../prds/merge-gate-compile-cost.md) §3 W1 / §5 C1/C2 (introduced by #5265). Every within-crate consolidation leaf is verified against it, and the guard that enforces it runs on every merge request; [Where each rule is enforced](#where-each-rule-is-enforced) names each enforcer by symbol.

## C1 — layout

**NAMING — the `main.rs` form.** A consolidated test-harness compile unit for topic `<topic>` in crate `<c>` is cargo's own directory target:

```text
crates/<c>/tests/harness_<topic>[_<subtopic>]/main.rs
```

and each member — a former standalone integration binary `crates/<c>/tests/<stem>.rs`, or a new test — lives beside it as `crates/<c>/tests/harness_<topic>/<stem>.rs`, declared from `main.rs` by a bare `mod <stem>;` (a nested `<stem>/…` file is declared by a `mod` in the member). `main.rs` resolves a bare `mod` against its own directory, so no `#[path]` is needed for a member. The only `#[path]` a `main.rs` root keeps is an include that escapes its directory, written relative to that directory:

```rust
#[path = "../common/mod.rs"]
mod common;
```

A bare `mod common;` in a `main.rs` root resolves to `harness_<topic>/common.rs` (or `harness_<topic>/common/mod.rs`), never to the retained `tests/common/mod.rs`; when neither in-dir file exists rustc refuses it, so the `#[path = "../<ident>…"]` form above is the only way to reach a retained `tests/` sibling. A `main.rs` root is the unit's root, never a member: the measure counts it in `root_lines` only, and rule (d) never reports it.

A unit's name must not equal another crate's test target: two same-named integration-test targets in one workspace make an unqualified `cargo test --test <name>` and an unqualified nextest `binary(<name>)` ambiguous. That is why reify-eval's auto-resolution unit is `harness_auto_resolution`, not `harness_auto_binding`, which is reify-compiler's.

**THE OLD SHAPE IS GONE.** β₁–β₅ (#9397–#9401) moved every live unit to the `main.rs` form, and δ (#9403) ended the old shape: an old-shape `tests/harness_x.rs` root is now a flat `[[test]]` entry, which the registration step refuses as a new standalone. Task texts written before this stream name `tests/harness_x.rs` for what is now `tests/harness_x/main.rs`.

**`cfg` GATES GO INSIDE THE MEMBER.** Gate a member with an inner `#![cfg(…)]` as its first line, never with an outer `#[cfg(…)]` on its `mod` line. An outer cfg that is false on the gate host leaves the file unread by rustc, so it is absent from the unit's dep-info, and the merge gate's dep-info step reds it as an undeclared member (rule (d)). The live roots' outer `#[cfg(unix)]` / `#[cfg(target_os = "linux")]` mod lines are true on every gate host, so they stay.

**MEMBER ORDER.** Never reorder existing `mod` lines: a `#[macro_use]` member's `macro_rules!` are in textual scope only for the members declared after it, so a reorder can change what compiles. rustfmt's default `reorder_modules` sorts each run of attribute-free `mod` lines, so for a root whose list is not alphabetical its output is a reorder: never apply rustfmt to a root, and read a `rustfmt --check` diff on one as that sort, not as a defect to fix. Put a new member's `mod` line next to its alphabetical neighbour, not at the tail, so concurrent additions spread across the list instead of colliding on its last line. The exception is a root whose order is a documented layering (`harness_ctor_conformance_survey`, see its row in the WHICH HARNESS table below): there a new member goes in its layer. No member `mod` line may carry `#[macro_use]` (none does today), so an insertion position never changes any member's macro scope.

**SUBTOPIC SPLITS.** A unit nearing the cap is split by carving a coherent subtopic into its own `harness_<topic>_<subtopic>/main.rs` (precedent: `harness_syntax_lowering`), never by cutting a numbered shard. Each resulting unit's members share one theme, and the new target name is the selector. Leo's ruling (R3, 2026-10-19): "Now, in A0, but cluster by subtopic rather than simply sharding by number (`harness_<topic>_<subtopic>`) so that each file has a coherent theme".

**WHICH HARNESS.** Choose a new member's unit by topic first. reify-cli's five units have an ordered placement rule, where the first match wins:

1. A test that uses none of the shared `crates/reify-cli/tests/common/` helpers goes to `harness_cli_surface`. That is the one reify-cli unit that does not include `tests/common/`, so the helpers are never compiled into it.
2. Else a test whose stem is `cli_check` or begins `cli_check_` goes to `harness_cli_check`.
3. Else a test whose stem begins `cli_eval_` goes to `harness_cli_eval`.
4. Else a test whose subject is GD&T or tolerancing (callouts, tolerance zones, conformance, virtual condition, datum-anchored zones) goes to `harness_cli_gdt`, split out of `harness_cli` by subtopic when that unit reached the cap (introduced by #4482).
5. Else it goes to `harness_cli`.

Because the first match wins, a `cli_eval_` test that uses no `tests/common/` helper is a `harness_cli_surface` member (for example `cli_eval_stock_extents`); `harness_cli_eval` and `harness_cli_gdt`, like `harness_cli` and `harness_cli_check`, include `tests/common/`.

Nothing enforces this rule mechanically, and two older `harness_cli` members (`corpus_no_bare_scalar`, `units_length_boundary_ledger`) use no `tests/common/` helper, so an existing member's placement is not evidence of the rule.

reify-compiler's units are chosen by subsystem, never by filename stem; nothing enforces this mechanically. Each unit holds:

| Unit | Holds |
|---|---|
| `harness_auto_binding` | the auto-binding subsystem. |
| `harness_builtin_registry` | the builtin-signature registry's compiler seam (`crates/reify-builtins` ← `src/builtin_registry.rs`); every later registry compiler-seam test joins it. |
| `harness_compilation_surface` | what you hand the compiler (compile API and builder, examples, pragmas), the declaration metadata that rides along (purpose, meta, doc, test markers), and corpus-wide sweeps that compile every committed `.ri`. |
| `harness_constructor_typing` | the builtin constructor families' static return types: the `expr.rs` `NoUserFunctions` classification ladder and the per-family `*_signatures.rs` resolvers behind it; every future constructor-family typing lock joins it. |
| `harness_ctor_conformance_survey` | the struct-ctor field-type conformance corpus survey; its rationale and retirement procedure live in its `generator.rs` header. Its `main.rs` lists the modules in layer order, where each module imports only from those above it, so a new module goes in its layer, not beside its alphabetical neighbour. |
| `harness_diagnostics_robustness` | compiler diagnostics and robustness: diagnostic coverage, unresolved-code auditing, guard and termination checks, default injection, implicit conversion and coercion mismatches, `cfg` and import gating, cross-module boundaries, determinacy, and the robustness worked examples. |
| `harness_doc_chunks` | doc-chunk truth enforcement: the MCP doc chunks checked against what the compiler accepts. |
| `harness_geometry_kinds` | the `GeometryOp` kind families' public-API contracts (the `VARIANT_COUNT` registry backstops); every future kind-family public-API lock joins it. |
| `harness_geometry_solver` | geometry, structural, solver, fdm and surface-finish compilation. |
| `harness_langcore` | the language core: type aliases, `let`, `priv`, parametric declarations and `spec`. |
| `harness_langcore_specialization_scope` | specialization scopes (`sub` blocks): their lowering, their validation and the compile pipeline end to end. |
| `harness_langcore_type_args` | type arguments: binding them to a constructor's declared parameters (arity, trailing defaults, the `E_TYPE_ARG_ARITY` diagnostic) and resolving applied structure, enum and alias types. |
| `harness_mechanics` | what a part DOES under load or motion: motion shaping, kinematics, dynamics, modal analysis, mechanisms and joints, tensegrity, buckling, flexures, FEA conformance and constitutive models. |
| `harness_modules_ports` | modules and namespaces, ports and entity composition, and the std-module tests that need a `tests/common/` helper. |
| `harness_modules_ports_name_resolution` | name resolution: the name-env policy, stdlib shadowing, strict visibility, import headers, program scope and `pub import` re-export. |
| `harness_modules_ports_stdlib` | the declared surface of shipped std modules (`std.ports` and its submodules, `std.io`, `std.stock`, `std.tolerancing`, `std.structural.physical`, the standard joint library, the `std.prelude` facade). |
| `harness_patterns` | pattern matching: `match` and enums, generic-enum binders and enum-variant construction. |
| `harness_physical_modeling` | what a part is MADE of and HOW it is made (materials, process, print envelope, stackup, nominal markers), the tests that consume units and constants, and the geometry-parameter primitives. |
| `harness_relate` | the `relate` / geometric-relations compile-time checks. |
| `harness_result_annotation` | results, objectives, expected-type pushdown, cross-module and cross-sub results, annotations and their payloads, and the ds sentinel. |
| `harness_statement_semantics` | what a STATEMENT means once its expressions check: quantified statements, constraints, tolerancing, the stdlib loader surface, selector coercion and resolution, lambdas and `generate`, string-interpolation lowering. |
| `harness_structure_declarations` | whether a DECLARATION is well-formed and a value built from it conforms: structures and fields, collections, options, constants, recursive shapes, constructor-field conformance and hashing, ambient structures, name shadowing. |
| `harness_traits` | traits and callable conformance: trait and assoc-type resolution, and a callable's declared argument and return types. |
| `harness_type_checking` | whether an EXPRESSION type-checks and what the checker says when it does not: operand guards (the diagnostic, not the unit algebra behind it), builtin argument signatures, receiver and member typing, literal and sentinel typing. |
| `harness_units` | the stdlib unit SURFACE: which symbols `stdlib/units.ri` ships, and how unit labels and literals round-trip. |
| `harness_units_materials` | the compiler-side unit MACHINERY (`UnitEntry` / `UnitRegistry`, the `unit`-declaration pre-pass, dimension resolution), plus materials, money, cost and affine. |

Three rules sit beside the table:

- A unit whose root has no `#[path = "../common/mod.rs"]` include stays without one, because the include charges the whole helper to the unit under rule (a). A test that needs a `tests/common/` helper goes to a topic neighbour that already includes it (for a std-module test, `harness_modules_ports`, not `harness_modules_ports_stdlib`), or calls `reify_test_support` directly.
- `harness_units` must keep existing and is never folded into `harness_units_materials`: [`docs/prds/v0_6/angle-units-surface-convergence.capability-manifest.md`](../prds/v0_6/angle-units-surface-convergence.capability-manifest.md) §C3 binds `unit_label_round_trip` to it.
- Five `harness_statement_semantics` members are there by batch scope, not subject: `aspect_massive_tests`, `analysis_stress_fn_compile`, `feature_datum_axis_example_tests`, `display_annotation_tests` and `display_style_appearance_tests`. Their placement is not evidence of the rule. Their relocation to a subject home is owned by #7478, which deletes this bullet with them.

reify-kernel-occt's five units have an ordered placement rule too, where the first match wins:

1. A test that uses any shared `crates/reify-kernel-occt/tests/common/` helper goes to `harness_occt_measurement`. That is the one reify-kernel-occt unit that includes `tests/common/`, so a `crate::common` use in any other unit fails to build.
2. Else a test whose subject is an OCCT boolean operation (BRepAlgoAPI fuse/cut/common, the n-ary single-pass fuse that pattern realization runs on, the splitter), or a guard on how boolean builds run, goes to `harness_occt_boolean`.
3. Else a test of the STEP export path goes to `harness_step_export`.
4. Else a test whose subject is the contract of one `OcctKernel` / `OcctKernelHandle` entry point goes to `harness_occt_kernel`, in the member for that entry point: an `execute` op family's parameter validation and results, a `query` or `export` kind, the kernel lifecycle, or the handle's request channel. These are the tests that occt-crate-internals D10 moved out of the in-file test modules of `src/lib.rs` and `src/handle.rs`, and new tests of that kind.
5. Else it goes to `harness_occt`, which holds one member per feature or behaviour: an operation exercised end to end against its closed forms, history records or guards (the `*_integration` members), a kernel-registration path, or a diagnostic.

Rules 4 and 5 split by subject, not by what a test imports: every test under `tests/` reaches only the crate's pub surface, and most `harness_occt` members use no reify crate beyond `reify_kernel_occt` and `reify_ir`. Only rule 1 is enforced, by the compiler and only in the direction stated: a `tests/common/` consumer placed elsewhere fails to build. An existing member's placement is not evidence of the rule: the older `harness_occt_kernel` member `handle_step_export` is a STEP-export test, and `harness_occt/extrude_integration` tests the parameter validation of `execute`'s extrude.

reify-syntax's three units have an ordered placement rule too, where the first match wins:

1. A test whose stem ends `_lowering_tests` (the CST→AST `lower_*` pass of `crates/reify-syntax/src/ts_parser.rs`) goes to `harness_syntax_lowering`.
2. Else a test whose subject is the tree-sitter grammar itself goes to `harness_syntax_grammar`: a test that drives a `tree_sitter::Parser` or reads the CST, normally through the shared `tests/common/` helpers (`make_ts_parser`, `find_cst_node`, `find_outermost_cst_nodes`), or that sweeps the tracked `.ri` corpus (`common::tracked_corpus`). That is the one reify-syntax unit that includes `tests/common/`, so a `crate::common` use in any other unit fails to build.
3. Else it goes to `harness_syntax`: tests of the `reify_syntax::parse` / check-and-lower surface, meaning the AST it returns and its diagnostics. Its shared helper member `parse_error_lookup` lives there with all its users.

Rule 1 wins over rule 2: `fault_backstop_lowering_tests` drives a `tree_sitter::Parser` and is a `harness_syntax_lowering` member. Rule 2 matches by subject, not by import: a test that drives a `tree_sitter::Parser` through helpers of its own, using no `tests/common/` module, still belongs in `harness_syntax_grammar`. Only rule 2's include is enforced, by the compiler and only in the direction stated: a `tests/common/` consumer placed elsewhere fails to build. Neither `harness_syntax_lowering` nor `harness_syntax` includes a module from outside its own directory, and none of their members uses `crate::common`, so `tests/common/` is compiled into `harness_syntax_grammar` only. Keep it that way: an include is compiled once per including binary (EXTERNAL INCLUDES ARE IN SCOPE, under C2 (a)), and here that would also run `common`'s own `#[test]` fns (`common::tracked_corpus::*`, one of which spawns `scripts/reify_path_attribution.py`) in more than one binary. Re-check this before moving a module between reify-syntax units.

reify-eval's units are chosen by subsystem, never by filename stem; nothing enforces this mechanically. Each unit holds:

| Unit | Holds |
|---|---|
| `harness_auto_resolution` | the eval side of auto type-parameter resolution (backtracking search, binding-site enumeration, `sub` override, completion, determinism, topology-fingerprint trigger, resolved-value population) and auto-resolution outcomes, such as a tradeoff form's resolved value. Its compile-side counterpart is reify-compiler's `harness_auto_binding`. |
| `harness_cache` | incremental recompute and caching: freshness, warm state, the unified DAG, compute cache keys and the persistent cache, demand-scoped recompute (`selective_demand_*`), keyed realization-cache eviction at the edit seam (`selective_eviction_*`), and what a selective-warm tessellate re-runs. |
| `harness_constraint_verdicts` | what checking and solving REPORT about declared constraints, relations and objectives: verdicts, refutation proofs, `Indeterminate` reasons, relate verification and failure carriers, objective consumption. |
| `harness_corpus_gates` | corpus-wide gates over curated `.ri` directories and over reify-eval's `.ri` invariant corpus; every future corpus-wide gate joins it. |
| `harness_dynamics` | dynamics and trajectory. |
| `harness_engine` | engine-level end-to-end tests, each driving an `Engine` entry point (`eval`, `eval_cached`, `load`, `build_outputs`, `tessellate_snapshot`, `redispatch_geometry_consuming_compute_nodes`) over inputs the test constructs. |
| `harness_fea_linear_solve` | the elastic-static linear-solve seam end to end: tier choice, the engine's solve policy, coded stops, replay of the strategy Info, and thread bit-identity. |
| `harness_fea_solver_e2e` | FEA and solver end to end: FEA producers and loads, design-optimisation loops, tensegrity form-finding, objectives, multi-load cases, kinematics, the as-printed path, FDM. |
| `harness_geometry` | geometry ops and handles, symbolic geometry, edge-class selectors, orientation builtins, trait eval (associated fns, member merging), and the Contract C length-unit tests. |
| `harness_kernel_realization` | kernel queries, kernel registration, pin and version enforcement, and realization; every new realization-subsystem test joins it. |
| `harness_mechanism` | mechanism builders and diagnostics, interference, the lumped modal producer, per-joint-kind actuator and kinematic limits. |
| `harness_milestone_integration` | the M8/M9 milestone acceptance corpora, taking `.ri` source through parse → compile → eval/check. A test pinning an engine entry point on inputs it constructs goes to `harness_engine`. The `m5_`/`m6_`/`m10_`/`m11_` corpora are grandfathered standalones. |
| `harness_modal` | modal-analysis author-surface end-to-end tests, for both the FEA `modal_analysis` producer and the lumped mechanism producer. |
| `harness_process_dfm` | process and DFM. |
| `harness_stress_scenarios` | language and geometry robustness scenarios over `.ri` fixtures; not FEA. |
| `harness_sweep` | sweeps, lofts, swept extrusions. |
| `harness_tolerance` | value semantics: `value_` (what a cell's value is), `undef_` (what it degrades to), `result_` (recovery and matching), `tolerance_` (the tolerance algebra). |
| `harness_topology_selector` | topology attributes, selectors and their vocabulary, structural queries, shells. |

Rules beside the table:

- These units include a helper from outside their directory, and each holds every harness consumer of it: `harness_cache` (`common/differential.rs`, plus `common/kernel_recording.rs` through its `unified_dag_geometry_executors` member), `harness_corpus_gates` (`common/eval_gate_support.rs`), `harness_fea_solver_e2e` (`common/mod.rs`, i.e. `common::as_printed`, plus `common/failed_diagnostics.rs`) and `harness_mechanism` (`common/numeric_cell.rs`). A test needing one of these helpers joins that unit, because a second including unit compiles a second copy, charged under rule (a). `harness_engine` includes nothing from outside its directory.
- Two kinds of constraint-report test stay in `harness_engine`: one that uses its `underdetermined_support` module, which a module in another binary cannot reach, and one that pins how a single `Engine` entry point attributes reports, as `viewport_unmeasured_attribution` does for `Engine::tessellate_snapshot`.
- `fea_in_the_loop_producer` and `fea_bracket_minimize_mass_e2e` stay `harness_fea_solver_e2e` members under those stems: test-scoped atoms of `REIFY_HEAVY_NEXTEST_FILTER` (`scripts/heavy-test-filter-lib.sh`) name them, and `tests/infra/test_heavy_filter_atoms.sh` checks the declaration. `fea_threads_bit_identity` stays a `harness_fea_linear_solve` member under its stem for the same reason. Never put a cheap test in any of these members: the atom moves every test of that stem off the gate (Assertion G).
- A test that installs a `#[global_allocator]` stays standalone (`realization_cache_alloc`, `realization_cache_alloc_rotating_options_hash`).
- `harness_stress_scenarios` links only the OCCT kernel. Add no kernel anchor to it; `crates/reify-eval/Cargo.toml` documents the dead-strip invariant.
- A new reify-eval unit needs no `.config/nextest.toml` row, because the `occt` test group takes `package(reify-eval)` whole.

Then check headroom. After a build of the unit's tests, `python3 scripts/harness_layout.py measure` prints every unit's code lines, breakdown and `headroom=`; a unit with an advisory `approaching-cap` WARN line is near the cap, so split it by subtopic rather than add to it.

**TEST IDS CHANGE BY DESIGN (invariant I3).** Declaring the moved file under its ORIGINAL stem is what gives the merged test a stable, predictable module path GOING FORWARD (post-consolidation selectors are `<file>::<test_name>`) — it does NOT preserve the pre-consolidation id. The files being consolidated declare their `#[test]` fns at file top level with no enclosing `mod`, so before consolidation the nextest test name has NO module prefix and the binary id is `<crate>::<file>`; after, the binary id becomes `<crate>::harness_<subsystem>` and the test name gains the `<file>::` prefix. Both halves of the id change (measured, task #5283: `reify-compiler::trait_bounds_tests both_bound_check_paths_combined` -> `reify-compiler::harness_traits trait_bounds_tests::both_bound_check_paths_combined` — space-separated, the form `cargo nextest list` actually prints; `binary$test` appears nowhere in this repo). Consolidation IS layout-only in that no `#[test]` fn is added or removed (invariant I3) — it is NOT test-id-preserving. A hand-written `binary(…)`/`test(=…)` selector naming a former id must be updated in the same diff; nothing in-repo does today (no script/nextest-override/heavy-filter selects a consolidatable stem) — `stale_selector_violations` in `scripts/harness_layout.py` ENFORCES that rather than asserting it in prose (PRD §6 BT-2; rule (e) under C2), and verify.sh's failed-only retry is unaffected — it derives `test(=…)` at run time from its own attempt-0 and refuses on tree_oid drift (`scripts/verify.sh` `retry_failed_only`).

**WITHIN-CRATE ONLY (invariant I2).** Consolidation never moves a test across a crate boundary; `harness_<subsystem>.rs` only ever absorbs `tests/*.rs` from its OWN crate. Cross-crate test motion is out of contract.

**THE 7 NAMED OVERRIDE BINARIES ARE NEVER CONSOLIDATED (invariant I1).** Seven standalone integration binaries stay standalone forever (separate compile units by deliberate design — distinct harness/`#[should_panic]`/single-focus semantics that a shared harness would break):

```text
determinism, analytical_validation, modal_benchmarks   (reify-solver-elastic)
buckling_smoke, fea_diagnostics_e2e                     (reify-eval-fea-tests)
tensegrity_t0a, representation_within_assertion         (reify-eval)
```

The two that live in a consolidatable crate are explicit `[[test]]` entries in `crates/reify-eval/Cargo.toml`, like any other standalone.

**NOT A CAP-OVERFLOW DESTINATION** (decision, #6461). None of the 7 is a place to park a module whose thematic home is a capped harness in order to relieve that harness's cap pressure. Each still grows freely with its OWN thematic content; what is refused is importing a module foreign to its focus for cap relief. Rule (a) already names the remedy (SPLIT, never raise the cap), and spilling into an override is that same accommodation by another route; it also destroys the single-focus property I1 keeps these binaries standalone for. No guard enforces it: "thematically foreign" is not mechanically decidable.

**UNCAPPED BY DESIGN** (verdict, #7004). The cap is a consolidation-SIZING parameter bounding the PRODUCT of a merge (PRD §3 W1 / §5 C1); an override is never a merge product, so its own growth raises only its own recompile. This is not override-specific: rule (a) caps harness units only, so every standalone test target is uncapped, and some grandfathered standalones are larger than the largest override. Capping only the 7 would be a new asymmetry, so #7004 rejected extending rule (a) to them. REVISIT TRIGGER: the verdict rests on the 7 staying small and single-focus. If one nears the cap, reopen the question here, treating the grandfathered standalones as part of the same question.

## C2 — anti-re-accretion

Every rule here is `scripts/harness_layout.py`'s. The engine's verdict lines read `HARNESS_LAYOUT FAIL crate=<c> unit=<target> file=<path> reason=<token> [key=value …]`, ending with a `HARNESS_LAYOUT SUMMARY` line. Rules (a) and (d) read each harness unit's rustc dep-info, so they run after a build: the gate runs `check-dep-info --left-out <the debug pass's left-out file>` right after its debug pass's build, before that pass lists or runs anything, at the merge, background and task roles (task 12926), and a developer runs `measure` or `check-dep-info` after building the unit's tests.

### (a) CODE-LINE CAP

Every harness compile unit — its root `harness_<topic>/main.rs` plus every other `.rs` file its dep-info lists, in its own directory or outside it — is within the cap, `CAP_CODE_LINES` in `scripts/harness_layout.py`, measured in code lines. A code line is a non-blank line of the shared Rust lexer's production view, read through `scripts/rust_lexed_source.py`: comments, doc comments, blank lines and string-literal interiors are not code; attributes are. Data files a unit reads with `include_str!` are in its dep-info but never counted; the breakdown reports them as `data_files=`. Read a unit's measure with `python3 scripts/harness_layout.py measure` after a build. A unit that grows past the cap must be SPLIT by subtopic (see SUBTOPIC SPLITS under C1), never allowed to balloon unbounded — and never accommodated by raising the cap, which would loosen the C2 ratchet to fit its first offender (R2). Parking the overflow in one of the 7 override binaries instead is likewise refused — see NOT A CAP-OVERFLOW DESTINATION under the overrides above (introduced by #6461).

**SUBJECT: harness compile units ONLY.** Every OTHER test target in these 5 crates — the 7 override binaries and the grandfathered standalones — is UNCAPPED BY DESIGN, not by omission: the cap is a consolidation-SIZING parameter, and neither is a consolidation product. Rationale: UNCAPPED BY DESIGN under the overrides above (introduced by #7004).

**APPROACHING THE CAP IS ITSELF A SIGNAL.** A pure pass/fail cap only speaks on the commit that finally breaks it — by which point the author owes an unrelated split before their own change can land. So rule (a) also emits an ADVISORY `reason=approaching-cap` WARN once a unit reaches `WARN_PCT` percent of the cap (beside `CAP_CODE_LINES`), surfacing the squeeze in routine gate output while there is still headroom to act. Advisory means EXACTLY that: no exit-code change, no `violations=` increment; it is counted in `warnings=`. The remedy for a warning unit is the same as for an over-cap one: rule (a)'s SPLIT. A former WARN-set ratchet (`_KLOC_WARN_KNOWN`, which turned a unit ARRIVING above the warn line red) was deleted in #8700 under ruling §D-K8-2 (`plans/gap-fill-deliberation-reify-20261016.md`).

**EXTERNAL INCLUDES ARE IN SCOPE.** A root may `#[path]`-include a file that escapes its directory — in this tree the shared `tests/common/` helpers. rustc compiles a SEPARATE COPY of such a file into every including binary, so those lines are real per-unit compile cost and the cap governs them; charging the same helper to two units is two real compilations, not double-counting. Excluding them would leave this ratchet guarding a quantity it does not define, and would be directionally exploitable (move code into `tests/common/`, `#[path]`-include it, cap evaded). Dep-info attributes them with no resolver: an external is a `.rs` prerequisite outside the unit's directory, counted in every unit that lists it.

### (b) REGISTRATION

Enforced by `scripts/harness_layout.py`:

- **Every tracked test file is a cargo test target** (`registered`). Every tracked `tests/<f>.rs` and `tests/<d>/main.rs` of a workspace package is a test target of that package; in an `autotests = false` crate an unlisted file is never compiled, so it reds `reason=unregistered-test-file`. A `[[test]]` entry naming a file git does not track reds `reason=orphan-test-target`.
- **Entry shape** (`test-entry-shape`). In an `autotests = false` crate every `[[test]]` entry has an explicit `path`, the path is `tests/<stem>.rs` or `tests/<dir>/main.rs`, `name` equals the stem (the directory name for `main.rs`), and a `main.rs` unit's directory is named `harness_*` (the selector's `harness_*/*` arm relies on it). Once a `package.metadata.reify-scope.harness_consolidatable` key exists, it must equal `autotests == false`.
- **The crate set agrees** (`crate-set-disagrees`). `harness_layout_consolidatable_crates` names exactly the packages with `autotests = false`. A package with `autotests = false` that it omits reds `detail=explicit-not-listed`, and a crate it names without `autotests = false` reds `detail=listed-not-explicit`, so flipping a crate's `autotests` and editing `_HL_CRATES` land in the same diff.
- **The standalone set never grows** (`check-registration`). A standalone is any `[[test]]` path that is not `tests/harness_*/main.rs`. Comparing each `autotests = false` crate's standalones at a base revision with the working tree, every standalone the tree adds reds `reason=standalone-added`. Membership is by path, so renaming a grandfathered standalone is refused too. The base is `HEAD` during a merge, `HEAD^1` on a merge commit, and `merge-base main HEAD` otherwise; a base that cannot be derived reds `reason=cannot-derive-diff`, never a silent pass.

A new test in one of these 5 crates is consolidated into a `harness_<topic>/` unit as `mod <stem>;` per C1. Adding a standalone is refused: "the grandfather baseline only shrinks; growing it is superseded" (Leo, 2026-07-22). The exact remediation wording is the engine's stderr `[hint]` line for each reason (`HINTS` in `scripts/harness_layout.py`).

### (c) STRUCTURED VERDICT

Every pass/fail is emitted as a machine-parseable token line (NOT a log-scrape) so a failing developer reads the exact offending crate, unit, file and reason directly. The dep-info rules print:

```text
HARNESS_LAYOUT FAIL crate=<c> unit=<target> file=<main.rs> reason=dep-info-missing
HARNESS_LAYOUT FAIL crate=<c> unit=<target> file=<path> reason=dep-info-missing-file dep_info=<.d>
HARNESS_LAYOUT FAIL crate=<c> unit=<target> file=<path> reason=dep-info-stale dep_info=<.d>
HARNESS_LAYOUT FAIL crate=<c> unit=<target> file=<path> reason=undeclared-member
HARNESS_LAYOUT FAIL crate=<c> unit=<target> file=<main.rs> reason=exceeds-cap code_lines=<n> cap=<n> root_lines=<n> module_lines=<n> module_files=<n> external_lines=<n> external_files=<n> data_files=<n>
HARNESS_LAYOUT WARN crate=<c> unit=<target> reason=approaching-cap code_lines=<n> cap=<n>
HARNESS_LAYOUT PASS crate=<c> unit=<target> code_lines=<n> cap=<n> root_lines=<n> module_lines=<n> module_files=<n> external_lines=<n> external_files=<n> data_files=<n> headroom=<n>
HARNESS_LAYOUT SUMMARY units=<n> violations=<n> warnings=<n> measured=<n> externals=<n> left_out=<n>
```

`check`'s rules print, besides rule (b)'s registration lines, rule (e)'s two stale-selector forms and a SUMMARY of their own:

```text
HARNESS_LAYOUT FAIL crate=<c>|- unit=<binary arg> file=<surface> reason=stale-selector rule=structured atom='binary(<arg>)' key=<toml key>|REIFY_HEAVY_NEXTEST_FILTER
HARNESS_LAYOUT FAIL crate=- unit=<stem> file=<path> reason=stale-selector rule=free-text atom=<atom> line=<n>
HARNESS_LAYOUT SUMMARY units=<n> violations=<n> warnings=<n> packages=<n> explicit=<n> targets=<n> structured_atoms=<n> text_atoms=<n> member_stems=<n>
```

`crate=` on a structured line is the atom's `package()` argument when it has exactly one. `packages=` counts the workspace packages, `explicit=` those with `autotests = false`, `targets=` the test targets of every workspace package; `structured_atoms=` counts the `binary()` atoms of the structured surfaces, `text_atoms=` the atoms found in free text, and `member_stems=` the stems rule (e)'s free-text half rejects.

PASS lines are `measure`'s only. `measured=` counts the units with fresh dep-info and `externals=` those with an external include. `left_out=` counts the units skipped because `--left-out <file>` named them: the file names, one nextest binary id per line (`<crate>` for a lib, `<crate>::bin/<name>` for a bin, `<crate>::<name>` for a test), the programs the build did not build, and an id naming no lib, bin or test target of a workspace package is an unreadable input (exit 2). Without the option every unit is checked (task 12926). A WARN is ADVISORY: it never changes the exit code and is never counted in `violations=`. The remedy hint for each reason goes to stderr as `[hint] <reason>: …` (`HINTS` in `scripts/harness_layout.py`).

On exceeds-cap, `code_lines=` is the WHOLE-UNIT total, and the breakdown fields decompose it as

```text
code_lines = root_lines + module_lines + external_lines
```

so an operator reading an ARCHIVED merge-verify log can tell the three remedies apart without re-deriving anything by hand:

- `module_lines` dominates -> SPLIT a subtopic out into its own unit (SUBTOPIC SPLITS under C1; `module_files` says across how many files);
- `root_lines` dominates -> trim the root;
- `external_lines` dominates -> the unit is over ONLY because of a shared out-of-directory include (a `tests/common/` helper), so move the including members — and the include with them — into their own harness.

### (d) NO UNDECLARED MEMBER

Members are declared by bare `mod <stem>;` lines. A `.rs` file tracked under a harness unit's directory that rustc did not read when it compiled the unit is never compiled: its `#[test]` fns vanish silently — no compile error, no link error, no test-count signal — and the tree stays green with strictly LESS coverage than a reader of the source tree would assume. rustc's dep-info lists every file it read, so such a file is absent from the unit's dep-info, and the gate's `check-dep-info` step, run right after the debug pass's build at the merge, background and task roles, reds it `reason=undeclared-member`, naming the file. The step first proves the dep-info fresh: a unit with no dep-info, one listing a file that is gone, or one older than a `.rs` file it lists reds `dep-info-missing`, `dep-info-missing-file` or `dep-info-stale` instead, never as undeclared, since adding a member edits a listed parent. An entry rustc recorded by absolute path is read as the workspace file it names when it lies under the worktree, or under the canonical build path a target directory's `.reify-build-root` stamp names: `scripts/canon_run.py` builds a stamped target with the tree mounted there, a mount the gate step runs outside. This mechanizes a hazard already named in a commit message — 46a65f5181: "an unregistered file is never compiled, so its tests would be silently absent... a vacuous pass".

**REMEDY** for a genuine FAIL here (the stderr hint names it too): either (i) DELETE the orphaned file, if it should never have been compiled (a stale leftover from a move); or (ii) DECLARE it with a plain `mod <file>;` and make the file's first line

```rust
#![cfg(any())]
```

— never `#[cfg(any())]` on the `mod` line, which leaves the file unread by rustc (see the `cfg` rule under C1). Under (ii) the file must still parse as Rust: rustc reads and parses a module file before it honours the file's inner `#![cfg]`, which is also why the file lands in dep-info. A fixture that is not valid Rust (a deliberately malformed source, say) cannot take (ii): move it out of the unit's directory, or delete it under (i). Use (ii) for a file that must stay in the module dir but is deliberately never compiled (e.g. a colocated fixture meant to be read via `include_str!`, not `mod`-ed in) — a permanently-false `cfg(any())` is deliberate over some other silent exclusion: it keeps the file's existence at least VISIBLE to a reader of the root, rather than structurally invisible to both this rule and rustc.

**LANDING PRECONDITION.** Like rule (e), the BT-2 stale-selector check, rule (d) is a WHOLE-TREE check, not diff-scoped — unlike rule (b)'s `check-registration`, which is diff-scoped precisely because a whole-tree live scan of a growth rule re-fires on every innocent downstream rebaser once such drift is on main (the 5260/5266/5288 thrash that motivated the first diff-scoped gate, task 5300). That tradeoff is only sound because the precondition was actually MEASURED, not assumed: on 4a9f2d6d4c the live tree held 31 harness roots and 585 module-dir member files across the 5 consolidatable crates, with 0 undeclared and every module dir flat (no nested subdirs). Re-measured on task #6121: 32 roots and 589 member files, still 0 undeclared and still flat. Both figures are historical anchors for the commit named beside them, not running totals — the roots figure grows as consolidation leaves land. Of that drift #6121 itself contributed exactly +1 root and +0 member files: splitting `stress_*` out of harness_fea_solver_e2e into harness_stress_scenarios MOVED seven files between two module dirs, adding and removing none, so the member count is invariant under a split. The +4 members came from other work landed since 4a9f2d6d4c. Measured again for ε₁ (#9404) by the dep-info step itself: 52 units, every one with fresh dep-info, 0 undeclared. Should such drift ever land on main regardless, this whole-tree check will re-fire on every innocent rebaser until it is fixed — the remedy there is to fix the drift, not to loosen this rule.

### (e) NO STALE SELECTOR

A selector naming a binary that does not exist selects nothing (`binary(…)`, silently) or hard-errors (`--test …`). `check` (`stale_selector_violations` in `scripts/harness_layout.py`) judges every selector atom by one of two rules:

- **Structured** (`rule=structured`). Every `filter` and `default-filter` string in `.config/nextest.toml`, and the `REIFY_HEAVY_NEXTEST_FILTER` export of `scripts/heavy-test-filter-lib.sh`, is parsed as a nextest filterset. A `binary(<matcher>)` atom is judged per package: its scope is the workspace packages matched by every `package()` argument that is a direct term of a conjunction enclosing it (every package when there is none; a subtracted `- package()` or a negated `not package()` never narrows it), and it is stale when no cargo target of a package in scope matches it under nextest's name matchers (`=`, `~`, `/regex/`, `#glob`, a bare glob). Every cargo-metadata target counts (lib, bin, test, bench, example); a build script never does. A surface that is absent contributes nothing; one that cannot be parsed or sourced, or that exports an empty filter, is an unreadable input (exit 2).
- **Free text** (`rule=free-text`). Every other `binary(<id>)` or `--test <id>` on a tracked line under `scripts/` or `tests/infra/`, or in `.config/nextest.toml` (its comments included), is stale when `<id>` is a harness member's stem: the stem of a tracked `.rs` file in a harness unit's directory other than `main.rs`. Such a file's tests run in its unit's binary, so its stem names no binary. An atom that a structured value of the same file carries is judged by the structured rule only, and the member's own fixtures, `tests/infra/test_harness_layout.py`, are not scanned.

The remedy (the stderr hint): select a member's tests as `binary(harness_<topic>) & test(/^<member>::/)`, and name the unit, not the member, in prose. Like rule (d) this is a whole-tree check. The member `tests/infra/test_harness_layout.sh` runs it at every tier, and its live floors on `structured_atoms` and `member_stems` keep it from passing vacuously. DELIBERATE LIMIT: a `test(=<name>)` selector naming a pre-consolidation test name is not decidable from the tree, since test names exist only in a compiled `cargo nextest list`.

## The grandfathered standalones

When the grandfather baseline was generated (df2911dff4, task #5265, 2026-07-19) the pre-consolidation tree held 869 un-consolidated standalone `tests/*.rs` across these 5 crates; these figures are historical anchors for that commit, not running totals. Consolidation leaves shrank it in step with each move. Since δ (introduced by #9403) the remaining grandfathered standalones (218, plus the 2 overrides) are explicit `[[test]]` entries in `crates/reify-eval/Cargo.toml`, and the registration step keeps that list shrink-only: a consolidation leaf deletes an entry in the same diff that folds its file into a harness unit.

## Where each rule is enforced

| Rule | Enforcer | Where |
|---|---|---|
| (a) code-line cap, advisory WARN, (c) structured verdict | `cap_violations` / `approaching_cap` over `measure_units` in `scripts/harness_layout.py` (`check-dep-info`; `measure` adds the PASS read-out) | the gate's planner step `scripts/reify_verify/build.py::_dep_info_check`, right after the debug pass's build at merge, background and task |
| (d) no undeclared member, and the dep-info freshness proof before it | `dep_info_violations` (`prove_fresh`, `undeclared_members`) in `scripts/harness_layout.py` (`check-dep-info`) | the same planner step |
| The unit measure (re-measure a unit with this) | `python3 scripts/harness_layout.py measure`, after a build | — |
| (b) every tracked test file is a target; entry shape; the crate set agrees | `registered_violations` / `entry_shape_violations` / `crate_set_violations` in `scripts/harness_layout.py` (`check`) | the member `tests/infra/test_harness_layout.sh`, at every tier |
| (b) the standalone set never grows | `registration_violations` in `scripts/harness_layout.py` (`check-registration`) | the planner step in `scripts/reify_verify/build.py::STATIC_GATES`, in every role that runs the Rust family |
| (e) I3 / PRD §6 BT-2: no stale selector names a binary that does not exist | `stale_selector_violations` in `scripts/harness_layout.py` (`check`) | the member `tests/infra/test_harness_layout.sh`, at every tier |
| The consolidatable-crate set: `autotests = false` in the crate's `Cargo.toml`; the selector's copy, held equal to it | `harness_layout_consolidatable_crates` (`_HL_CRATES`) in `tests/infra/harness-layout-lib.sh`; the agreement: `crate_set_violations` in `scripts/harness_layout.py` (`check`) | — |

The hermetic proofs of every engine rule are the member `tests/infra/test_harness_layout.py`. Every rule moved into the engine with the cargo-native harness-layout stream ([`docs/prds/v0_6/cargo-native-harness-layout.md`](../prds/v0_6/cargo-native-harness-layout.md)).
