# Capability manifest — cross-module-lexical-scoping

**PRD:** `docs/prds/v0_6/cross-module-lexical-scoping.md` · **Decomposed:** 2026-12-08 · **As-of:** main `56c7018748` (2026-12-08; anchors by symbol, never by line).

Machine-readable twin: `cross-module-lexical-scoping.capability-manifest.yaml`, stamped with real task ids by `commit_planning`. The sidecar is normative for `delivered_check` descriptors and current verdicts; the rows below are rendered from it.

**Labels.** Eighteen leaves: α β γ δ ε ζ η θ ι κ λ μ ν ξ ο π ρ ω. Three adopt existing tasks and keep their ids: γ adopts #11339, ν adopts #11206, ξ adopts #10456 (PRD §6). Every block's `task_id` is null until the stamp.

**Signal leaves: ξ and ρ.** ξ closes the leak last; by its prerequisites (ι, κ, λ, μ, δ, β, and through them γ, ε, ζ, η, θ) every behaviour bullet of PRD §0 except the old-engine refusal has landed when it is done, and its own signal is the private-name error. ρ depends on ξ and ο, so ρ done means every bullet of §0 holds, the refusal of S-01 and S-05 included, and an author can find the rule in the documentation. ω is not a signal leaf: its signal is the header stamp, not the goal, and naming it would read the PRD as undelivered until the bookkeeping step. ν (new core, no CLI surface before #10551) and π (ratchets) are not on the §0 surface.

**Evidence for cells: cell id plus harness member, not a fixture path.** A cell is a directory of modules run by one member of the existing `harness_cli` binary, `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs`, with its baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`; a leaf's cells are delivered when their rows are gone from that baseline. The cells live beside the harness under `crates/reify-cli/tests/fixtures/`, not in `tests/prd-gate/fixtures/`, which holds single files. This is a recorded deviation from the PRD fixture standard (PRD §7; `tests/prd-gate/README.md` → "Where fixtures live"), so this manifest cites cells by id (F-01, D-06, …) from `docs/prds/v0_6/cross-module-lexical-scoping.cells.md`.

**Why the cell signals are `manual`.** The natural mechanical form, an `expect: absent` grep for a cell's row in `known_failures.toml`, does not match on main today because α has not created the file. The polarity lint (`shared.delivered_check_polarity`, dark-factory) rejects such a check as `vacuous_absent`: it is green before its producer lands and gates nothing. Each cell-owning leaf therefore carries one `manual` capability naming its cells, plus present-checks on constructs the leaf must add. Once α has landed, the row-absent checks become sound and can be added as a three-write correction (`.yaml`, this file, the producer's `metadata.delivered_checks`).

**Polarity.** Every grep and path check was run against `main` at `56c7018748` with `git grep -nE -e <pattern> main -- <paths>` (or `git cat-file -e main:<path>`), and the whole set was linted with `shared.delivered_check_polarity.lint_delivered_checks` against `main`, passing each block's declared files. Every `present` check matches nothing today and every `absent` check matches today. Each present pattern was also run against sample post-landing lines to confirm that it can go green. The measured command and result are appended to each binding in the sidecar. One finding, a non-blocking `warn: absent_overbroad` on θ's check, is expected: θ's call sites sit in files the architect acquires.

**Accepted gaps.** Patterns are anchored to the declaration that carries the capability (a struct, a field, an enum variant, an emission site), not to bare tokens, so prose and doc comments neither satisfy a present-check nor keep an absent-check red. Each gap is named in its binding. Three present-checks need the decompose session to keep a string out of a file: ζ and λ check for this PRD's slug in `compiler-module-namespace.md` and `cross-module-parametric-alias-propagation.md`, so the session must not write it there itself. ο's check expects the language server to call the new function through the path `program_scope`, so ο's task text must say so.


## α: cell harness and known-failures baseline

Phase 0 ledger. Cells are cited by id plus the harness member, not by fixture path: a cell is a directory of modules, so the cells live under crates/reify-cli/tests/fixtures/ beside the harness that runs them (PRD §7, a recorded deviation from the tests/prd-gate/fixtures/ standard).

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| harness-member-file | PASS | built here: the harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs`, one member of the existing harness_cli binary, running all 85 cells through the reify binary. Measured at main 56c7018748: `git cat-file -e main:crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` -> absent. | `present` path `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` |
| harness-member-registered | PASS | built here, in crates/reify-cli/tests/harness_cli.rs: a `#[path]` plus `mod cli_lexical_scoping_cells;` line in the existing harness root (no new test binary). The harness root exists on main and registers every member this way. Measured at main 56c7018748: `git grep -nE -e 'mod cli_lexical_scoping_cells' main -- crates/reify-cli/tests/harness_cli.rs` -> rc=1, 0 line(s). Widened by #9397: cargo-native-harness-layout β₁ moved the root to `crates/reify-cli/tests/harness_cli/main.rs` (a member there is a bare `mod` line), so the check names both root shapes and matches either. | `present` grep `mod cli_lexical_scoping_cells` in `crates/reify-cli/tests/harness_cli.rs` or `crates/reify-cli/tests/harness_cli/main.rs` |
| baseline-file | PASS | built here: `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, one row per failing cell, each citing a live owning task (INV-SF-5); A-10 and A-12 start in it, owned by λ. Measured at main 56c7018748: `git cat-file -e main:crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml` -> absent. | `present` path `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml` |
| baseline-only-shrinks | PASS | built here: a baselined cell that meets its expectation fails the member, naming the row to delete; no wall-clock assertion; no cell's wrong output pinned as text. | manual: Behavioural property of the member; verified by the member's own self-test (flip one baselined cell's expectation and see the named-row failure). |

## β: the call node carries the callee; both engines look it up exactly

Contract C-I1..C-I9 for functions. Held-file edits per PRD §5 need metadata.old_core_release.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| def-ref-identity | PASS | built here, in crates/reify-core/src/identity.rs: `pub struct DefRef { module: ModulePath, name: String }` in reify-core's identity.rs (C-I1). The file exists on main. Measured at main 56c7018748: `git grep -nE -e 'pub struct DefRef([^A-Za-z0-9_]\|$)' main -- crates/reify-core/src` -> rc=1, 0 line(s). | `present` grep `pub struct DefRef([^A-Za-z0-9_]\|$)` in `crates/reify-core/src` |
| entity-path-retired | PASS | `grep:crates/reify-core/src/identity.rs` today defines the unused `EntityPath`, which DefRef replaces (C-I1). Bound to the struct definition, so prose naming the retired type does not keep the check red. Measured at main 56c7018748: `git grep -nE -e 'pub struct EntityPath' main -- crates/reify-core/src` -> rc=0, 1 line(s). | `absent` grep `pub struct EntityPath` in `crates/reify-core/src` |
| fn-ref-type | PASS | built here: `pub struct FnRef { def: DefRef, params: Vec<Type> }` in new crates/reify-ir/src/fn_ref.rs (C-I7). Measured at main 56c7018748: `git grep -nE -e 'pub struct FnRef([^A-Za-z0-9_]\|$)' main -- crates/reify-ir/src` -> rc=1, 0 line(s). | `present` grep `pub struct FnRef([^A-Za-z0-9_]\|$)` in `crates/reify-ir/src` |
| call-node-callee-field | PASS | built here, in crates/reify-ir/src/expr.rs: `UserFunctionCall { callee: FnRef, args }` replaces `function_name: String` (C-I7). Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*callee:[[:space:]]*([a-z_]+::)*FnRef' main -- crates/reify-ir/src/expr.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*callee:[[:space:]]*([a-z_]+::)*FnRef` in `crates/reify-ir/src/expr.rs` |
| name-only-variant-gone | PASS | built here, in crates/reify-ir/src/expr.rs: `function_name: String,` (variant field and constructor parameter) is gone. Moved here at decompose from task #9362's delivered_checks, which this task now satisfies. Measured at main 56c7018748: 2 lines. | `absent` grep `function_name: String,` in `crates/reify-ir/src/expr.rs` |
| program-modules-table | PASS | built here, in crates/reify-compiler/src/program.rs: `CompiledProgram` gains `modules`, every module compiled for the program keyed by path (C-I9). Scoped to program.rs because module_dag.rs already has an unrelated `pub modules:` field. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*pub modules:' main -- crates/reify-compiler/src/program.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*pub modules:` in `crates/reify-compiler/src/program.rs` |
| exact-lookup-both-engines | PASS | built here: `reify_expr::find_matching_compiled_function` takes the FnRef and returns the function with that def and parameter types (C-I8); `DefEnv::function_table` appends every other module's functions (C-I9). | manual: Behavioural: cells F-01 to F-11 (F-12 a control that must keep passing) leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). Accepted gap of the mechanical rows: they prove the types and the field, not the lookup; the cells are the behavioural cover. |
| upstream-5525 | PASS | `producer:task-5525 upstream` (resolution-unification λ): lands first on the same conformance sites, def_env.rs, expr.rs and functions.rs (PRD §5). | none (upstream edge) |

## γ: enum types carry identity; different enums do not compare (adopts #11339)

Adopts existing task #11339 (keeps its id; text, files, metadata rewritten; edge on #10376 removed, followup_hold cleared). Test-first per #11339: if a cell is already green, stop and report.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| type-enum-def-ref | PASS | built here, in crates/reify-core/src/ty.rs: `Type::Enum` carries a DefRef instead of `Enum(String)` (C-I10). Tuple variant only: held files match `Type::Enum(_)` and must compile unchanged. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*Enum[[:space:]]*\(([a-z_]+::)*DefRef\)' main -- crates/reify-core/src/ty.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*Enum[[:space:]]*\(([a-z_]+::)*DefRef\)` in `crates/reify-core/src/ty.rs` |
| enum-compare-rejected-and-type-lookup | PASS | built here: `==`/`!=` between two different enum types is a compile Error (C-I13); a type-driven lookup reaches an enum two imports away (C-I11); the shared qualified formatter of C-I6. The diagnostic's name is decided in γ (PRD §10 Q4), so no grep is bound to it. | manual: Behavioural: cells T-01, T-02 and T-11 to T-13 (controls D-17, D-18 keep passing) leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| upstream-beta-zeta | PASS | `producer:task-β upstream` (DefRef), `producer:task-ζ upstream` (the provider C-I11 reads) and `producer:task-η upstream`. | none (upstream edge) |

## δ: structure and trait types carry identity

C-I10/C-I11 for StructureRef, TraitObject, Applied, bounds, parents, required subs; C-I12; C-I13 for generic enums (adds that cell); removes β's interim receiver lookup.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| structure-ref-def-ref | PASS | built here, in crates/reify-core/src/ty.rs: `Type::StructureRef` carries a DefRef instead of `StructureRef(String)`. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*StructureRef[[:space:]]*\(([a-z_]+::)*DefRef\)' main -- crates/reify-core/src/ty.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*StructureRef[[:space:]]*\(([a-z_]+::)*DefRef\)` in `crates/reify-core/src/ty.rs` |
| trait-object-def-ref | PASS | built here, in crates/reify-core/src/ty.rs: `Type::TraitObject` carries a DefRef. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*TraitObject[[:space:]]*\(([a-z_]+::)*DefRef\)' main -- crates/reify-core/src/ty.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*TraitObject[[:space:]]*\(([a-z_]+::)*DefRef\)` in `crates/reify-core/src/ty.rs` |
| applied-def-ref | PASS | built here, in crates/reify-core/src/ty.rs: `Type::Applied`'s name is a DefRef (today `Applied { name: String, args: Vec<Type> }` on one line). Measured at main 56c7018748: `git grep -nE -e 'Applied[[:space:]]*\{[^}]*DefRef' main -- crates/reify-core/src/ty.rs` -> rc=1, 0 line(s). | `present` grep `Applied[[:space:]]*\{[^}]*DefRef` in `crates/reify-core/src/ty.rs` |
| structure-trait-identity-observable | PASS | built here: bounds, refinements, required subs and the member walk compare by DefRef; instantiated generic copies belong to the generic's module (C-I12). | manual: Behavioural: cells T-03 to T-08 leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| upstream-gamma-eta | PASS | `producer:task-γ upstream` and `producer:task-η upstream`. | none (upstream edge) |

## ε: a default function's signature is stored resolved in its trait

Contract C-E8.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| default-fn-stores-sig | PASS | built here, in crates/reify-compiler/src/types.rs: `DefaultKind::Fn { fn_def, sig }` replaces today's tuple variant `Fn(reify_ast::FnDef)`; conformer and dispatch sites read the stored signature. Accepted gap: proves the struct-variant shape, not that every reader uses `sig`; cells D-01..D-04 are the cover. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]+Fn[[:space:]]*\{\|DefaultKind::Fn[[:space:]]*\{' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]+Fn[[:space:]]*\{\|DefaultKind::Fn[[:space:]]*\{` in `crates/reify-compiler/src` |
| default-fn-signature-cells | PASS | built here: signature resolved once in the trait's compile. | manual: Behavioural: cells D-01 to D-04 leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |

## ζ: the module environment, its provider, the Foreign wrapper, and each definition's module

Intermediate (no cell changes state). Owns Foreign<T>; ι, κ, λ wrap their carriers in it.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| module-env-struct | PASS | built here: `pub struct ModuleEnv` in new crates/reify-compiler/src/compile_builder/module_env.rs, built only by `ModuleEnv::of(module, tier)` (C-E1, C-E2). Measured at main 56c7018748: `git grep -nE -e 'pub struct ModuleEnv([^A-Za-z0-9_]\|$)' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `pub struct ModuleEnv([^A-Za-z0-9_]\|$)` in `crates/reify-compiler/src` |
| type-names-value | PASS | built here: `TypeNames`, the type-resolution name sets as one value (C-E1). Scoped to reify-compiler: reify-build-utils has an unrelated test-local `struct TypeNames`. Measured at main 56c7018748: `git grep -nE -e 'struct TypeNames([^A-Za-z0-9_]\|$)' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `struct TypeNames([^A-Za-z0-9_]\|$)` in `crates/reify-compiler/src` |
| provider | PASS | built here: the provider `ModuleEnvs::env(&ModulePath)` (C-E4); struct or trait. Measured at main 56c7018748: `git grep -nE -e '(struct\|trait) ModuleEnvs([^A-Za-z0-9_]\|$)' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `(struct\|trait) ModuleEnvs([^A-Za-z0-9_]\|$)` in `crates/reify-compiler/src` |
| foreign-wrapper-type | PASS | built here, in crates/reify-compiler/src/types.rs: `Foreign<T> { origin: ModulePath, text: T }` with `compile_with` and `syntax` (C-E6). Measured at main 56c7018748: `git grep -nE -e 'pub struct Foreign<' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `pub struct Foreign<` in `crates/reify-compiler/src` |
| compiled-against | PASS | built here: `CompiledModule.compiled_against: Vec<ModulePath>` (C-E3). Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*pub compiled_against:' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*pub compiled_against:` in `crates/reify-compiler/src` |
| foreign-module-unavailable-code | PASS | built here, in crates/reify-core/src/diagnostics.rs: `DiagnosticCode::ForeignModuleUnavailable` for an absent environment (C-E4, I4). Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*ForeignModuleUnavailable([^A-Za-z0-9_]\|$)' main -- crates/reify-core/src/diagnostics.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*ForeignModuleUnavailable([^A-Za-z0-9_]\|$)` in `crates/reify-core/src/diagnostics.rs` |
| namespace-prd-note | PASS | built here, in docs/prds/v0_6/compiler-module-namespace.md: the dated note in its μ section (PRD §6, #8643 row). The decompose session must not write this PRD's slug into that file itself, or the check goes green before ζ. Measured at main 56c7018748: `git grep -nE -e 'cross-module-lexical-scoping' main -- docs/prds/v0_6/compiler-module-namespace.md` -> rc=1, 0 line(s). | `present` grep `cross-module-lexical-scoping` in `docs/prds/v0_6/compiler-module-namespace.md` |
| definitions-stamped | PASS | built here: C-I4 stamps for every kind but functions (EnumDef, TopologyTemplate, CompiledTrait, CompiledTypeAlias, CompiledConstraintDef, CompiledUnit). | manual: Field names are not fixed by the PRD; every-cell-keeps-its-state is the cover (α member). |

## η: the compile scope carries the module environment

Intermediate (no cell changes state). C-E5 first sentence and the constructor role.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| scope-module-field | PASS | built here, in crates/reify-compiler/src/scope.rs: `CompilationScope` gains `module: &ModuleEnv` (C-E5). Accepted gap: a differently named field would keep it red; the PRD names the field `module`. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*(pub(\([a-z]+\))? )?module:[^,]*ModuleEnv' main -- crates/reify-compiler/src/scope.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*(pub(\([a-z]+\))? )?module:[^,]*ModuleEnv` in `crates/reify-compiler/src/scope.rs` |
| upstream-zeta | PASS | `producer:task-ζ upstream` (ModuleEnv). | none (upstream edge) |

## θ: compile_expr reads enums and functions from the scope

Intermediate (no cell changes state). Mechanical change to ~143 call lines; the architect acquires the callers.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| compile-expr-params-removed | PASS | `grep:crates/reify-compiler/src/expr.rs` today: `compile_expr(expr, scope, enum_defs, functions, diagnostics)`; 47 one-line call sites across reify-compiler pass an `enum_defs` argument. Accepted gap: a single-line grep cannot see the multi-line signature or multi-line calls; the compiler is the cover (any remaining call with the old arity fails to build). Matches outside θ's declared files are expected (the architect acquires them), so the lint warns absent_overbroad. Measured at main 56c7018748: `git grep -nE -e '(^\|[^_A-Za-z])compile_expr\([^)]*enum_defs' main -- crates/` -> rc=0, 47 line(s). | `absent` grep `(^\|[^_A-Za-z])compile_expr\([^)]*enum_defs` in `crates/` |
| upstream-eta | PASS | `producer:task-η upstream` (the scope carries the environment). | none (upstream edge) |

## ι: trait defaults compile under the trait's environment and see only declared members

C-R2, C-R3, C-R6 for traits, C-E6 for trait defaults, C-E7, C-E12; replaces #5525's guards at these sites. Declares the member in every tracked source that stops compiling under D-3 and lists them in its commit.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| trait-defaults-wrapped | PASS | built here, in crates/reify-compiler/src/types.rs: today: `DefaultKind` holds raw `reify_ast::ParamDecl`, `LetDecl`, `ConstraintDecl`, `FnDef`. a field or tuple variant typed `Foreign<…>` over one of them, or over `DefaultKind` as a whole (C-E6). Anchored to a field or variant declaration so a doc comment naming `Foreign<FnDef>` does not satisfy it; TypeExpr and Expr are excluded so λ and κ cannot green it. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*((pub(\([a-z]+\))? )?[a-z_]+:[[:space:]]*\|[A-Z][A-Za-z]*\()[A-Za-z_:<(, ]*Foreign<(reify_ast::)?(ParamDecl\|LetDecl\|ConstraintDecl\|FnDef\|DefaultKind)' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*((pub(\([a-z]+\))? )?[a-z_]+:[[:space:]]*\|[A-Z][A-Za-z]*\()[A-Za-z_:<(, ]*Foreign<(reify_ast::)?(ParamDecl\|LetDecl\|ConstraintDecl\|FnDef\|DefaultKind)` in `crates/reify-compiler/src` |
| defaults-bind-in-trait-module | PASS | built here: defaults resolve in the trait's environment with only declared members (C-R2, C-R3, C-E7); unresolved names reported once in the trait's compile (C-R6). | manual: Behavioural: cells D-05 to D-16, D-24 to D-26, T-09, T-10 pass; D-19 to D-22 rejected at the trait (controls D-17, D-18, D-23 keep passing) leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| upstream-theta-epsilon-beta-delta | PASS | `producer:task-θ upstream`, `producer:task-ε upstream`, `producer:task-β upstream`, `producer:task-δ upstream`; `producer:task-ζ upstream` (Foreign) through θ. | none (upstream edge) |

## κ: constraint definitions — arguments in the caller, predicates and defaults in the definition

C-R6 for constraint definitions, C-E6 for predicates and parameter defaults, C-E9. D-3a ruled by Leo 2026-12-08, so K-10 is rejected at the definition.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| predicates-wrapped | PASS | built here, in crates/reify-compiler/src/types.rs: today: `CompiledConstraintDef.predicates: Vec<reify_ast::Expr>`. the predicates field is typed through `Foreign<…>` (C-E6). Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*(pub(\([a-z]+\))? )?predicates:[[:space:]]*[A-Za-z_:<(, ]*Foreign<' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*(pub(\([a-z]+\))? )?predicates:[[:space:]]*[A-Za-z_:<(, ]*Foreign<` in `crates/reify-compiler/src` |
| param-defaults-wrapped | PASS | built here, in crates/reify-compiler/src/types.rs: today: `CompiledConstraintParam.default: Option<reify_ast::Expr>`. wrapped in `Foreign<…>` and compiled under the definition's environment when omitted (C-E9). Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*(pub(\([a-z]+\))? )?default:[[:space:]]*[A-Za-z_:<(, ]*Foreign<(reify_ast::)?Expr' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*(pub(\([a-z]+\))? )?default:[[:space:]]*[A-Za-z_:<(, ]*Foreign<(reify_ast::)?Expr` in `crates/reify-compiler/src` |
| constraint-cells | PASS | built here: arguments compiled in the caller and bound in a derived scope; predicates and defaults compiled in the definition's module. | manual: Behavioural: cells K-01 to K-09 leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| k10-rejected-at-definition | PASS | built here: under D-3a (ruled by Leo 2026-12-08), cell K-10 is rejected at the definition with exit 1. | manual: K-10 leaves the α baseline; an absent-grep on its row is vacuous until α creates the file. |
| upstream-theta-beta-delta-iota | PASS | `producer:task-θ upstream`, `producer:task-β upstream`, `producer:task-δ upstream`, `producer:task-ι upstream`. | none (upstream edge) |

## λ: alias bodies resolve in the alias's module; a pub alias may name a private type (supersedes #10974)

C-E6 for alias bodies, C-E10, D-4. Waits on #9364 (D-14).

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| alias-body-wrapped | PASS | built here, in crates/reify-compiler/src/types.rs: today: `CompiledTypeAlias.type_expr: Option<reify_ast::TypeExpr>`. the body field is typed through `Foreign<…TypeExpr>` (C-E6). Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*(pub(\([a-z]+\))? )?[a-z_]+:[[:space:]]*[A-Za-z_:<(, ]*Foreign<(reify_ast::)?TypeExpr' main -- crates/reify-compiler/src` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*(pub(\([a-z]+\))? )?[a-z_]+:[[:space:]]*[A-Za-z_:<(, ]*Foreign<(reify_ast::)?TypeExpr` in `crates/reify-compiler/src` |
| body-scope-removed | PASS | `grep:crates/reify-compiler/src/types.rs` today: `pub body_scope: Option<Vec<CompiledTypeAlias>>`, removed by C-E10. Bound to the field declaration, not the bare token. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*pub body_scope:' main -- crates/reify-compiler/src` -> rc=0, 1 line(s). | `absent` grep `^[[:space:]]*pub body_scope:` in `crates/reify-compiler/src` |
| non-pub-alias-rejection-removed | PASS | `grep:crates/reify-compiler/src/type_resolution.rs` today emits `.with_code(DiagnosticCode::NonPubAliasInPubAlias)` (D-4 removes the rejection). Bound to the emission site, so tests and docs naming the code do not keep it red. Measured at main 56c7018748: `git grep -nE -e 'with_code\(DiagnosticCode::NonPubAliasInPubAlias\)' main -- crates/reify-compiler/src` -> rc=0, 1 line(s). | `absent` grep `with_code\(DiagnosticCode::NonPubAliasInPubAlias\)` in `crates/reify-compiler/src` |
| alias-prd-supersession-note | PASS | built here, in docs/prds/v0_6/cross-module-parametric-alias-propagation.md: the dated supersession note on its D2. The decompose session must not write this slug into that file. Measured at main 56c7018748: `git grep -nE -e 'cross-module-lexical-scoping' main -- docs/prds/v0_6/cross-module-parametric-alias-propagation.md` -> rc=1, 0 line(s). | `present` grep `cross-module-lexical-scoping` in `docs/prds/v0_6/cross-module-parametric-alias-propagation.md` |
| alias-cells | PASS | built here: alias bodies resolve under the alias's module's TypeNames. | manual: Behavioural: cells A-01 to A-08, A-10 and A-12 (A-09 and A-11 keep passing) leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| upstream-zeta-delta-9364 | PASS | `producer:task-ζ upstream`, `producer:task-δ upstream`, `producer:task-9364 upstream` (D-14). | none (upstream edge) |

## μ: @test_eval arguments are compiled where they are written

C-E11. The public materialize function keeps its signature so held engine_eval.rs does not change.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| materialize-returns-stored | PASS | `grep:crates/reify-compiler/src/annotations/materialize.rs` today compiles each argument into a throwaway diagnostic sink (`let mut throwaway`), so unresolved names surface at evaluation. Built here: it returns the value compiled in the entity compile, whose diagnostics are reported (C-E11). Accepted gap: proves the sink is gone, not where the compile moved; N-01, N-02 are the cover. Measured at main 56c7018748: `git grep -nE -e 'let mut throwaway' main -- crates/reify-compiler/src/annotations/materialize.rs` -> rc=0, 1 line(s). | `absent` grep `let mut throwaway` in `crates/reify-compiler/src/annotations/materialize.rs` |
| annotation-cells | PASS | built here. | manual: Behavioural: cells N-01, N-02 (F-12 keeps passing) leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| upstream-theta-beta-iota | PASS | `producer:task-θ upstream`, `producer:task-β upstream`, `producer:task-ι upstream`. | none (upstream edge) |

## ν: the new core's module context is the module environment (adopts #11206)

Adopts existing task #11206 (keeps its id; text, files, metadata rewritten; edge on #10376 removed, followup_hold cleared). Signal is new-core corpus entries, not CLI cells.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| module-context-on-module-env | PASS | built here: `ModuleContext` is built on `ModuleEnv` (C-E13), so reify-eval-source no longer calls `name_env`'s binding functions. Re-bound at decompose (a present-grep of `ModuleEnv` could go green early through task η). Measured at main 56c7018748: matches today. | `absent` grep `name_env::bind` in `crates/reify-eval-source/src` |
| corpus-entries | PASS | built here: corpus entries under crates/reify-eval-instances/tests/corpus/ for the shapes of D-06, D-11, D-19 and F-02. | manual: Corpus entry names are chosen by ν; the corpus run in the merge gate is the cover. |
| upstream-theta-beta-iota | PASS | `producer:task-θ upstream`, `producer:task-β upstream`, `producer:task-ι upstream`. | none (upstream edge) |

## ξ: an importer sees only an import's pub surface, for every kind (adopts #10456)

Adopts existing task #10456 (keeps its id; text, files, metadata rewritten; edge on #10376 removed, followup_hold cleared). Signal leaf for the behaviour of PRD §0.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| private-definition-code | PASS | built here, in crates/reify-core/src/diagnostics.rs: `DiagnosticCode::PrivateDefinition`, one code for every kind (C-V2). Anchored so `PrivateLetReadFromAnotherDefinition` does not match. Measured at main 56c7018748: `git grep -nE -e '^[[:space:]]*PrivateDefinition([^A-Za-z0-9_]\|$)' main -- crates/reify-core/src/diagnostics.rs` -> rc=1, 0 line(s). | `present` grep `^[[:space:]]*PrivateDefinition([^A-Za-z0-9_]\|$)` in `crates/reify-core/src/diagnostics.rs` |
| hide-set-deleted | PASS | built here: #5525's `HIDDEN_ENUM_NAMES` and its guards are deleted (C-V3). | manual: `HIDDEN_ENUM_NAMES` is not on main (it arrives with #5525), so an absent grep is vacuous_absent today; re-bind as `expect: absent` after #5525 lands (three writes). |
| privacy-cells | PASS | built here: P-01..P-05 rejected naming the module; one new privacy cell each for a unit, an alias, a constraint definition, and a field once pub fields import (#11472). | manual: Behavioural: cells P-01 to P-05 (F-10 and every other cell keep passing) leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| upstream-closure | PASS | `producer:task-ι upstream`, `producer:task-κ upstream`, `producer:task-λ upstream`, `producer:task-μ upstream`, `producer:task-δ upstream`, `producer:task-β upstream`. | none (upstream edge) |

## ο: the old engine refuses a sub-component it would bind wrongly

C-L1. Function and diagnostic names are decided in ο (PRD §10 Q4).

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| lsp-wires-program-scope-check | PASS | built here, in crates/reify-lsp/src/diagnostics/document_compile.rs: the language server calls the new `program_scope` function and reports its result with the compile's diagnostics. Accepted gap: a crate-root re-export called without the `program_scope` path keeps the check red; ο's task text must say to call it through `reify_compiler::program_scope::`. Measured at main 56c7018748: `git grep -nE -e 'program_scope' main -- crates/reify-lsp/src` -> rc=1, 0 line(s). | `present` grep `program_scope` in `crates/reify-lsp/src` |
| cli-and-gui-wired | PASS | built here: the CLI's program-loading path and gui/src-tauri/src/engine.rs call the same function; ο lists every surface it wired. | manual: Function name is decided in ο; the S cells drive the CLI, the GUI path is cited in ο's list. |
| subcomponent-cells | PASS | built here. | manual: Behavioural: cells S-01 and S-05 exit 1 with the C-L1 Error (S-04 keeps passing) leave the baseline `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`, asserted by the α harness member `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs` (a baselined cell that passes fails the member). An `expect: absent` grep on those rows is vacuous_absent at main today, because α has not created the baseline file yet, so the polarity lint rejects it; it becomes a sound mechanical check only after α lands (a three-write correction). |
| upstream-beta-zeta-delta | PASS | `producer:task-β upstream`, `producer:task-ζ upstream`, `producer:task-δ upstream`. | none (upstream edge) |

## π: two ratchets (raw syntax only inside Foreign; name tables built in two files)

I2, I3 and the C-E6 allow-list. Python tests/infra member with its .sh wrapper and run-all manifest row.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| table-build-ratchet | PASS | built here: a tests/infra member flags a call to name_env's binding functions outside module_env.rs and program_scope.rs (I3). No tests/infra file mentions `name_env` today. Measured at main 56c7018748: `git grep -nE -e 'name_env' main -- tests/infra` -> rc=1, 0 line(s). | `present` grep `name_env` in `tests/infra` |
| raw-syntax-ratchet | PASS | built here: the same member flags a raw `reify_ast` syntax field outside `Foreign<_>` (I2). Pattern excludes `Foreign ` and `Foreign-`, which appear in unrelated tests/infra prose today. Measured at main 56c7018748: `git grep -nE -e 'Foreign[^ -]' main -- tests/infra` -> rc=1, 0 line(s). | `present` grep `Foreign[^ -]` in `tests/infra` |
| ratchet-discovered | PASS | built here: the `.sh` wrapper and its row in tests/infra/run-all-classification.manifest; hermetic fixtures that flag and clear. | manual: Member and wrapper names are chosen by π; run_all.sh discovery is the cover. |
| upstream-xi | PASS | `producer:task-ξ upstream`; `producer:task-ν upstream` (I3 covers reify-eval-source). | none (upstream edge) |

## ρ: documentation (spec, chunks, worked example, reify-design skill)

The four docs-truth deliverables. Signal leaf for the documented half of PRD §0.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| skill-single-file-line-corrected | PASS | `grep:.claude/skills/reify-design/SKILL.md` today says imports resolve under check and the GUI but `eval`/`build` "are still single-file"; ρ corrects it. Measured at main 56c7018748: `git grep -nE -e 'are still single-file' main -- .claude/skills/reify-design/SKILL.md` -> rc=0, 1 line(s). | `absent` grep `are still single-file` in `.claude/skills/reify-design/SKILL.md` |
| spec-and-chunks | PASS | built here: spec §7 subsection (the rule; private types), §4.2 (what a default may use), §4.5 (enum `==`); the five chunks, each verified against a compiling smoke `.ri`. | manual: Prose deliverables; no construct is fixed in advance. The overlay's docs-truth gate is the cover. |
| worked-example-cell | PASS | built here: a multi-file example under examples/best_practices/ with its INDEX.md line, also a cell in α's harness. | manual: Example name is chosen by ρ; examples_smoke and its cell in the α member are the cover. |
| upstream-closure | PASS | `producer:task-ι upstream`, `producer:task-κ upstream`, `producer:task-λ upstream`, `producer:task-μ upstream`, `producer:task-ξ upstream`, `producer:task-ο upstream`. | none (upstream edge) |

## ω: close — terminal status stamp on the PRD and its manifest

Depends on every other task. Edge #5391 on ω.

| Capability | Verdict | Evidence | Delivered check |
|---|---|---|---|
| prd-terminal-status | PASS | built here, in docs/prds/v0_6/cross-module-lexical-scoping.md: today reads `Status: **active**`; ω stamps a terminal value from the overlay's closed vocabulary with the landed task ids. Measured at main 56c7018748: `git grep -nE -e '^Status: \*\*(SHIPPED\|SUPERSEDED\|WITHDRAWN)\*\*' main -- docs/prds/v0_6/cross-module-lexical-scoping.md` -> rc=1, 0 line(s). | `present` grep `^Status: \*\*(SHIPPED\|SUPERSEDED\|WITHDRAWN)\*\*` in `docs/prds/v0_6/cross-module-lexical-scoping.md` |
| manifest-stamped | PASS | built here: the .md manifest header records closure. | manual: Header wording of the manifest is free-form. |
