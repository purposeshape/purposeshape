# PRD: Cross-module lexical scoping

Status: **active**. Authored 2026-12-07/08 in a `/team` session that Leo asked for after escalation esc-5525-9 on task #5525. Leo ruled on every decision in section 4. Shape: **B+H** (contract in section 3, boundary cells in section 7). Milestone: v0_6.

**Catalogue:** `docs/prds/v0_6/cross-module-lexical-scoping.cells.md` ("the catalogue") holds 68 cells. A cell is a small multi-file `.ri` program, one command, what that command printed on main when the catalogue was generated, and what this PRD's rule requires. A cell id such as `F-02` below refers to it.

**Code anchors:** by symbol or file. Statements about the workspace were verified at main `4c388fcbc2` (2026-12-07) by the seats named in section 11; re-locate at implementation time. Statements about branches `task/5525` and `task/10651` were read, not run.

**Words used here.** A *module* is one `.ri` file. The *library* is a module that is imported and the *importer* is the module that imports it. The *defining module* of a piece of source text is the module whose file contains it. A *consumer* is a module whose compile has to compile text written in another module: a structure that conforms to another module's trait, a use of another module's type alias, an application of another module's constraint definition. *Module-level names* are the names of enums, functions, structures and occurrences, traits, units, type aliases, constraint definitions and field definitions.

---

## 0. Goal and what a user observes

**The rule.** A name written in a module means what that module's own scope says it means, wherever that module's code ends up being compiled or evaluated.

Reify breaks this rule today in three ways (section 1). Most of the breaks are silent: a design evaluates to a wrong number, or to `undef` with exit 0, and `reify check` prints `All constraints satisfied.`

When this PRD closes, a user observes:

- A library can keep helpers private. An imported `pub fn`, `pub structure`, `pub trait` or `pub constraint def` that uses a private function, unit, enum, alias, trait or field of its own module, or a `pub` item of a module that only the library imports, gives the same answer when imported as when the library is run on its own (cells F-01, F-03, F-05, D-05, D-14, K-01, K-04, A-01).
- Nothing the importer defines changes what the library's code means. An importer's function, unit, enum, structure or trait with the same name as one the library uses does not replace it (F-02, F-04, D-06, D-08, D-11, D-13, K-02, K-05, T-09).
- Two modules' definitions with the same name are different types. The importer's own `enum Grade` is not the library's `Grade`, and its own `Inner` or `trait Seal` is not accepted where the library's is required (T-01 to T-08).
- A `pub` alias, signature, member, bound or requirement may name a private type of its own module. The importer can hold, pass and match such a value; it cannot name or construct it (A-10, A-11, A-12).
- The importer cannot use an import's private name of any kind, and the error says the name is private (P-01, P-02).
- An author is told about a bad name in a constraint definition where it is written, not where it is applied (K-07).
- One thing the old evaluation engine cannot do is refused loudly instead of answered wrongly: a library's sub-component whose target the old engine would bind to a different structure (S-01).

`reify check` and `reify eval` on the catalogue's cells are the observable surface; section 7 says how they become a gate.

## 1. Background: the three ways the rule breaks

