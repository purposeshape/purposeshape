# PRD: Cross-module lexical scoping

Status: **active**. Authored 2026-12-07/08 in a `/team` session that Leo asked for after escalation esc-5525-9 on task #5525. Leo ruled on the decisions in section 4; one is proposed and awaits him (D-3a). Shape: **B+H** (contract in section 3, boundary cells in section 7). Milestone: v0_6.

**Catalogue:** `docs/prds/v0_6/cross-module-lexical-scoping.cells.md` ("the catalogue") holds 85 cells. A cell is a small multi-file `.ri` program, one command, what that command printed on main when the catalogue was generated, and what this PRD's rule requires. A cell id such as `F-02` below refers to it.

**Code anchors:** by symbol or file. Statements about the workspace were verified at main `4c388fcbc2` (2026-12-07) and re-read at `a8321735ed` (2026-12-08) by the seats named in section 11; re-locate at implementation time. Statements about branch `task/5525` were read, not run.

**Words used here.** A *module* is one `.ri` file. The *library* is a module that is imported and the *importer* is the module that imports it. The *defining module* of a piece of source text is the module whose file contains it. A *consumer* is a module whose compile has to compile text written in another module: a structure that conforms to another module's trait, a use of another module's type alias, an application of another module's constraint definition. *Module-level names* are the names of enums, functions, structures and occurrences, traits, units, type aliases, constraint definitions and field definitions. A *call node* is the compiled form of a call to a user function.

---

## 0. Goal and what a user observes

**The rule.** A name written in a module means what that module's own scope says it means, wherever that module's code ends up being compiled or evaluated.

Reify breaks this rule today in three ways (section 1). Most of the breaks are silent: a design evaluates to a wrong number, or to `undef` with exit 0, and `reify check` prints `All constraints satisfied.`

When this PRD closes, a user observes:

- A library can keep helpers private. An imported `pub fn`, `pub structure`, `pub trait` or `pub constraint def` that uses a private function, unit, enum, alias, trait or field of its own module, or a `pub` item of a module that only the library imports, gives the same answer when imported as when the library is run on its own (cells F-01, F-03, F-05, F-10, D-05, D-14, K-01, K-04, A-01).
- Nothing the importer defines changes what the library's code means. An importer's function, unit, enum, structure, trait or member with the same name as one the library uses does not replace it (F-02, F-04, D-06, D-08, D-11, D-13, D-24, K-02, K-05, T-09).
- Two modules' definitions with the same name are different types. The importer's own `enum Grade` is not the library's `Grade`, its own `Inner` or `trait Seal` is not accepted where the library's is required, and `==` between values of two different enums is an Error (T-01 to T-08, T-11 to T-13).
- A trait's default uses only what the trait and its parents declare, plus the names of the trait's own module. A default that uses anything else is an Error where the trait is written (D-19 to D-22).
- A `pub` alias, signature, member, bound or requirement may name a private type of its own module. The importer can hold, pass and match such a value; it cannot name or construct it (A-10, A-12).
- The importer cannot use an import's private name of any kind, and the error says the name is private (P-01 to P-05).
- An author is told about a bad name in a trait default or a constraint definition where it is written, not where it is used (D-20, K-07).
- One thing the old evaluation engine cannot do is refused loudly instead of answered wrongly: a library's sub-component whose target the old engine would bind to a different structure (S-01, S-05).

`reify check` and `reify eval` on the catalogue's cells are the observable surface; section 7 says how they become a gate.

## 1. Background: the three ways the rule breaks

All measurements below are from `reify` built from main on 2026-12-06 (before task #5525); the catalogue records each one.

**1. Source text crosses the module boundary and is compiled in the consumer.** Four kinds of compiler output carry uncompiled syntax (`reify_ast`) out of the defining module:

| Carrier | Compiled where today | Cells |
|---|---|---|
| Trait defaults: `DefaultKind::{Param, Let, Constraint, Fn}` | In every conforming structure's compile (`conformance::checker`, `functions::compile_assoc_function`), and the default function's signature again at every dispatch call site (`trait_contracts::assoc_fn_overloads`) | D-01 to D-26 |
| Type-alias bodies: `CompiledTypeAlias.type_expr` | At every use site (`type_resolution`). Alias names inside the body are already resolved correctly through `body_scope`; enum, structure and trait names are not | A-01 to A-08 |
| Constraint-definition predicates: `CompiledConstraintDef.predicates` | Only where the constraint is applied (`entity::instantiate_constraint_predicates` substitutes the caller's argument syntax into the predicate's syntax). Never in the defining module. Parameter defaults are never read at all | K-01 to K-10 |
| `@test_eval` annotation expressions: `AnnotationArgValue::Expr` | At evaluation, against the evaluated module's names (`annotations::materialize`) | N-01, N-02 |

**2. Compiled code names its target by a bare string, and evaluation looks the string up in one program-wide table.** `CompiledExprKind::UserFunctionCall { function_name: String }`, `SubComponentDecl.structure_name` and the trait-dispatch symbol `"{conformer}::{trait}::{method}"` carry no module. `CompiledFunction` and `TopologyTemplate` do not record the module they came from. The old engine's table (`DefEnv::function_table`) is the entry's definitions, then each direct import's `pub` definitions, then the standard library. So a library function's call to its own private helper finds nothing, or finds the importer's (F-01, F-02), and a library's sub-component can be built from the importer's structure (S-01).

**3. Types and trait references are names.** `Type::Enum(String)`, `Type::StructureRef(String)`, `Type::TraitObject(String)`, `Type::Applied { name }`, `TraitRef.name`, `refinements` and `trait_bounds` are compared as strings, and `==` between enum values is not type-checked at all (T-01 to T-13).

Each break shows as one or more of three symptoms: **hidden** (the library names its own private item and the consumer cannot see it), **capture** (the consumer or an earlier import has an item of that name and the library's reference binds to it), **two-hop** (the library names a `pub` item of a module it imports and the consumer does not).

**What already works.** Unit literals inside compiled bodies, value constructors (`let i = Inner()`), builtin calls and a trait parameter's declared type are resolved where they are compiled (S-04).

**A leak that hides the breaks.** An importer's compile can see a direct import's private functions, traits and structures (task #10456; on main today its private enums too, which task #5525 closes for names the importer writes). So a private function "works" at compile and evaluates to `undef`. Closing the leak for a name kind before the consumer-compiled sites for that kind are fixed rejects valid programs: that is how the regression behind esc-5525-9 arose. Section 8 orders the work so this cannot happen again.

**Why not repeat the fix ruled for #5525 at every site.** That fix (esc-5525-9, option B) removes the defining module's own enum names from the set hidden from the importer while a trait default is compiled. A hide set keyed by name cannot fix capture (the consumer's definition still wins its name) or two-hop (the third module is not in the consumer's tables at all), exists only for enums, and has to be remembered at each site (heuristic 10, clear invariants uniformly enforced; heuristic 11, SPOT). Cell D-10 is a capture it does not reach.

The investigation's evidence, with every run, is in `/home/leo/.claude/spawn-briefs/reify-cross-module-resolution-class-2026-12-07/evidence/` on the authoring host. Nothing in this PRD depends on that folder: the catalogue carries every cell's sources.

## 2. Sketch of approach

Four mechanisms, each with one home.

1. **A definition knows its module, and a compiled reference carries it** (section 3.2). One identity type, `DefRef`. A call node carries a `FnRef`: the callee's `DefRef` and parameter types. Enum, structure and trait types carry their `DefRef`. Evaluation and type checks compare identities, not names. This fixes breaks 2 and 3.
2. **A module's name tables are one value, and any compile that must resolve that module's text is handed it** (section 3.3). The value is the *module environment*. Text that has to be compiled in a consumer is wrapped so that the only way to compile it is under its defining module's environment, with the consumer supplying only the members the text's own definition declares. This fixes break 1.
3. **The leak is closed last** (section 3.6), once every consumer-compiled site resolves under the defining module's environment, and the private-name error becomes one diagnostic for every kind.
4. **A cell harness with a baseline of known failures** (section 7) lands first. Every later task removes its rows. Two structural ratchets land last so a new carrier of raw syntax, or a new place that builds name tables, is caught.

Mechanisms 1 and 2 are both needed for one case: a function call inside a trait default or a constraint predicate. Mechanism 2 makes the consumer's compile choose the library's function; mechanism 1 makes evaluation find it (D-13, K-02).

Trait defaults and constraint predicates stay compiled at the consumer, not once in the defining module. Their text is now closed over what the definition declares (decision D-3), which would allow compiling once; this PRD does not do that, because it would add rules about the types of overrides and an instantiation step that nothing here needs.

The old evaluation engine is being replaced (hold note `docs/notes/old-evaluation-core-hold.md`). This PRD changes it only where a type changes under it (section 5) and through code outside the hold: the function lookup lives in `reify-expr` and the function table in `reify-eval`'s `def_env.rs`, so function calls come out right on both engines (decision D-8). Sub-components do not (decision D-9).

## 3. Contract

### 3.1 The scoping rule

- **C-R1.** Every module-level name in a piece of source text resolves in the module environment of that text's defining module. This holds in the module's own compile, in a consumer's compile, and at evaluation.
- **C-R2.** These, and only these, are supplied by the consumer: for a trait's default, the members that the trait or its parents declare (a parameter, a let, a sub, a function, with or without a default) and `self`; for a generic, its type arguments; for a constraint application, its arguments. A conformer member the trait does not declare is not visible to the trait's text, as a bare name or through `self`.
- **C-R3.** Order for a bare identifier in consumer-compiled text: constraint-application arguments; then local binders (match arms, lambda parameters); then the declared members of C-R2; then the text module's field definitions; then builtin constants; else it is unresolved. A module's own text keeps today's order unchanged. Module-level kinds other than fields are reached only by syntactic position (a callee, `E.V`, a unit suffix, a type position, `Trait::f`) and always in the text's module.
- **C-R4.** Visibility is checked where a name is written. An importer's text may name an import's `pub` definitions and nothing else of it (resolution-unification D-5, D-7). A module's own text may name everything in its own scope. Nothing at evaluation filters by visibility.
- **C-R5.** A `pub` definition may name a private type of its own module in its interface (decision D-4). The consumer type-checks values of that type in full and cannot write its name.
- **C-R6.** A name in a trait's default that C-R2 and C-R3 do not resolve is an Error in the trait's own compile, with or without a conformer. Each default is checked once there for name resolution only (unresolved names, functions, units, types, enum names); its type diagnostics stay at the conformer, where the member types are known. The same holds for a constraint definition's predicates and parameter defaults (decision D-3a).

### 3.2 Identity

- **C-I1.** `DefRef { module: ModulePath, name: String }` in `reify-core`'s `identity.rs`. It replaces the unused `EntityPath`. The kind is given by where the reference sits.
- **C-I2.** `module` is absolute: the path the defining module was compiled under (`ModulePath::single(<stem>)` for an entry, the dotted import key otherwise). There is no "local" or empty form. Compiled IR is copied between modules (inlined constructor defaults, default padding, instantiated generics), so a relative marker would change meaning when copied.
- **C-I3.** A path is unique within one program (the module graph is keyed by it). Identity is defined within a program, not across programs; a module's path already depends on whether it is the entry (its content hash includes the path). The new core compiles each module under the same dotted key the entry's program uses, so the stamps agree.
- **C-I4.** A definition is stamped once, where it is compiled: `CompiledFunction`, `EnumDef`, `TopologyTemplate`, `CompiledTrait`, `CompiledTypeAlias`, `CompiledConstraintDef` and `CompiledUnit` each record their module. An instance method registered for a conformer is stamped with the conformer's module; a trait static function with the trait's.
- **C-I5.** A reference copies the identity of the definition it resolved to. It is never computed from the module that contains the reference.
- **C-I6.** Equality and hashing are structural. `Display` prints the bare name, so today's diagnostics and golden text do not change; `qualified()` prints `a.b::Name`. A diagnostic that reports two definitions whose bare names are equal prints both qualified, through one shared formatter (task γ owns it). Content hashes fold the module explicitly, never through `Display`.
- **C-I7.** The call node, shared with `docs/prds/v0_6/generic-instantiation-and-call-binding.md` §6.3 (decision D-12). `FnRef { def: DefRef, params: Vec<Type> }` in new `crates/reify-ir/src/fn_ref.rs`; the node is `UserFunctionCall { callee: FnRef, args }`. That PRD's `origin: Local | Prelude` is replaced by the module in `def`. `build_user_function_call_expr` takes the function the overload resolver matched; a trait-method call builds the key from the conformer's method signature. One constructor and one hash fold (tag, callee, arguments). `type_args` on the node, the `bind_user_call` binder, the post-pass that reads the binding and the `intrinsic` projection stay that PRD's (tasks #9362, #8897). The name-based intercepts in `reify-expr`'s `eval_expr` are not changed here.
- **C-I8.** Lookup. `reify_expr::find_matching_compiled_function` takes the `FnRef` and returns the function with that `def` and those parameter types, or none. It no longer chooses among overloads from argument types. Replacing the slice with an indexed table and threading it through `EvalContext` stays task #9363's. A miss records a cause naming the callee, so the CLI prints its `is undef (because: ...)` note (INV-SF-1, `undef-has-provenance`).
- **C-I9.** The function table. `CompiledProgram` gains `modules`: every module compiled for the program, the standard library included, keyed by path. `imports` and what the entry can see do not change. `DefEnv::function_table` lists today's entries first, in today's order, then every other function of every module in `modules`. A consumer that still resolves by bare name over that slice (the `@test_eval` compile, until task μ) takes the first match, which is today's answer wherever today has one (cell F-12).
- **C-I10.** Types. `Type::Enum`, `Type::StructureRef`, `Type::TraitObject` and `Type::Applied.name` carry a `DefRef`. So do `CompiledTrait.refinements`, `TopologyTemplate.trait_bounds`, `TraitRef.name` and a trait's required sub-component. `Value::Enum.type_name`, `StructureInstanceData.type_name`, `StructureMeta.declared_trait_bounds` and `SubComponentDecl.structure_name` stay strings: they are display or old-engine payloads, and the new core binds sub-component targets per module already.
- **C-I11.** A lookup driven by a type (a match's exhaustiveness and binder types, a member walk, a bound check) finds the definition by the type's `DefRef` through the provider of section 3.3, so it reaches a definition two imports away (T-13).
- **C-I12.** An instantiated copy of a generic structure belongs to the generic's defining module: it is stamped with that module, its name is built from the qualified names of its type arguments, and it is not one of the instantiating module's own definitions when that module's environment is built. Two modules that instantiate the same generic at the same arguments get the same type.
- **C-I13.** `==` and `!=` between values of two different enum types is a compile Error (decision D-13), inside one module and across modules alike.

### 3.3 The module environment

- **C-E1.** `ModuleEnv` (new `compile_builder/module_env.rs`) holds everything one module's text resolves against: the unit registry; the type-resolution name sets (aliases, structure names, trait names, the enum fallback, the local-enum shadow set) as one value `TypeNames`; the enum and function bindings; the constructor view and the sub-component target view; the trait table; the constraint definitions; the field definitions; the trait contracts; and the module's path. Each binding keeps the origin `name_env` already computes and today drops (`Bindings::winning_candidates`).
- **C-E2.** One constructor, `ModuleEnv::of(module, tier)`, builds it from a `CompiledModule` and the modules it was compiled against, using `name_env`'s tier order. It is immutable. It installs no thread-local. A module under compile gets the same struct from its own compile state; the function table's in-progress state stays a separate consumer of it.
- **C-E3.** `CompiledModule` gains `compiled_against: Vec<ModulePath>`: the modules its compile could see, in precedence order, after `cfg` filtering and re-export closure. It is written by the compile entry that supplies the prelude slice.
- **C-E4.** The provider, `ModuleEnvs::env(&ModulePath)`, returns a module's environment or says it is absent. Inside `compile_program` it is backed by the module graph and memoised per path. A caller that has only a prelude slice gets a slice-backed provider; the standard library is always available. An absent module is an Error (`DiagnosticCode::ForeignModuleUnavailable`) naming the module whose text needed it and the module that is missing, once per pair. It is never a fallback to the consumer's tables.
- **C-E5.** The scope split. `CompilationScope` is the consumer's bindings plus `module: &ModuleEnv`. `compile_expr` loses its `enum_defs` and `functions` parameters and reads them from the scope's environment. The constructor role of today's one template registry reads the environment; the member walk reads the template named by the type's `DefRef` (C-I11).
- **C-E6.** `Foreign<T> { origin: ModulePath, text: T }` in the compiler's `types.rs` wraps every piece of syntax that a consumer compiles: trait defaults, alias bodies, constraint predicates and parameter defaults, and the lets that geometry-query hoisting mints from them. Code that resolves names in the text can reach it only through `Foreign::compile_with`, which builds the scope of C-R2 and C-R3 over `envs.env(origin)`. Code that only inspects the text's shape (matching a default's kind, documentation, hover) reads it through `Foreign::syntax`; the callers of `syntax` are an allow-list held by task π.
- **C-E7.** Each merged trait default keeps its own origin. A trait's parent may live in a third module; `collect_all_requirements` looks a parent up in the refining trait's environment, by the parent's `DefRef` (D-25, T-09, T-10).
- **C-E8.** A default function's signature is resolved once, in the trait's compile, with the trait's type parameters, and stored (`DefaultKind::Fn { fn_def, sig }`). The conformer and every dispatch call site read the stored signature. It is resolved there today and then dropped for functions that have a body.
- **C-E9.** Constraint definitions. An application compiles each argument in the caller, as today, and binds each parameter to its compiled argument in a derived scope (the first tier of C-R3). The predicates are compiled under the definition's environment with that scope and nothing else of the caller's. An omitted parameter with a default gets the default compiled under the definition's environment. Argument syntax is no longer substituted into predicate syntax. A geometry query hoisted out of a predicate becomes a member let of the applying structure, compiled under the same derived scope and environment, and keyed by the definition's `DefRef`, the application's index and the query's position.
- **C-E10.** Alias bodies resolve under the type names of the alias's defining module, with an empty type-parameter scope for a plain alias and the bound arguments for a parametric one. This is built on the explicit resolution context of tasks #8643 and #9364 (decision D-14): the environment that #9364's `with_bound` installs for an alias body is the alias's module's `TypeNames`. `body_scope` and the `NonPubAliasInPubAlias` rejection are removed (decision D-4).
- **C-E11.** `@test_eval` arguments are compiled in the defining module's entity compile and stored, compiled, on the template. `annotations::materialize`'s public function returns the stored value, so its caller in the held file `engine_eval.rs` does not change. Their diagnostics are reported in the defining module's compile.
- **C-E12.** Type positions inside consumer-compiled expressions read the thread-local enum scopes today. Until task #8643 lands, `Foreign::compile_with` installs the origin module's enum scopes for its extent, in that one place. Task #8643 converts that install with the others.
- **C-E13.** The new core's `ModuleContext` (`reify-eval-source`) is built on `ModuleEnv`. A member inherited from a trait binds its units, constructors and trait calls in the trait's module, as it already binds functions and enums, and reads only the trait's declared members from the conformer. The new core then has no second copy of the binding rule.

### 3.4 Old-engine limit

- **C-L1.** `reify-eval`'s `def_env.rs` (not a held file) gains a check that compares, for every sub-component declaration in every template the old engine will evaluate, the structure the declaring module's environment binds with the one `DefEnv::resolve_template` returns. Where they differ it returns an Error that names the sub-component, its structure, and both candidates with their modules. `LoadedProgram::new` runs it, so the CLI's commands report it and exit non-zero; the GUI's load path in `gui/src-tauri/src/engine.rs` reports it the same way.
- **C-L2.** The case where the old engine finds no structure at all stays the Error it prints today (`references unknown structure`); task #10580 keeps it as a record. Both go away at the engine switch. Task #10551's text gains a line at decompose: flip cells S-01 to S-03 and S-05 to their new-engine values and delete the check of C-L1.

### 3.5 Invariants

- **I1.** The rule of section 0, as specified by C-R1 to C-R6.
- **I2.** In the compiler's output types, syntax that names definitions (`reify_ast::Expr`, `TypeExpr`, a declaration, `FnDef`) appears only inside `Foreign<_>`. Held by a ratchet (task π). `AnnotationArgValue::Expr` in `reify-ir` is the one baseline row: after task μ it is read for documentation only.
- **I3.** In `reify-compiler`, module-level tables are built only in `module_env.rs` and in `program_scope.rs` (the old engine's program environment, until the switch). Held by a ratchet on calls to `name_env`'s binding functions elsewhere (task π).
- **I4.** An absent environment is an Error, never the consumer's tables (C-E4).
- **I5.** Every cell of the catalogue either passes or is listed in the baseline with a live owning task (section 7).

### 3.6 Closing the leak

- **C-V1.** `ModuleEnv::of` gives a module the `pub` surface of each user import (`name_env::Surface::DirectImport`) for every kind. A function a trait registers is visible when its trait is (a static function) or when its conformer is (an instance method); its own `is_pub` flag is not consulted (F-10).
- **C-V2.** A name in a module's own text that resolves to a private definition of a direct import is an Error with one code (`DiagnosticCode::PrivateDefinition`) for every kind, saying the kind, the name and the module it is private to. For a function name with several overloads, only the `pub` ones are candidates; when none of them accepts the call and a private one would, the Error is this one (P-05). A call to a function that does not exist keeps today's diagnostic.
- **C-V3.** The hide set that task #5525 installs (`HIDDEN_ENUM_NAMES`) and its guards at the trait-default sites are deleted: the environment each piece of text is compiled under already has the right surface.

## 4. Resolved design decisions

Leo ruled these on 2026-12-07 and 2026-12-08. Where a later ruling replaced an earlier one, both are said.

- **D-1. The rule covers every module-level name kind.**
- **D-2. In text a trait supplies to a conformer, every module-level name binds in the trait's module.** The new core binds constructors, units and trait calls in the conformer today; its PRD gives no language reason, only that one registry served two roles. Task ν changes it.
- **D-3. A trait's default may use only what the trait and its parents declare, plus the names of the trait's own module.** Implicit access to other conformer members is abolished. Leo first answered that it should stay, then asked what it is for, and ruled "abolish it" on these facts: no use in the 1,312 tracked `.ri` files (222 trait blocks, 73 with defaults, 9 default functions; a heuristic scan that did not cover sources inlined in Rust tests); it lets a default read a conformer's non-`pub` let; `mass = volume * 1000.0` against a conformer whose `volume` is a length silently gives `2000 m`; a conformer that lacks the member gets an error naming neither the trait nor the default; and bounded generics already forbid member access the bound trait does not declare. What is lost: a default that works for any member type (`let area = w * h`), until traits take type parameters.
- **D-3a. Proposed, awaiting Leo: a constraint definition's predicates and parameter defaults may use only its parameters, plus the names of its own module.** The lead recommended one rule for both and Leo's "abolish it" did not say whether it covers this. The contract is written on it (C-R2, C-R6, C-E9; cell K-10). If he keeps the feature for constraints, C-E9 adds the applying structure's members as a last tier, C-R6's check defers bare identifiers that are not parameters to the application, and K-10 becomes a control.
- **D-4. A `pub` interface may name a private type of its own module**, for every kind. Private then means "cannot be named", not "free to change": an importer's match on such an enum must be exhaustive (A-12). Two things are reversed: task #10974 (a definition-site error for a `pub` alias naming a private enum) is cancelled as superseded by task λ, and the existing rejection of a `pub` parametric alias that names a private alias is removed.
- **D-5. One PRD owns the class.**
- **D-6. The fix ruled for #5525 stands as an interim.** This PRD does not change that task. Task ι replaces its guards and task ξ deletes its hide set.
- **D-7. Type identity for enums, structures and traits is in this PRD.** Enums first. Programs that are wrongly accepted today are rejected.
- **D-8. Function calls are fixed on the old engine too.** Leo first ruled the old engine's behaviour a declared limit. The lookup and the table turned out to be outside the hold, with held files only following a type, and a separate name-only path would exist only to keep the wrong answers.
- **D-9. Sub-components on the old engine are a declared limit, and the silent case is refused with an Error** (C-L1). The old engine keys structures by bare name inside held state.
- **D-10. Visibility is a compile-time rule only** (C-R4). The evaluation-time `pub` filter is what turns a library's call to its own private helper into `undef` today.
- **D-11. Until task ξ lands, an importer that calls an import's private function directly starts to work** once task β lands (today it compiles and evaluates to `undef`). Cell P-02 is the baseline row for it. Leo accepted this window with D-8.
- **D-12. The call node has one shape, built now.** `generic-instantiation-and-call-binding.md` already specifies `UserFunctionCall { callee: FnRef, .. }` with `FnRef { name, params, origin: Local | Prelude }` (its ruling R5). `Local | Prelude` is relative to the module being compiled and stops being true when compiled code is copied into another module, so the defining module takes its place. Task β builds the type, the field and the exact lookup now; that PRD's tasks #9362 and #9363 keep the rest. Waiting for them would park the function fix behind six pending tasks.
- **D-13. `==` and `!=` between values of two different enum types is a compile Error.** Today it gives `false` inside one module and a wrong `true` across modules for same-named enums.
- **D-14. The alias task goes after the type-resolution refactor.** It depends on task #9364, which waits on #8643, #9358 and their prerequisites. Leo chose this over "no fixed order" and "alias fix first", knowing that the visibility closure, the ratchets, the documentation and this PRD's close wait with it.

## 5. Pre-conditions

- **Task #5525** (resolution-unification λ) lands first. It edits the same conformance sites, `def_env.rs`, `expr.rs` and `functions.rs`, and it is being re-planned under esc-5525-9. Tasks α, β, ε and ζ depend on it.
- **Task #9364** (and through it #8643, #9358, #8903) lands before task λ (decision D-14).
- **Releases from the old-core hold.** Three tasks make small edits in held files that only follow a changed name or type. Leo approved each in the 2026-12-08 dialogs; the decompose session records it in each task's `metadata.old_core_release`. The δ count is one line more than the figure he was shown, because `engine_admin.rs` copies `trait_bounds` into a string list; the decompose session tells him.

| Task | Held production lines | Held test lines |
|---|---|---|
| β (call node) | about 9: seven patterns that name the field (`engine_eval.rs` five, `engine_build.rs`, `unfold/optimized_instance_reuse.rs`) and two `.as_str()` calls | 7 |
| γ (enum identity) | 0 | 2 |
| δ (structure and trait identity) | 7: `engine_build.rs` (2), `lib.rs` (4), `engine_admin.rs` (1) | about 36 |

Counting rule: a line is held when its file is listed in `docs/notes/old-evaluation-core-hold.toml` or lies under a listed directory; counts are `git grep` hits at main `4c388fcbc2` that bind or compare the changed payload; the test counts come from reading, not from a compile.

## 6. Relationship to other work

"Adopt" means: the existing task keeps its id and becomes this PRD's task, with its text, files and metadata rewritten to the task's, and its edge on the follow-up holder #10376 removed by a single-edge removal when the batch is filed.

| Other PRD or task | What crosses | Owner of the seam | Action at decompose |
|---|---|---|---|
| #5525, `resolution-unification.md` λ | The trait-default compile sites; the enum hide set; its pins on rejection text | #5525 lands first; ι and ξ here | Edges α, β, ε, ζ on #5525. ξ updates the pins whose text becomes the private-name Error |
| #9362, #9363, `generic-instantiation-and-call-binding.md` §6.3 | The call node, `FnRef`, the lookup (decision D-12) | β builds the type, the field and the exact lookup; #9362 keeps `type_args`, `bind_user_call` and the post-pass; #9363 keeps the indexed table and `EvalContext` | β's diff adds a dated amendment to that PRD's D9 and §6.3. Amend #9362 and #9363: text, and the `delivered_checks` that β would satisfy (three writes each: sidecar, `.md` twin, task metadata). Edges #9362 and #9363 on β |
| #8897, #8896, #8909 (the standard-library intercepts in `eval_expr`) | Their `intrinsic` projection reads `origin: Prelude` | those tasks | Amend their text: "prelude" is "a module under `std`". No edge |
| #5992 (the compile/eval overload parity test) | Evaluation no longer re-resolves overloads | β | β deletes or rewrites the parity file, as #9363 planned to |
| #11339 (`Type::Enum` records its module) | `Type::Enum` | this PRD | Adopt as task γ |
| #10974 (definition-site error for a `pub` alias naming a private enum) | Reversed by D-4 | task λ | Cancel as superseded by λ, with the cancel-with-children dispositions |
| #10456 (private functions, traits, structures visible to an importer's compile) | `name_env` surface | this PRD | Adopt as task ξ |
| #11206 (the new core's source layer binds an import's private enums) | `ModuleContext` | this PRD | Adopt as task ν |
| #10811 (source-unit mode: one template registry for constructors and member hops; which module a trait default's constructors bind in) | The scope split of C-E5 as the new core sees it | ν decides the trait-default half (D-2) | Edge #10811 on ν; re-read it after ν lands |
| #10580 (a sub-component two imports away is unknown at old-engine evaluation) | `DefEnv::resolve_template` | #10580 stays the record for cells S-02, S-03 | Add the hold edge on #10510: it is old-engine evaluation work |
| #5386 (private structure used across files: message) | The private-name diagnostic (C-V2); cell P-03 is its repro | task ξ | Edge #5386 on ξ, added when the batch is filed so it cannot run first |
| #8643 (`ResolutionCtx` replaces the type-resolution thread-locals; `compiler-module-namespace.md` μ) | `TypeNames`; the install of C-E12; #5525's fourth thread-local | #8643 keeps its conversion | Amend #8643's text: borrow `TypeNames` from `ModuleEnv` where it exists; convert the install in `Foreign::compile_with`; its "no thread-local" check cannot pass while `HIDDEN_ENUM_NAMES` exists, so it converts that one too if it runs before ξ |
| #9358, #9364 (`generic-instantiation-and-call-binding.md` α₁, δ) | Alias bodies through one resolver | #9364 keeps the mechanism; λ sets which module's names | Edge λ on #9364. Amend #9364's text and that PRD's δ section: the bound environment is the alias's defining module's |
| #8631, #8627, #8636 (`compiler-module-namespace.md`: splitting `expr.rs`, explicit imports) | `expr.rs`, which β, η, θ, ι, κ edit | file lock | None. Whichever lands second re-locates |
| #8650 (the scope's `sub_*` maps) | `scope.rs`, `entity.rs`, `member_path.rs`, `connect.rs` (η's files) | file lock | Decompose re-reads it and adds an edge if η's field moves depend on it |
| #10050 (`compile_assoc_function` duplicates signature resolution), #6893 (lambda-parameter annotations in `compile_expr`), #8187 (the enum name check in held `lib.rs`), #8020 (`EnumAccess` typing) | files β, γ, ε, θ edit | those tasks | Decompose re-reads each; an edge only where a design depends on the other |
| #11399 (a lambda applied by another unit calls a function only its defining unit reaches) | the per-unit function table | #11399 | Re-read after β: a call then names its function exactly |
| #10551 (the session-layer milestone) | the second compiler output; the end of C-L1 | ν is the named task for its "rules the existing compile gains" item | Add the line of C-L2 to #10551's text |
| #10969 (`DefEnv`'s per-kind resolvers have no consumer) | `DefEnv::resolve_function`, `overloads` | #10969 | None. After β a lookup by bare name has no future caller |
| #5505 (`stdlib-namespace.md` ν, qualified references) | `<binding>.Name` | #5505 | None. A qualified reference resolves to a definition and then carries its `DefRef` |
| `cross-module-parametric-alias-propagation.md` D2 | `body_scope`; `NonPubAliasInPubAlias` | task λ | λ's diff adds a dated supersession note to D2 |
| `docs/reify-language-spec.md` §4.2, §7.3, §7.4 | the rule's text; what a trait default may use | task ρ | None |
| #5391 (standard-parts library milestone) | libraries with private helpers | #5391 | Edge #5391 on ω |
| #5701 (old-engine registry divergences, held) | none | #5701 | None |

The three tasks that pointed at each other for the visibility leak (#5525, #10456 and the resolution-unification text) resolve to task ξ here.

## 7. Boundary cells

**The catalogue is the boundary-test sketch.** Its 85 cells face both sides of each seam: the defining module's side (the author is told at the definition: D-19 to D-22, K-07, K-10; the controls) and the consumer's side (the importer cannot change, and cannot be broken by, the library's private choices).

| Group | Seam | Cells and owners |
|---|---|---|
| F | function references in compiled code | F-01 to F-11: β. F-12: control |
| S | sub-components on the old engine | S-01, S-05: ο. S-02, S-03: #10580. S-04: control |
| T | type identity | T-01, T-02, T-11 to T-13: γ. T-03 to T-08: δ. T-09, T-10: ι |
| D | trait defaults | D-01 to D-04: ε. D-05 to D-16, D-19 to D-22, D-24 to D-26: ι. D-17, D-18, D-23: controls |
| K | constraint definitions | K-01 to K-10: κ |
| A | type-alias bodies and private-in-public | A-01 to A-08, A-10: λ. A-09, A-11, A-12: controls |
| N | annotation expressions | N-01, N-02: μ |
| P | privacy at the importer | P-01 to P-05: ξ |

An owner is the task after which the cell must pass and keep passing. A cell may pass earlier (D-14, K-01 and N-02 are expected to pass from β, through the leak); its row then goes earlier.

**How they become a gate (task α).** The cells are committed as fixture directories and run by one member of the existing `harness_cli` test binary through the `reify` binary. They are that crate's test fixtures (`crates/reify-cli/tests/fixtures/`), the tier the existing multi-file fixtures use; the capability manifest cites a cell by its directory. Each cell has a machine-readable expectation derived from its "Required" text: an exit code and lines that must, or must not, be printed. A cell that requires a rejection between two same-named definitions requires both module names in the message. A baseline file lists the cells that do not meet their expectation yet, each with the number of the live task that owns it. The test fails when a cell outside the baseline misses its expectation, and when a cell inside the baseline meets it. The failure message names the row to delete. So the baseline can only shrink, and no cell's wrong output is pinned as text.

A task outside this PRD whose change makes a baselined cell pass deletes that row in its own diff; it is a one-line change to a file the failure names, like updating a golden.

Because the harness drives the binary, it follows the engine switch unchanged.

A cell covers only what its sources exercise. Not covered by a cell, and named here so that their absence is not mistaken for coverage: the standard library as the defining module of a default compiled in a user conformer that shadows a standard name (today the shadow lint makes this an Error before the question arises); occurrences; port types; `forall` bodies inside defaults and predicates; a generic enum under the shape of T-01. The two ratchets of task π cover the structure the cells cannot.

## 8. Decomposition plan

Labels are this PRD's own. Task ids are assigned at decompose time. "Signal" is what a user or the gate observes. Sizes: S under 50 changed lines, M 50 to 200, L over 200; they are estimates from reading. Every task that adds a diagnostic gives it a `DiagnosticCode` (INV-SF-6). File lists name the files a task is sure to edit; the architect acquires the rest.

**Phase 0: the ledger**

- **α. Cell harness and baseline.** Files: `crates/reify-cli/tests/harness_cli.rs`; new `crates/reify-cli/tests/harness_cli/cli_lexical_scoping_cells.rs`; new `crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml`; the cell fixtures beside it (not listed one by one). Size L (mostly fixtures). Prerequisites: #5525. Signal: the member runs in the merge gate over all 85 cells; the baseline lists the failing cells with owners; a baselined cell that passes fails the test with the row to delete. Registration: a `#[path]` and `mod` line in the existing binary, no new binary, no wall-clock assertion. Baseline rows cite live task numbers (INV-SF-5). A-10 is in the baseline from the start, because #5525 has landed by then.

**Phase 1: identity**

- **β. The call node carries the callee; both engines look it up exactly.** Contract C-I1 to C-I9 for functions. Files: `crates/reify-core/src/identity.rs`, `lib.rs`; new `crates/reify-ir/src/fn_ref.rs`; `crates/reify-ir/src/expr.rs`; `crates/reify-compiler/src/expr.rs`, `functions.rs`, `compile_builder/ctx.rs`, `compile_builder/post_passes.rs`, `annotations.rs`, `annotations/materialize.rs`, `program.rs`; `crates/reify-expr/src/lib.rs`, `dual_eval.rs`, `making.rs`; `crates/reify-eval/src/def_env.rs`, `tolerance_combine.rs`, `invariants.rs`; `crates/reify-eval-source/src/unit_content.rs`, `reached_functions.rs`; `crates/reify-lsp/src/fea_hint.rs`; `docs/prds/v0_6/generic-instantiation-and-call-binding.md` (the amendment); the held lines of section 5. Size L. Prerequisites: #5525. Signal: cells F-01 to F-11 pass and their rows are removed; `reify eval` on F-01 prints `Entry.a = 10`; F-12 still passes. Every user-call content hash moves once. Until δ, the module of a trait-method callee comes from looking the receiver's structure up in the compiling module's tables.
- **γ. Enum types carry identity; different enums do not compare** (adopts #11339). Contract C-I10 and C-I11 for `Type::Enum`, C-I13, and the shared formatter of C-I6. Files: `crates/reify-core/src/ty.rs`; `crates/reify-ir/src/traits.rs`; the held test lines of section 5. Size L. Prerequisites: β, ζ. Signal: T-01, T-02, T-11 and T-12 are rejected with exit 1, T-01 and T-02 naming both modules; T-13 prints the non-exhaustive-match Error; the controls D-17, D-18 and A-12 still pass. Test-first, as #11339 says: if a cell is already green, stop and report. Generic enums are `Type::Applied` and belong to δ.
- **δ. Structure and trait types carry identity.** Contract C-I10 and C-I11 for `StructureRef`, `TraitObject`, `Applied`, bounds, parent traits and required sub-components; C-I12; the member walk of C-E5; removes β's interim lookup. Files: `crates/reify-core/src/ty.rs`, `crates/reify-ir/src/traits.rs`, `crates/reify-compiler/src/types.rs`, `compile_builder/auto_type_param_phase.rs`; the held lines of section 5. Size L. Prerequisites: γ, η. Signal: T-03 to T-08 are rejected with exit 1, naming both modules.

**Phase 2: the module environment**

- **ε. A default function's signature is stored resolved in its trait.** Contract C-E8. Files: `crates/reify-compiler/src/types.rs`, `traits.rs`, `trait_contracts.rs`, `conformance/checker.rs`, `functions.rs`. Size M. Prerequisites: #5525, β. Signal: D-01 to D-04 pass.
- **ζ. The module environment, its provider, and each definition's module.** Contract C-E1 to C-E4, C-I4 for every kind but functions. The module's own phases build their tables through it; behaviour does not change. Files: new `crates/reify-compiler/src/compile_builder/module_env.rs`; `types.rs`; `compile_builder/ctx.rs`, `traits_phase.rs`, `entities_phase.rs`, `names_phase.rs`; `lib.rs`; `module_dag.rs`; `stdlib_topo.rs`; `prelude_context.rs`; `written_types.rs`. Size L. Prerequisites: #5525, β, ε. Unlocks: γ, η, λ, ο. Signal (intermediate): every cell keeps its state; every non-test compile caller passes a provider.
- **η. The compile scope carries the module environment.** Contract C-E5, first sentence and the constructor role. Readers of the module-level scope fields switch to it. Files: `crates/reify-compiler/src/scope.rs`, `expr.rs`, `entity.rs`, `functions.rs`, `member_path.rs`, `connect.rs`, `source_unit.rs`. Size L. Prerequisites: ζ. Unlocks: θ, δ. Signal (intermediate): no cell changes state.
- **θ. `compile_expr` reads enums and functions from the scope.** Contract C-E5, the parameter removal. A mechanical change to about 143 call lines. Files: `crates/reify-compiler/src/expr.rs`; `crates/reify-eval-source/src/local_scope.rs`; the other callers are for the architect. Size L. Prerequisites: η. Unlocks: ι, κ, μ, ν. Signal (intermediate): no cell changes state.
- **ι. Trait defaults compile under the trait's environment and see only declared members.** Contract C-R2, C-R3, C-R6 for traits, C-E6, C-E7, C-E12; replaces the guards task #5525 installs at these sites. Files: `crates/reify-compiler/src/types.rs`, `traits.rs`, `trait_requirements.rs`, `conformance/checker.rs`, `conformance/mod.rs`, `functions.rs`, `ambient_defaults.rs`, `compile_builder/traits_phase.rs`. Size L. Prerequisites: θ, ε, β, δ. Signal: D-05 to D-16, D-24 to D-26, T-09 and T-10 pass (`reify eval` on D-06 prints `Pad.lu = 2419200 s`; on D-13 `Entry.ff = 30`); D-19 to D-22 are rejected at the trait; D-17, D-18, D-23 still pass. The task's diff declares the member in every tracked source that stops compiling under D-3, and lists them in its commit message. Units and constructors also become usable in a default function body, which fails today even inside one module.
- **κ. Constraint definitions: arguments in the caller, predicates and defaults in the definition.** Contract C-R6 for constraint definitions, C-E9. Files: `crates/reify-compiler/src/scope.rs`, `expr.rs`, `entity.rs`, `geometry_query_hoist.rs`, `compile_builder/defs_phase.rs`, `types.rs`. Size L. Prerequisites: θ, β, δ, ι. Signal: K-01 to K-09 pass; K-10 is rejected at the definition (or stays a control, per D-3a). The task's diff fixes every tracked source that stops compiling, and lists them.
- **λ. Alias bodies resolve in the alias's module; a `pub` alias may name a private type** (supersedes #10974). Contract C-E10, D-4. Files: `crates/reify-compiler/src/types.rs`, `type_resolution.rs`, `compile_builder/aliases_phase.rs`; `docs/prds/v0_6/cross-module-parametric-alias-propagation.md` (the supersession note). Size M. Prerequisites: ζ, δ, #9364. Signal: A-01 to A-08 and A-10 pass; A-09, A-11, A-12 still pass.
- **μ. `@test_eval` arguments are compiled where they are written.** Contract C-E11. Files: `crates/reify-compiler/src/annotations/materialize.rs`, `entity.rs`, `types.rs`. Size M. Prerequisites: θ, β, ι. Signal: N-01 and N-02 print `H.f = Foo { dummy: 0 }` with exit 0; F-12 still passes.
- **ν. The new core's module context is the module environment** (adopts #11206). Contract C-E13, and the one conversion from `DefRef` to the new core's `DefinitionName`; removes the per-module re-derivation of callees and the refusal of two same-named reached functions. Files: `crates/reify-eval-source/src/module_context.rs`, `definition_scope.rs`, `local_scope.rs`, `member_table.rs`, `unit_content.rs`, `reached_functions.rs`. Size M. Prerequisites: θ, β, ι. Signal: no CLI surface uses the new engine before task #10551, so the signal is entries in the new core's corpus (`crates/reify-eval-instances/tests/corpus/`, run in the merge gate) for the shapes of D-06, D-11, D-19 and F-02, passing by path; any existing corpus entry that pinned the old binding is updated in the same diff and listed.

**Phase 3: closing**

- **ξ. An importer sees only an import's `pub` surface, for every kind** (adopts #10456). Contract C-V1 to C-V3. Files: `crates/reify-compiler/src/compile_builder/module_env.rs`, `name_env.rs`, `type_resolution.rs`, `compile_builder/enums_phase.rs`; `crates/reify-core/src/diagnostics.rs`; the #5525 pins whose text changes. Size M. Prerequisites: ι, κ, λ, μ, δ, β. Signal: P-01 to P-05 are rejected with exit 1 and a message that says the name is private and to which module; F-10 and every other cell keep passing. The prerequisites are the point: every site that compiles a library's text in a consumer is switched before the consumer's own view narrows.
- **ο. The old engine refuses a sub-component it would bind wrongly.** Contract C-L1. Files: `crates/reify-eval/src/def_env.rs`; `crates/reify-core/src/diagnostics.rs`; `crates/reify-compiler/src/compile_builder/entities_phase.rs` (the template expression enumerator becomes shared); `gui/src-tauri/src/engine.rs`. Size M. Prerequisites: β, ζ, δ. Signal: `reify check` and `reify eval` on S-01 and S-05 exit 1 with the Error of C-L1; S-04 still passes.
- **π. Two ratchets.** Invariants I2, I3 and the allow-list of C-E6. New `tests/infra` member in Python with its `.sh` wrapper and its row in `tests/infra/run-all-classification.manifest` in the same diff; hermetic fixtures that flag and clear. Size M. Prerequisites: ξ. Signal: the member runs in the gate; a fixture type with a raw `reify_ast::Expr` field outside `Foreign<_>` fails it, and so does a fixture file that calls `name_env::bind` outside the two allowed files. It checks constructs, not prose.
- **ρ. Documentation.** The four deliverables of the overlay's docs-truth gate. (1) Spec, `docs/reify-language-spec.md`: a subsection of §7 stating the rule and what an importer can do with a private type; §4.2 stating what a trait default may use; the `==` rule for enums. (2) Chunks under `crates/reify-mcp/src/tools/chunks/`: `syntax.md` (the module section), `functions.md`, `traits.md`, `constraints.md`, `enums.md`, each verified against a compiling smoke `.ri`. (3) A worked multi-file example under `examples/best_practices/` (a library with a private helper, a private unit and a trait default, and an importer) with its `INDEX.md` line; the example is also a cell in α's harness, so its values are checked by `reify eval`. (4) `.claude/skills/reify-design/SKILL.md`: the index line, and the line that says `eval` and `build` are single-file, corrected. Size M. Prerequisites: ι, κ, λ, μ, ξ, ο. Signal: the example compiles in the examples smoke test and its cell passes; an author who asks "can a library keep a helper private" finds the answer from the module chunk.
- **ω. Close.** The terminal status stamp on this PRD and its capability manifest, with the landed task ids. Prerequisites: every other task. Signal: the committed header.

**Order that matters.**

- Nothing narrows what an importer's compile sees (ξ) until every consumer-compiled site resolves under the defining module (ι, κ, λ, μ) and identity is in place (β, δ).
- β does not wait for the environment: it fixes the compiled-code half on its own.
- ι and κ depend on β, because a call in a default or a predicate needs both mechanisms, and on δ, because a member walk in consumer-compiled text has to find its structure by identity.
- λ waits for #9364 (D-14), and ξ, π, ρ and ω wait for λ.
- Chains through shared files: β → ε → ζ (`functions.rs`, `types.rs`, `program.rs`); δ → ι → κ → λ and ι → μ (`types.rs`). Other pairs that share a file are serialised by the file lock; their designs do not depend on each other.

**Companion corrections at decompose** are the last column of section 6. The decompose session also files, through the curator and outside this batch, the defects found beside the class: a generic structure with a `param` of its type parameter panics at evaluation with an explicit type argument; a module's own unit is unknown inside its own function bodies; a constraint-definition application inside a trait lowers as a function call.

## 9. Out of scope

- Evaluation-side changes to the old engine beyond C-I8, C-I9 and C-L1. Geometry re-realisation by structure name, instance type names read back from values, and cells S-02 and S-03 wait for the engine switch (#10551).
- Compiling a trait's defaults or a constraint's predicates once in the defining module and instantiating the result (section 2).
- Type parameters on traits, the replacement for type-generic defaults (task #5024's design slot).
- The standard-library shadow lint and the first-wins collision warning keep their behaviour. Once a consumer's definitions can no longer change a library's meaning they guard less than they did; revisiting them is not this PRD's.
- Turning a call to a function that does not exist into an Error (task #5997).
- Qualified references (`<binding>.Name`, and the spec's "full qualified paths always work"): `stdlib-namespace.md` and task #5505.
- A warning when a private type's shape is observable through a `pub` interface. Leo was told the consequence (D-4) and no warning was asked for.
- Purposes. The compiler refuses a purpose application today; their scoping belongs to the new core's purpose work.
- `@test_eval` on the new core, which has no annotation handling yet.

## 10. Open questions (tactical)

1. **How α encodes "Required".** Suggested: per cell, an exit code plus lists of required and forbidden substrings. Decide in α.
2. **Is a library's field definition reachable at evaluation from a consumer?** D-16 is specified at `reify check`, D-24 at `reify eval`. The compiler copies fields into the consumer's bindings today and the evaluator snapshots only the entry's fields. If a field read through a default evaluates to `undef` after ι, ι makes the consumer's compile inline it, or files the gap with an owner and moves D-24 to `check`. Decide in ι.
3. **Members every structure has.** If the language gives every structure a member that no trait declares (the spec's `Rigid` example reads `geometry`), ι treats it as declared by every trait. ι lists what it found.
4. **Wording and codes of the new diagnostics** (`ForeignModuleUnavailable`, `PrivateDefinition`, the sub-component refusal, the enum comparison). Decide in the owning task.
5. **Memoising environments.** The provider builds one environment per module per program. Whether the GUI's recompile-on-edit path needs a cache across compiles is a measurement for ζ.
6. **Hashes.** Whether any golden content-hash test, the persistent cache, or the LSP and GUI caches pin a call hash. β finds out by running them; a changed golden is updated in β's diff.
7. **Exact lookup.** C-I8 assumes every call's function is chosen at compile and that a module cannot declare two functions with the same name and parameter types. β confirms both by running the workspace tests with the overload tiers removed.
8. **A dirty editor buffer whose path is not on disk, beside an existing `<stem>/mod.ri`**, could give two files one path. Not run. ζ's provider reports it as an Error if it can occur.

## 11. Provenance

Seats (2026-12-07/08): six sweep seats (text carriers, tasks, traits, aliases and constraint definitions, the evaluator, the new core), two option-design seats, a critic on the lead's synthesis, three fact seats for this PRD (identity, module environment, seams), a critic on the first draft (5 blockers, 14 majors, 11 missing cells, all folded here) and a verifier on the fold. Their reports are in the evidence folder named in section 1. The catalogue was generated by running all 85 cells; the critic re-ran the first 68 independently.

Read, not run: everything about `task/5525`; the held-line test counts; the sizes; the "Required" column of the catalogue; that β leaves no existing program worse (the critic found one case, cell F-12, which C-I9 now covers).