All measurements below are from `reify` built from main on 2026-12-06 (before task #5525); the catalogue records each one.

**1. Source text crosses the module boundary and is compiled in the consumer.** Four kinds of compiler output carry uncompiled syntax (`reify_ast`) out of the defining module:

| Carrier | Compiled where today | Cells |
|---|---|---|
| Trait defaults: `DefaultKind::{Param, Let, Constraint, Fn}` | In every conforming structure's compile (`conformance::checker`, `functions::compile_assoc_function`), and the default function's signature again at every dispatch call site (`trait_contracts::assoc_fn_overloads`) | D-01 to D-16 |
| Type-alias bodies: `CompiledTypeAlias.type_expr` | At every use site (`type_resolution`). Alias names inside the body are already resolved correctly through `body_scope`; enum, structure and trait names are not | A-01 to A-08 |
| Constraint-definition predicates: `CompiledConstraintDef.predicates` | Only where the constraint is applied (`entity::instantiate_constraint_predicates` substitutes the caller's argument syntax into the predicate's syntax). Never in the defining module. Parameter defaults are never read at all | K-01 to K-09 |
| `@test_eval` annotation expressions: `AnnotationArgValue::Expr` | At evaluation, against the evaluated module's names (`annotations::materialize`) | N-01, N-02 |

**2. Compiled code names its target by a bare string, and evaluation looks the string up in one program-wide table.** `CompiledExprKind::UserFunctionCall { function_name: String }`, `SubComponentDecl.structure_name` and the trait-dispatch symbol `"{conformer}::{trait}::{method}"` carry no module. `CompiledFunction` and `TopologyTemplate` do not record the module they came from. The old engine's table (`DefEnv::function_table`) is the entry's definitions, then each direct import's `pub` definitions, then the standard library. So a library function's call to its own private helper finds nothing, or finds the importer's (F-01, F-02), and a library's sub-component can be built from the importer's structure (S-01).

**3. Types and trait references are names.** `Type::Enum(String)`, `Type::StructureRef(String)`, `Type::TraitObject(String)`, `Type::Applied { name }`, `TraitRef.name`, `refinements` and `trait_bounds` are compared as strings (T-01 to T-10).

Each break shows as one or more of three symptoms: **hidden** (the library names its own private item and the consumer cannot see it), **capture** (the consumer or an earlier import has an item of that name and the library's reference binds to it), **two-hop** (the library names a `pub` item of a module it imports and the consumer does not).

**What already works.** Unit literals inside compiled bodies, value constructors (`let i = Inner()`), builtin calls and a trait parameter's declared type are resolved where they are compiled (S-04, and the unit control in the investigation's evidence).

**A leak that hides the breaks.** An importer's compile can see a direct import's private functions, traits and structures (task #10456; on main today its private enums too, which task #5525 closes for names the importer writes). So a private function "works" at compile and evaluates to `undef`. Closing the leak for a name kind before the consumer-compiled sites for that kind are fixed rejects valid programs: that is how the regression behind esc-5525-9 arose. Section 8 orders the work so this cannot happen again.

**Why not repeat the fix ruled for #5525 at every site.** That fix (esc-5525-9, option B) removes the defining module's own enum names from the set hidden from the importer while a trait default is compiled. A hide set keyed by name cannot fix capture (the consumer's definition still wins its name) or two-hop (the third module is not in the consumer's tables at all), exists only for enums, and has to be remembered at each site (heuristic 10, clear invariants uniformly enforced; heuristic 11, SPOT). Cell D-10 is a capture it does not reach: an earlier import's private `enum Grade` captures a later import's trait default, depending on import order.

The investigation's evidence, with every run, is in `/home/leo/.claude/spawn-briefs/reify-cross-module-resolution-class-2026-12-07/evidence/` on the authoring host. Nothing in this PRD depends on that folder: the catalogue carries the sources.

## 2. Sketch of approach

Four mechanisms, each with one home.

1. **A definition knows its module, and a compiled reference carries it** (section 3.2). One identity type, `DefRef`. Function calls carry the callee's `DefRef`; enum, structure and trait types carry theirs. Evaluation and type checks compare identities, not names. This fixes breaks 2 and 3.
2. **A module's name tables are one value, and any compile that must resolve that module's text is handed it** (section 3.3). The value is the *module environment*. Text that has to be compiled in a consumer is wrapped so that the only way to compile it is under its defining module's environment. This fixes break 1 and keeps the two things Leo ruled must keep working: a trait default may use a conformer member the trait does not declare, and a constraint predicate may read a member of the structure it is applied to (decision D-3).
3. **The leak is closed last** (section 3.6), once every consumer-compiled site resolves under the defining module's environment, and the private-name error becomes one diagnostic for every kind.
4. **A cell harness with a baseline of known failures** (section 7) lands first. Every later task removes its rows. Two structural ratchets land last so a new carrier of raw syntax, or a new place that builds name tables, is caught.

Mechanisms 1 and 2 are both needed for one case: a function call inside a trait default or a constraint predicate. Mechanism 2 makes the consumer's compile choose the library's function; mechanism 1 makes evaluation find it (D-13, K-02).

The old evaluation engine is being replaced (hold note `docs/notes/old-evaluation-core-hold.md`). This PRD changes it only where a type changes under it (section 5) and through code outside the hold: the function lookup lives in `reify-expr` and the function table in `reify-eval`'s `def_env.rs`, so function calls come out right on both engines (decision D-8). Sub-components do not (decision D-9).

## 3. Contract

### 3.1 The scoping rule

- **C-R1.** Every module-level name in a piece of source text resolves in the module environment of that text's defining module. This holds in the module's own compile, in a consumer's compile, and at evaluation.
- **C-R2.** These names, and only these, resolve in the consumer: the members of the structure the text is compiled for (parameters, lets, subs, ports), `self`, the type arguments of a generic being instantiated, and the arguments of a constraint application.
- **C-R3.** Precedence for a bare identifier is unchanged from today's single-module order, with one tier added first: constraint-application arguments; then the consumer's bindings (locals, parameters, lets, subs, `self`, match binders, type arguments); then the text module's field definitions; then builtin constants. Module-level kinds other than fields are reached only by syntactic position (a callee, `E.V`, a unit suffix, a type position, `Trait::f`) and always in the text's module.
- **C-R4.** Visibility is checked where a name is written. An importer's text may name an import's `pub` definitions and nothing else of it (resolution-unification D-5, D-7). A module's own text may name everything in its own scope. Nothing at evaluation filters by visibility.
- **C-R5.** A `pub` definition may name a private type of its own module in its interface (decision D-4). The consumer type-checks values of that type in full and cannot write its name.

### 3.2 Identity

- **C-I1.** `DefRef { module: ModulePath, name: String }` in `reify-core`'s `identity.rs`. It replaces the unused `EntityPath`. The kind is given by where the reference sits.
- **C-I2.** `module` is absolute: the path the defining module was compiled under (`ModulePath::single(<stem>)` for an entry, the dotted import key otherwise). There is no "local" or empty form. Compiled IR is copied between modules (inlined constructor defaults, monomorphised clones), so a relative marker would change meaning when copied.
- **C-I3.** A path is unique within one program (the module graph is keyed by it). Identity is defined within a program, not across programs; a module's path already depends on whether it is the entry (its content hash includes the path).
- **C-I4.** A definition is stamped once, where it is compiled: `CompiledFunction`, `EnumDef`, `TopologyTemplate`, `CompiledTrait`, `CompiledTypeAlias`, `CompiledConstraintDef` and `CompiledUnit` each record their module. An instance method registered for a conformer is stamped with the conformer's module; a trait static function with the trait's.
- **C-I5.** A reference copies the identity of the definition it resolved to. It is never computed from the module that contains the reference.
- **C-I6.** Equality and hashing are structural over both fields. `Display` prints the bare name, so today's diagnostics and golden text do not change; `qualified()` prints `a.b::Name` and is used when one diagnostic shows two definitions with the same name. Content hashes fold the module explicitly, never through `Display` (the function hashes in `functions.rs` and the call hash in `build_user_function_call_expr` hash formatted text today).
- **C-I7.** Readers: the compiler's checks compare `DefRef`s. `reify_expr::find_matching_compiled_function` matches module and name, then the existing overload tiers over argument types. The new core converts `DefRef` to its own `DefinitionName` in one function in `reify-eval-source` (a module equal to the program's entry becomes `None`). Code in held files reads only `.name()`.
- **C-I8.** Function calls. `CompiledExprKind::UserFunctionCall.function_name` keeps its name and becomes a `DefRef`. `build_user_function_call_expr` takes the function the overload resolver matched. The name-based intercepts in `reify-expr`'s `eval_expr` (`solve_load_cases`, the option combinators, `map_or`, `map_err`) match the standard library's identity, through one shared predicate.
- **C-I9.** The function table. `CompiledProgram` gains `modules`: every module compiled for the program, the standard library included, keyed by path. `imports` and what the entry can see do not change. `DefEnv::function_table` lists the functions of every module in `modules`. A lookup that finds no function records a cause (`UndefCause`) naming the callee, so the CLI's `is undef (because: ...)` note is printed (design invariant INV-SF-1, `undef-has-provenance`; that branch records nothing today).
- **C-I10.** Types. `Type::Enum`, `Type::StructureRef`, `Type::TraitObject` and `Type::Applied.name` carry a `DefRef`. So do `CompiledTrait.refinements`, `TopologyTemplate.trait_bounds`, `TraitRef.name` and a trait's required sub-component. `Value::Enum.type_name`, `StructureInstanceData.type_name`, `StructureMeta.declared_trait_bounds` and `SubComponentDecl.structure_name` stay strings: they are display or old-engine payloads, and the new core binds sub-component targets per module already.
- **C-I11.** A lookup driven by a type (a match's exhaustiveness and binder types, a member walk, a bound check) finds the definition by the type's `DefRef` through the provider of section 3.3, so it reaches a definition two imports away.

### 3.3 The module environment

- **C-E1.** `ModuleEnv` (new `compile_builder/module_env.rs`) holds everything one module's text resolves against: the unit registry; the type-resolution name sets (aliases, structure names, trait names, the enum fallback, the local-enum shadow set) as one value `TypeNames`; the enum and function bindings; the constructor view and the sub-component target view; the trait table; the constraint definitions; the field definitions; the trait contracts; and the module's path. Each binding keeps the origin `name_env` already computes and today drops (`Bindings::winning_candidates`).
- **C-E2.** One constructor, `ModuleEnv::of(module, tier)`, builds it from a `CompiledModule` and the modules it was compiled against, using `name_env`'s tier order. It is immutable. It installs no thread-local. A module under compile gets the same struct from its own compile state; the function table's in-progress state stays a separate consumer of it. After task ζ no code outside `module_env.rs` builds a module-level table.
- **C-E3.** `CompiledModule` gains `compiled_against: Vec<ModulePath>`: the modules its compile could see, in precedence order, after `cfg` filtering and re-export closure. It is written by the compile entry that supplies the prelude slice. `CompiledModule` holds every definition kind already, private ones included, so nothing else is needed to rebuild an environment.
- **C-E4.** The provider, `ModuleEnvs::env(&ModulePath)`, returns a module's environment or says it is absent. Inside `compile_program` it is backed by the module graph and memoised per path. A caller that has only a prelude slice gets a slice-backed provider; the standard library is always available. An absent module is an Error (`DiagnosticCode::ForeignModuleUnavailable`) naming the module whose text needed it and the module that is missing, once per pair. It is never a fallback to the consumer's tables.
- **C-E5.** The scope split. `CompilationScope` is the consumer's bindings plus `module: &ModuleEnv`. `compile_expr` loses its `enum_defs` and `functions` parameters and reads them from the scope's environment. `scope.with_module_env(env)` derives a scope with the same consumer bindings and another module's environment.
- **C-E6.** `Foreign<T> { origin: ModulePath, text: T }` wraps every piece of syntax that a consumer compiles: trait defaults, alias bodies, constraint predicates and parameter defaults, and the lets that geometry-query hoisting mints from them. Its fields are private. Its only accessor compiles the text under `consumer.with_module_env(envs.env(origin))`.
- **C-E7.** Each merged trait default keeps its own origin. A trait's parent may live in a third module; `collect_all_requirements` looks a parent up in the refining trait's environment.
- **C-E8.** A default function's signature is resolved once, in the trait's compile, with the trait's type parameters, and stored (`DefaultKind::Fn { fn_def, sig }`). The conformer and every dispatch call site read the stored signature. It is resolved there today and then dropped for functions that have a body.
- **C-E9.** Constraint definitions. An application compiles each argument in the caller, as today, and binds each parameter to its compiled argument in a derived scope (the first tier of C-R3). The predicates are compiled under the definition's environment plus the applying structure's bindings. An omitted parameter with a default gets the default compiled under the definition's environment. Argument syntax is no longer substituted into predicate syntax. The geometry-query hoists are keyed by definition and application. In the defining module's own compile each predicate and default is compiled once against the declared parameter types, for its diagnostics only.
- **C-E10.** Alias bodies resolve under the type names of the alias's defining module, with an empty type-parameter scope for a plain alias and the bound arguments for a parametric one. `body_scope` and the `NonPubAliasInPubAlias` rejection are removed (decision D-4).
- **C-E11.** `@test_eval` arguments are compiled in the defining module's entity compile and stored, compiled, on the template. `annotations::materialize`'s public function returns the stored value, so its caller in the held file `engine_eval.rs` does not change.
- **C-E12.** Until structure types carry identity (task δ), a member walk that starts from a structure type inside foreign text reads the consumer's view overlaid with the text module's constructor view, and is an Error where one name is bound to two different templates. Task δ deletes this rule.
- **C-E13.** The new core's `ModuleContext` (`reify-eval-source`) is built on `ModuleEnv`. A member inherited from a trait binds its units, constructors and trait calls in the trait's module, as it already binds functions and enums. The new core then has no second copy of the binding rule.

### 3.4 Old-engine limit

- **C-L1.** Before the old engine evaluates a program, a check in `reify-eval`'s `def_env.rs` (not a held file) compares, for every sub-component declaration in every template the engine will evaluate, the structure the declaring module's environment binds with the one `DefEnv::resolve_template` returns. Where they differ the program is refused with an Error that names the sub-component, its structure, and both candidates with their modules. `reify check` and `reify eval` exit non-zero.
- **C-L2.** The case where the old engine finds no structure at all stays the Error it prints today (`references unknown structure`); task #10580 keeps it as a record. Both go away at the engine switch, with nothing to remove from this PRD's code but the check of C-L1.

### 3.5 Invariants

- **I1.** The rule of section 0, as specified by C-R1 to C-R5.
- **I2.** No compiler output type holds `reify_ast` syntax that names definitions (`Expr`, `TypeExpr`, a declaration, `FnDef`) outside `Foreign<_>`. Held by a ratchet (task π).
- **I3.** Module-level tables are built only in `module_env.rs`. Held by a ratchet on calls to `name_env`'s binding functions elsewhere (task π).
- **I4.** An absent environment is an Error, never the consumer's tables (C-E4).
- **I5.** Every cell of the catalogue either passes or is listed in the baseline with a live owning task (section 7).

### 3.6 Closing the leak

- **C-V1.** `ModuleEnv::of` gives a module the `pub` surface of each user import (`name_env::Surface::DirectImport`) for every kind. Functions, traits and structures are not filtered today.
- **C-V2.** A name in a module's own text that resolves to a private definition of a direct import is an Error with one code (`DiagnosticCode::PrivateDefinition`) for every kind, saying the kind, the name and the module it is private to.
- **C-V3.** The hide set that task #5525 installs (`HIDDEN_ENUM_NAMES`) and its guards at the trait-default sites are deleted: the environment each piece of text is compiled under already has the right surface.

## 4. Resolved design decisions

Leo ruled D-1, D-3, D-5 and D-6 on 2026-12-07, and D-4, D-7, D-8, D-9 on 2026-12-08. D-2 is his stated leaning, and this PRD is written on it.

- **D-1. The rule covers every module-level name kind.** One rule for enums, functions, structures, traits, units, aliases, constraint definitions and fields.
- **D-2. In text a trait supplies to a conformer, only the conformer's members, `self` and type arguments bind in the conformer** (leaning yes). The new core binds constructors, units and trait calls in the conformer today; its PRD gives no language reason, only that one registry served two roles (`docs/prds/instances-on-the-core.md`, the paragraph on braces units). Task ν changes it.
- **D-3. A trait default may use a conformer member the trait does not declare, and a constraint predicate may read a member of the structure it is applied to.** Both work today (cells D-19, K-10) and stay. This is why such text is compiled at the consumer under the defining module's environment, and not compiled once in the defining module. Constraint arguments are compiled in the caller before the predicate is (C-E9).
- **D-4. A `pub` interface may name a private type of its own module**, for every kind. Private then means "cannot be named", not "free to change": an importer's match on such an enum must be exhaustive (A-12). Two things are reversed: task #10974 (a definition-site error for a `pub` alias naming a private enum) is cancelled as superseded by task λ, and the existing rejection of a `pub` parametric alias that names a private alias is removed.
- **D-5. One PRD owns the class.**
- **D-6. The fix ruled for #5525 stands as an interim.** This PRD does not change that task. Task ι replaces its guards and task ξ deletes its hide set.
- **D-7. Type identity for enums, structures and traits is in this PRD.** Enums first. Programs that are wrongly accepted today are rejected (T-01 to T-08).
- **D-8. Function calls are fixed on the old engine too.** Leo first ruled the old engine's behaviour a declared limit, on an estimate of 15 to 20 changed lines in held files. The facts turned out different: the lookup and the table are outside the hold, and held files need 2 production lines and 7 test lines to follow the type. A separate name-only path would exist only to keep the wrong answers.
- **D-9. Sub-components on the old engine are a declared limit, and the silent case is refused with an Error** (C-L1). The old engine keys structures by bare name inside held state.
- **D-10. Visibility is a compile-time rule only** (C-R4). The evaluation-time `pub` filter is what turns a library's call to its own private helper into `undef` today.
- **D-11. Until task ξ lands, an importer that calls an import's private function directly starts to work** once task β lands (today it compiles and evaluates to `undef`). Cell P-02 is the baseline row for it. Leo accepted this window with D-8.

## 5. Pre-conditions

- **Task #5525** (resolution-unification λ) lands first. It edits the same conformance sites, `def_env.rs`, `expr.rs` and `functions.rs`, and it is being re-planned under esc-5525-9. Tasks β, ε and ζ depend on it.
- **Task #10651** (the new core's function calls, in progress) lands before β and ν. It edits `reify_expr`'s lookup and has an open defect with the same cause as break 2 (review:10651:17e24506503e).
- **Releases from the old-core hold.** Three tasks make small edits in held files that only follow a changed type. Leo approved each by name in the 2026-12-08 dialog; the decompose session records it in each task's `metadata.old_core_release`.

| Task | Held production lines | Held test lines |
|---|---|---|
| β (function identity) | 2: `.as_str()` becomes `.name()` in `engine_build.rs` and `unfold/optimized_instance_reuse.rs` | 7 |
| γ (enum identity) | 0 | 2 |
| δ (structure and trait identity) | 6: `engine_build.rs` (2) and `lib.rs` (4) | about 36 |

Counting rule: a line is held when its file is listed in `docs/notes/old-evaluation-core-hold.toml` or lies under a listed directory; counts are `git grep` hits at main `4c388fcbc2` that bind or compare the changed payload, and the test counts come from reading, not from a compile.

## 6. Relationship to other work

| Other PRD or task | What crosses | Direction | Owner of the seam | Action at decompose |
|---|---|---|---|---|
| #5525, `resolution-unification.md` λ | The trait-default compile sites in `conformance::checker`; the enum hide set | this PRD replaces its interim guards | #5525 lands first; ι and ξ here | Edges β, ε, ζ on #5525 |
| #11339 (`Type::Enum` records its module) | `Type::Enum` | same work | this PRD | Adopt #11339 as task γ: rewrite its text to γ's, keep the id |
| #10974 (definition-site error for a `pub` alias naming a private enum) | alias policy | reversed by D-4 | this PRD, task λ | Cancel #10974 as superseded by λ, with the cancel-with-children dispositions |
| #10456 (private functions, traits, structures visible to an importer's compile) | `name_env` surface | same work | this PRD | Adopt #10456 as task ξ; keep its holder edge until the batch is filed, then replace it with ξ's dependencies |
| #11206 (the new core's source layer binds an import's private enums) | `ModuleContext` | same work | this PRD | Adopt #11206 as task ν, text widened |
| #10580 (a sub-component two imports away is unknown at old-engine evaluation) | `DefEnv::resolve_template` | declared limit (D-9) | #10580 stays the record for cells S-02, S-03 | Add the hold edge on #10510: it is old-engine evaluation work |
| #5386 (private structure used across files: message) | the private-name diagnostic | consumed by C-V2 | this PRD, task ξ | Edge #5386 on ξ; re-read it after ξ lands |
| #8643 (`ResolutionCtx` replaces the type-resolution thread-locals; `compiler-module-namespace.md` μ) | `TypeNames`; the scope installs at foreign-text boundaries | #8643 consumes | #8643 keeps its conversion; this PRD owns which module's names are installed | Amend #8643's text: borrow `TypeNames` from `ModuleEnv`, and convert the installs ι and λ add. Edges #8643 on ι and λ |
| #9358, #9364 (`generic-instantiation-and-call-binding.md` α₁, δ) | alias bodies resolved "through the one resolver" with the use site's context | this PRD sets the rule: the alias's module | #9364 keeps the mechanism | Amend #9364's text: the bound environment is the alias's defining module's, and `AliasBodyUseSite` is already gone. Edge #9364 on λ |
| #10651, #11399 (`instances-on-the-core.md` κ₂ and its follow-up) | `reify_expr`'s function lookup; the per-unit function table | this PRD produces callee identity | β here; #10651 first | Edges β and ν on #10651. Re-read #11399 after β: a function reference then names its module |
| #10551 (the session-layer milestone; its item on rules the existing compile gains before the switch) | the second compiler output | this PRD names the task | ν here | None; ν is the named task |
| #10969 (`DefEnv`'s per-kind resolvers have no consumer) | `DefEnv::resolve_function`, `overloads` | this PRD does not consume them | #10969 | None. After β a lookup by bare name has no future caller |
| #5505 (`stdlib-namespace.md` ν, qualified references) | `<binding>.Name` resolution | independent | #5505 | None. A qualified reference resolves to a definition and then carries its `DefRef` like any other |
| `cross-module-parametric-alias-propagation.md` D2 | `body_scope`; `NonPubAliasInPubAlias` | superseded by C-E10 and D-4 | task λ | λ's diff adds a dated supersession note to D2 |
| `docs/reify-language-spec.md` §7.3, §7.4 | the rule's text | this PRD produces | task ρ | None |
| #5391 (standard-parts library milestone) | libraries with private helpers | consumes | #5391 | Edge #5391 on ω |
| #5701 (old-engine registry divergences, held) | none | untouched | #5701 | None |

No reciprocal "the other owns it" remains: the three tasks that pointed at each other for the visibility leak (#5525, #10456 and the resolution-unification text) resolve to task ξ here.

## 7. Boundary cells

**The catalogue is the boundary-test sketch.** Its 68 cells face both sides of each seam: the defining module's side (the library gives the same answers when it is the entry: the controls and K-07) and the consumer's side (the importer cannot change, and cannot be broken by, the library's private choices).

| Group | Seam | Cells | Owner |
|---|---|---|---|
| F | function references in compiled code | F-01 to F-09 | β |
| S | sub-components on the old engine | S-01; S-02, S-03; S-04 | ο; #10580; control |
| T | type identity | T-01, T-02; T-03 to T-10 | γ; δ |
| D | trait defaults | D-01 to D-04; D-05 to D-16; D-17 to D-19 | ε; ι; controls |
| K | constraint definitions | K-01 to K-09; K-10 | κ; control |
| A | type-alias bodies and private-in-public | A-01 to A-08, A-10; A-09, A-11, A-12 | λ; controls |
| N | annotation expressions | N-01, N-02 | μ |
| P | privacy at the importer | P-01, P-02 | ξ |

**How they become a gate (task α).** The cells are committed as fixture directories and run by one member of the existing `harness_cli` test binary through the `reify` binary. Each cell has a machine-readable expectation derived from its "Required" text: an exit code and lines that must, or must not, be printed. A baseline file lists the cells that do not meet their expectation yet, each with the number of the live task that owns it. The test fails when a cell outside the baseline misses its expectation, and when a cell inside the baseline meets it (the row is stale and must be removed). So the baseline can only shrink, a fix cannot land without its row going, and no cell's wrong output is pinned as text.

Because the harness drives the binary, it follows the engine switch unchanged. At the switch, S-01 to S-03 change expectation to the "Required" values and their rows go.

A cell covers only what its sources exercise. The two ratchets of task π cover the structure the cells cannot: a new carrier of raw syntax, and a new place that builds name tables.

## 8. Decomposition plan

Labels are this PRD's own. Task ids are assigned at decompose time. "Signal" is what a user or the gate observes. Sizes: S under 50 changed lines, M 50 to 200, L over 200; they are estimates from reading. Every task that adds a diagnostic gives it a `DiagnosticCode` (INV-SF-6).

**Phase 0: the ledger**

- **α. Cell harness and baseline.** Files: `crates/reify-cli/tests/harness_cli.rs`; new `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs`; new fixtures under `crates/reify-cli/tests/fixtures/lexical_scoping/`; the baseline file beside them. Size L (mostly fixtures). Prerequisites: none. Signal: the member runs in the merge gate over all 68 cells; the baseline lists the failing cells with owners; a baselined cell that passes fails the test. Registration: a `#[path]` and `mod` line in the existing binary, no new binary, no wall-clock assertion. Baseline rows cite live task numbers (INV-SF-5). If #5525 has landed, A-10 is in the baseline; if not, the privacy cells for enum names are, owned by #5525.

**Phase 1: identity**

- **β. Function calls carry the callee's module; both engines look it up.** Contract C-I1 to C-I9 for functions. Files: `crates/reify-core/src/identity.rs`; `crates/reify-ir/src/expr.rs`; `crates/reify-compiler/src/expr.rs`, `functions.rs`, `compile_builder/ctx.rs`, `compile_builder/post_passes.rs`, `annotations.rs`, `program.rs`; `crates/reify-expr/src/lib.rs`, `dual_eval.rs`; `crates/reify-eval/src/def_env.rs`; `crates/reify-eval-source/src/unit_content.rs`; `crates/reify-lsp/src/fea_hint.rs`; the held lines of section 5. Size L. Prerequisites: #5525, #10651. Signal: cells F-01 to F-09 pass and their rows are removed; `reify eval` on F-01 prints `Entry.a = 10`. Until δ, the module of a trait-dispatch callee comes from looking the receiver's structure up in the compiling module's environment.
- **γ. Enum types carry identity** (adopts #11339). Contract C-I10, C-I11 for enums. Files: `crates/reify-core/src/ty.rs` and the compiler's enum sites; `[]` beyond that, for the architect. Size L. Prerequisites: β, ζ. Signal: T-01 and T-02 are rejected with exit 1; the controls D-17, D-18 and A-12 still pass. Test-first, as #11339 says: if a cell is already green, stop and report.
- **δ. Structure and trait types carry identity.** Contract C-I10, C-I11 for `StructureRef`, `TraitObject`, `Applied`, bounds, parent traits and required sub-components; deletes the rule of C-E12 and β's interim lookup. Files: `crates/reify-core/src/ty.rs`, `crates/reify-ir/src/traits.rs`, `crates/reify-compiler/src/types.rs`; `[]` beyond that; the held lines of section 5. Size L. Prerequisites: γ, η. Signal: T-03 to T-08 are rejected with exit 1; T-09 and T-10 print `Entry.fk = 1`.

**Phase 2: the module environment**

- **ε. A default function's signature is stored resolved in its trait.** Contract C-E8. Files: `crates/reify-compiler/src/types.rs`, `traits.rs`, `trait_contracts.rs`, `conformance/checker.rs`, `functions.rs`. Size M. Prerequisites: #5525. Signal: D-01 to D-04 pass.
- **ζ. The module environment, its provider, and each definition's module.** Contract C-E1 to C-E4, C-I4 for every kind but functions. The module's own phases build their tables through it; behaviour does not change. Files: new `crates/reify-compiler/src/compile_builder/module_env.rs`; `types.rs`; `compile_builder/ctx.rs`, `traits_phase.rs`, `entities_phase.rs`, `names_phase.rs`; `lib.rs`; `program.rs`; `module_dag.rs`; `stdlib_topo.rs`; `prelude_context.rs`; `written_types.rs`; `crates/reify-ir/src/traits.rs` (the enum definition's module). Size L. Prerequisites: #5525. Unlocks: γ, η, λ, ο. Signal (intermediate): every cell keeps its current state; the 18 non-test compile callers pass a provider; `scripts/assert-module-scc.py check` does not grow a cycle (INV-ARCH-1).
- **η. The compile scope carries the module environment.** Contract C-E5 first half, C-E12. Readers of the module-level scope fields and of the type-driven member walk switch to it. Files: `crates/reify-compiler/src/scope.rs`, `expr.rs`, `entity.rs`, `functions.rs`, `member_path.rs`, `connect.rs`, `source_unit.rs`. Size L. Prerequisites: ζ. Unlocks: θ, δ. Signal (intermediate): no cell changes state.
- **θ. `compile_expr` reads enums and functions from the scope.** Contract C-E5 second half. A mechanical change to about 143 call lines. Files: the callers of the `compile_expr` family in `crates/reify-compiler/src/` (the architect acquires the list) and `crates/reify-eval-source/src/local_scope.rs`. Size L. Prerequisites: η. Unlocks: ι, κ, μ, ν. Signal (intermediate): no cell changes state.
- **ι. Trait defaults compile under the trait's environment.** Contract C-E6, C-E7; replaces the guards task #5525 installs at these sites. Files: `crates/reify-compiler/src/types.rs`, `traits.rs`, `trait_requirements.rs`, `conformance/checker.rs`, `conformance/mod.rs`, `functions.rs`, `compile_builder/traits_phase.rs`. Size L. Prerequisites: θ, ε, β. Signal: D-05 to D-16 pass (`reify eval` on D-06 prints `Pad.lu = 2419200 s`; on D-13 `Entry.ff = 30`); D-17 to D-19 still pass. This also makes units and constructors usable in any default function body, which fails today even inside one module.
- **κ. Constraint definitions: arguments in the caller, predicates and defaults in the definition.** Contract C-E9. Files: `crates/reify-compiler/src/scope.rs`, `expr.rs`, `entity.rs`, `geometry_query_hoist.rs`, `compile_builder/defs_phase.rs`, `types.rs`. Size L. Prerequisites: θ, β. Signal: K-01 to K-09 pass; K-10 still prints `VIOLATED Big#0[0]`.
- **λ. Alias bodies resolve in the alias's module; a `pub` alias may name a private type** (supersedes #10974). Contract C-E10, D-4. Files: `crates/reify-compiler/src/types.rs`, `type_resolution.rs`, `compile_builder/aliases_phase.rs`; `docs/prds/v0_6/cross-module-parametric-alias-propagation.md` (the supersession note). Size M. Prerequisites: ζ, δ. Signal: A-01 to A-08 and A-10 pass; A-09, A-11, A-12 still pass.
- **μ. `@test_eval` arguments are compiled where they are written.** Contract C-E11. Files: `crates/reify-compiler/src/annotations/materialize.rs`, `entity.rs`, `types.rs`. Size M. Prerequisites: θ, β. Signal: N-01 and N-02 print `H.f = Foo { dummy: 0 }` with exit 0.
- **ν. The new core's module context is the module environment** (adopts #11206). Contract C-E13, C-I7's conversion; removes the per-module re-derivation of callees and the refusal of two same-named reached functions on the new path. Files: `crates/reify-eval-source/src/module_context.rs`, `definition_scope.rs`, `local_scope.rs`, `member_table.rs`, `unit_content.rs`. Size M. Prerequisites: θ, β, #10651. Signal: no CLI surface uses the new engine before task #10551, so the signal is entries in the new core's corpus (`crates/reify-eval-instances/tests/corpus/`, run in the merge gate) for the shapes of D-06, D-11 and F-02, passing by path.

**Phase 3: closing**

- **ξ. An importer sees only an import's `pub` surface, for every kind** (adopts #10456). Contract C-V1 to C-V3. Files: `crates/reify-compiler/src/compile_builder/module_env.rs`, `name_env.rs`, `type_resolution.rs`, `compile_builder/enums_phase.rs`; `crates/reify-core/src/diagnostics.rs`. Size M. Prerequisites: ι, κ, λ, μ, δ, β. Signal: P-01 and P-02 are rejected with exit 1 and a message that says the name is private and to which module; every other cell keeps passing. The prerequisites are the whole point: every site that compiles a library's text in a consumer is switched before the consumer's own view narrows.
- **ο. The old engine refuses a sub-component it would bind wrongly.** Contract C-L1. Files: `crates/reify-eval/src/def_env.rs`; `crates/reify-core/src/diagnostics.rs`; `crates/reify-compiler/src/compile_builder/entities_phase.rs` (the template expression enumerator becomes shared). Size M. Prerequisites: β, ζ. Signal: `reify check` and `reify eval` on S-01 exit 1 with the Error of C-L1; S-04 still passes.
- **π. Two ratchets.** Invariants I2, I3. New `tests/infra` member in Python with its `.sh` wrapper and its row in `tests/infra/run-all-classification.manifest` in the same diff; hermetic fixtures that flag and clear. Size M. Prerequisites: ξ. Signal: the member runs in the gate; a fixture type with a raw `reify_ast::Expr` field outside `Foreign<_>` fails it, and so does a fixture file that calls `name_env::bind` outside `module_env.rs`. It checks constructs, not prose.
- **ρ. Documentation.** The four deliverables of the overlay's docs-truth gate. (1) Spec: a subsection of `docs/reify-language-spec.md` §7 stating the rule, C-R2, and what an importer can do with a private type. (2) Chunks: `crates/reify-mcp/src/tools/chunks/syntax.md` (the module section), `functions.md`, `traits.md`, `constraints.md`, each verified against a compiling smoke `.ri`. (3) A worked multi-file example under `examples/best_practices/` (a library with a private helper, a private unit and a trait default, and an importer) with its `INDEX.md` line. (4) `.claude/skills/reify-design/SKILL.md`: the index line, and the line that says `eval` and `build` are single-file, corrected. Size M. Prerequisites: ι, κ, λ, ξ. Signal: the example compiles in the examples smoke test and `reify eval` on it prints the library's values; an author who asks "can a library keep a helper private" finds the answer from the module chunk.
- **ω. Close.** The terminal status stamp on this PRD and its capability manifest, with the landed task ids. Prerequisites: every other task. Signal: the committed header.

**Order that matters.**

- Nothing narrows what an importer's compile sees (ξ) until every consumer-compiled site resolves under the defining module (ι, κ, λ, μ) and identity is in place (β, δ).
- β does not wait for the environment: it fixes the compiled-code half on its own.
- ι and κ depend on β, because a call in a default or a predicate needs both mechanisms.
- δ depends on η only to delete the interim rule C-E12.
- The same files recur across tasks (`expr.rs`, `types.rs`, `conformance/checker.rs`, `type_resolution.rs`); the dependency edges above already order every pair that shares one, except β with ε and ζ, which share `functions.rs`, `types.rs` and `program.rs`: the decompose session adds an edge ζ on β.

**Companion corrections at decompose** are the last column of section 6.

## 9. Out of scope

- Evaluation-side changes to the old engine beyond C-I9 and C-L1. Geometry re-realisation by structure name, instance type names read back from values, and the sub-component cases S-02 and S-03 wait for the engine switch (#10551).
- Qualified references (`<binding>.Name`, and the spec's "full qualified paths always work"): `stdlib-namespace.md` and task #5505.
- A warning when a private type's shape is observable through a `pub` interface. Leo was told the consequence (D-4) and no warning was asked for.
- Purposes. The compiler refuses a purpose application today (`PurposeApplicationNeedsNewEngine`); their scoping belongs to the new core's purpose work.
- Top-level field definitions of a library read at evaluation (see open question 2).
- `@test_eval` on the new core, which has no annotation handling yet.
- The defects found beside the class and not caused by it: a generic structure with a `param` of its type parameter panics at evaluation with an explicit type argument; a module's own unit is unknown inside its own function bodies; a constraint-definition application inside a trait lowers as a function call. They need their own tasks; the decompose session files them through the curator, not in this batch.

## 10. Open questions (tactical)

1. **How α encodes "Required".** Suggested: per cell, an exit code plus lists of required and forbidden substrings; an Error cell requires exit 1 and the kind of diagnostic, not its wording, until the owning task fixes the wording. Decide in α.
2. **Is a library's field definition reachable at evaluation from a consumer?** D-16 is specified at `reify check`. The compiler copies fields into the consumer's bindings today and the evaluator snapshots only the entry's fields. If `reify eval` on D-16 gives `undef` after ι, ι adds the field to what the consumer's compile inlines, or files the gap with an owner. Decide in ι.
3. **Wording and codes of the three new diagnostics** (`ForeignModuleUnavailable`, `PrivateDefinition`, the sub-component refusal). Decide in ζ, ξ, ο.
4. **Memoising environments.** The provider builds one environment per module per program. Whether the GUI's recompile-on-edit path needs a cache across compiles is a measurement for ζ.
5. **Hashes.** Whether any golden content-hash test, the persistent cache, or the LSP and GUI caches pin a function or call hash that C-I6 changes. β finds out by running them; a changed golden is updated in β's diff.
6. **Signatures inside one module.** C-I8 relies on a module not declaring two functions with identical name and parameter types. The duplicate check exists by reading; β confirms it with a probe.
7. **A dirty editor buffer whose path is not on disk, beside an existing `<stem>/mod.ri`**, could give two files one path. Not run. ζ's provider reports it as an Error if it can occur.

## 11. Provenance

Investigation and design seats (2026-12-07/08): six sweep seats (text carriers, tasks, traits, aliases and constraint definitions, the evaluator, the new core), two option-design seats, a critic on the lead's synthesis, three fact seats for this PRD (identity, module environment, seams), and a critic on this draft. Their reports are in the evidence folder named in section 1. The lead re-ran the decisive cells; the catalogue was generated by running all 68.

Read, not run: everything about `task/5525` and `task/10651`; the held-line test counts; the sizes; C-E12's claim that the overlay is enough for the catalogue's cells; the "Required" column of the catalogue.
