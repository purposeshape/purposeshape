use super::*;
use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::enums_phase::bind_resolution_enums;
use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
use crate::compile_builder::names_phase::build_resolution_names;
use crate::compile_builder::pre_pass::collect_decl_refs;
use crate::compile_builder::traits_phase::phase_traits;
use crate::types::ValueCellKind;

use reify_core::{DiagnosticCode, Severity};
use reify_ir::{CompiledExpr, CompiledFunction, Value};

use super::checker::resolve_let_advertised_type;

/// Everything one `check_trait_conformance` call produced for its conformer.
///
/// `injected_cells` and `injected_constraints` are the call's value-cell and
/// constraint out-params. They start empty, so they hold ONLY what conformance
/// injected from trait defaults — never the conformer's own members.
struct ConformanceRun {
    diagnostics: Vec<Diagnostic>,
    injected_cells: Vec<ValueCellDecl>,
    injected_constraints: Vec<CompiledConstraint>,
    assoc_fns: Vec<CompiledAssocFn>,
}

/// Run `check_trait_conformance` for `structure_def` against `traits`.
///
/// The ONE in-test call site of `check_trait_conformance`, so the scaffolding
/// (scope, out-params, registries, the 16-argument call itself) is written once
/// and a future signature change is edited once.
fn conform(
    traits: &[CompiledTrait],
    structure_def: &reify_ast::StructureDef,
    enum_defs: &crate::type_resolution::EnumTable,
    ctors: &crate::type_ctor_table::TypeCtorTable,
    trait_names: &HashSet<String>,
) -> ConformanceRun {
    let entity_ref = EntityDefRef::from(structure_def);
    let trait_registry: HashMap<String, &CompiledTrait> =
        traits.iter().map(|t| (t.name.clone(), t)).collect();
    let functions: &[CompiledFunction] = &[];
    // The conformer's scope reads the fixture's enums and functions over its env,
    // as `compile_entity`'s does.
    let unbound = CompilationScope::unbound(&structure_def.name);
    let tables = unbound.tables_overlay(enum_defs, functions);
    let mut scope = unbound.with_tables(&tables);
    let mut value_cells: Vec<ValueCellDecl> = vec![];
    let mut constraints: Vec<CompiledConstraint> = vec![];
    let mut constraint_index = 0u32;
    let alias_registry = crate::type_resolution::TypeAliasRegistry::new();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let mut assoc_fns: Vec<CompiledAssocFn> = vec![];
    let mut assoc_types: Vec<CompiledAssocType> = vec![];
    let module = reify_core::ModulePath::single("test");
    let tier_env = ModuleEnv::of(OwnDefinitions::none(&module), &[]);

    check_trait_conformance(
        &entity_ref,
        &trait_registry,
        &HashMap::new(),
        &crate::type_resolution::ResolutionCtx::module(
            &alias_registry,
            ctors,
            trait_names,
            &crate::type_resolution::EnumShadow::default(),
        ),
        &mut scope,
        &mut value_cells,
        &mut constraints,
        &mut constraint_index,
        enum_defs,
        crate::call_table::CallTable::complete(functions),
        &reify_core::ModulePath::single("test"),
        // task 4497: empty table — these conformance unit tests exercise
        // trait-default behavior, not ambient injection.
        &AmbientDefaults::default(),
        // task 4639: file scope (no enclosing purpose) for unit tests.
        None,
        &ObligationProvenance::new(&[], tier_env.tier_templates()),
        &mut diagnostics,
        &mut assoc_fns,
        &mut assoc_types,
    );

    ConformanceRun {
        diagnostics,
        injected_cells: value_cells,
        injected_constraints: constraints,
        assoc_fns,
    }
}

/// Parse `source`, run the front of a full compile through `phase_traits`, and run
/// `check_trait_conformance` for its one conformer.
///
/// The phases are production's own, called in the order a full compile runs them:
/// `collect_decl_refs`, `build_resolution_names`, `bind_resolution_enums`,
/// `phase_traits`. So the fixture's enums arrive with their declared variants and type
/// parameters, its names resolve as they do in a real compile, and its traits compile
/// exactly as production compiles them. Variant payload fields stay unresolved
/// (`resolve_enum_variant_payloads` is not run), so keep fixtures to unit variants. The
/// world is otherwise one module with no prelude: only builtin types such as `Real`
/// and `Bool` and the fixture's own declarations resolve.
///
/// The conformer is the single `structure def` that declares trait bounds;
/// `source` must contain exactly one. Diagnostics from compiling the traits come
/// first, then those from conformance — the same two emitters a full compile
/// runs, without the duplicates `entity.rs` re-emits, so exact diagnostic counts
/// stay meaningful.
///
/// Fixture conventions:
/// - Trait bounds are `+`-separated (`structure def S : A + B {}`); the comma
///   form is a parse error.
/// - A trait sub requirement carries parens (`sub mount = Hole()`); without them
///   the member is silently dropped from the trait body.
fn conform_source(source: &str) -> ConformanceRun {
    conform_source_editing_ast(source, |_| {})
}

/// [`conform_source`] for a fixture whose every `constraint`, in the traits and in
/// the conformer alike, carries `label`.
///
/// The grammar has no constraint-label syntax yet, so the fixture is written
/// unlabeled and the label is set on the parsed AST before the traits compile.
fn conform_source_with_labeled_constraints(source: &str, label: &str) -> ConformanceRun {
    conform_source_editing_ast(source, |parsed| {
        for declaration in &mut parsed.declarations {
            let members = match declaration {
                reify_ast::Declaration::Trait(trait_decl) => &mut trait_decl.members,
                reify_ast::Declaration::Structure(structure) => &mut structure.members,
                _ => continue,
            };
            for member in members {
                if let reify_ast::MemberDecl::Constraint(constraint) = member {
                    constraint.label = Some(label.to_string());
                }
            }
        }
    })
}

/// [`conform_source`] with `edit_ast` applied to the parsed module before its
/// declarations are scanned: for fixtures the grammar cannot spell.
fn conform_source_editing_ast(
    source: &str,
    edit_ast: impl FnOnce(&mut reify_ast::ParsedModule),
) -> ConformanceRun {
    let mut parsed =
        reify_syntax::parse(source, reify_core::ModulePath::single("conformance_test"));
    assert!(
        parsed.errors.is_empty(),
        "parse errors in conformance fixture: {:?}\n{source}",
        parsed.errors
    );
    edit_ast(&mut parsed);

    let mut ctx = CompilationCtx::for_module(parsed.path.clone());
    let decl_refs = collect_decl_refs(&mut ctx, &parsed);
    assert!(
        ctx.diagnostics.is_empty(),
        "declaration errors in conformance fixture: {:?}\n{source}",
        ctx.diagnostics
    );
    build_resolution_names(&mut ctx, &[], &decl_refs);
    bind_resolution_enums(&mut ctx, &[]);
    let envs = crate::compile_builder::module_env::ModuleEnvs::of_graph([]);
    let trait_names = phase_traits(&mut ctx, &[], &envs, &decl_refs.trait_refs);

    let mut conformers = parsed
        .declarations
        .iter()
        .filter_map(|d| match d {
            reify_ast::Declaration::Structure(s) => Some(s),
            _ => None,
        })
        .filter(|s| !s.trait_bounds.is_empty());
    let conformer = conformers
        .next()
        .expect("conformance fixture must declare a structure with trait bounds");
    assert!(
        conformers.next().is_none(),
        "conformance fixture must declare exactly one structure with trait bounds:\n{source}"
    );

    let mut run = conform(
        &ctx.trait_defs,
        conformer,
        &ctx.resolution_enums,
        &ctx.resolution_ctors,
        &trait_names,
    );
    run.diagnostics.splice(0..0, ctx.diagnostics);
    run
}

/// The cells conformance injected for `member`, in injection order.
fn injected_named<'a>(run: &'a ConformanceRun, member: &str) -> Vec<&'a ValueCellDecl> {
    run.injected_cells
        .iter()
        .filter(|cell| cell.id.member == member)
        .collect()
}

/// The one diagnostic `run` emitted; fails if it emitted any other number.
fn sole_diagnostic(run: &ConformanceRun) -> &Diagnostic {
    assert_eq!(
        run.diagnostics.len(),
        1,
        "expected exactly one diagnostic; got: {:?}",
        run.diagnostics
    );
    &run.diagnostics[0]
}

/// Assert that `run` emitted exactly one diagnostic, carrying `code`, whose message
/// contains every one of `fragments`.
fn assert_sole_diagnostic(run: &ConformanceRun, code: DiagnosticCode, fragments: &[&str]) {
    let diagnostic = sole_diagnostic(run);
    assert_eq!(
        diagnostic.code,
        Some(code),
        "wrong diagnostic code for: {}",
        diagnostic.message
    );
    for fragment in fragments {
        assert!(
            diagnostic.message.contains(fragment),
            "message should contain {fragment:?}; got: {}",
            diagnostic.message
        );
    }
}

// --- B10: how same-name trait defaults collide (PRD
// docs/prds/v0_6/compiler-declaration-passes.md §6) ---
//
// Characterization pins. Each fixes the two sets a restructure of the
// conformance phases must reproduce: the ADVERTISED set (which defaults can
// satisfy a `param` requirement) and the INJECTED set (the cells conformance
// adds to the conformer).
//
// Only Param-keyed advertisements are pinned. A Let-keyed one is read solely by a
// `let` requirement (a trait `let` with no value), which the parser cannot express,
// so it is unobservable from source and a restructure need not reproduce it.

/// Pass 1, annotated-`let` loser: `A`'s `param x` claims the scope slot first, so
/// `B`'s annotated `let x` is not injected, and the Param default is what satisfies
/// `C`'s `param x` requirement.
#[test]
fn annotated_trait_let_losing_to_same_name_param_is_not_injected() {
    let run = conform_source(
        r"
            trait A { param x : Real = 1.0 }
            trait B { let x : Real = 2.0 }
            trait C { param x : Real }
            structure def S : A + B + C {}
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "C's `param x` must be satisfied by A's Param default; got: {:?}",
        run.diagnostics
    );
    let injected = injected_named(&run, "x");
    assert_eq!(
        injected.len(),
        1,
        "exactly one cell named `x` must be injected; got: {:?}",
        run.injected_cells
    );
    assert_eq!(injected[0].kind, ValueCellKind::Param);
    assert_eq!(injected[0].cell_type, Type::dimensionless_scalar());
    assert!(
        run.injected_constraints.is_empty(),
        "no trait declares a constraint; got: {:?}",
        run.injected_constraints
    );
}

/// Pass 1, `param` loser: `B`'s annotated `let x` is bound before `A`'s `param x`,
/// so the Let wins the slot. The Param is then neither injected nor advertised,
/// which leaves `C`'s `param x` requirement unsatisfied.
#[test]
fn param_losing_to_same_name_annotated_trait_let_is_neither_injected_nor_advertised() {
    let run = conform_source(
        r"
            trait A { param x : Real = 1.0 }
            trait B { let x : Real = 2.0 }
            trait C { param x : Real }
            structure def S : B + A + C {}
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::MissingRequiredMember, &["'x'"]);
    let injected = injected_named(&run, "x");
    assert_eq!(
        injected.len(),
        1,
        "exactly one cell named `x` must be injected; got: {:?}",
        run.injected_cells
    );
    assert_eq!(injected[0].kind, ValueCellKind::Let);
    assert!(
        run.injected_constraints.is_empty(),
        "no trait declares a constraint; got: {:?}",
        run.injected_constraints
    );

    let control = conform_source(
        r"
            trait A { param x : Real = 1.0 }
            trait C { param x : Real }
            structure def S : A + C {}
            ",
    );
    assert!(
        control.diagnostics.is_empty(),
        "without the Let trait, A's default alone must satisfy C; got: {:?}",
        control.diagnostics
    );
}

/// Pass 2, unannotated-`let` loser whose slot was claimed in Pass 1: `A`'s
/// `param x` owns the scope slot, so `B`'s unannotated `let x` is dropped without
/// being injected, and without being reported as phase drift. Bound order must not
/// matter, because Pass 1 runs over every default before Pass 2 does. The Bool `let`
/// makes a wrongly injected Let visibly distinct from the Real `param`.
#[test]
fn unannotated_trait_let_losing_to_same_name_param_is_not_injected() {
    let traits = r"
            trait A { param x : Real = 1.0 }
            trait B { let x = true }
        ";
    for bounds in ["A + B", "B + A"] {
        let run = conform_source(&format!("{traits} structure def S : {bounds} {{}}"));

        assert!(
            run.diagnostics.is_empty(),
            "`S : {bounds}`: expected no diagnostics; got: {:?}",
            run.diagnostics
        );
        let injected = injected_named(&run, "x");
        assert_eq!(
            injected.len(),
            1,
            "`S : {bounds}`: exactly one cell named `x` must be injected; got: {:?}",
            run.injected_cells
        );
        assert_eq!(injected[0].kind, ValueCellKind::Param, "`S : {bounds}`");
    }
}

/// Pass 2, unannotated-`let` loser whose name the conformer itself declares: `S`'s
/// own `param x` overrides `B`'s unannotated `let x`, so conformance injects nothing
/// for it. The `param` uses Bool, the let's inferred type, so the conformer-collision
/// rule has nothing to object to.
#[test]
fn structure_member_overriding_unannotated_trait_let_injects_nothing() {
    let run = conform_source(
        r"
            trait B { let x = true }
            structure def S : B { param x : Bool = true }
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    assert!(
        injected_named(&run, "x").is_empty(),
        "the conformer's own `x` must win; got injected: {:?}",
        run.injected_cells
    );
}

/// Pins a known defect, #9410: a trait default the conformer overrides is still
/// advertised, so `A`'s `param x` default falsely satisfies `C`'s `param x` requirement
/// although `S`'s own `let x` replaces it and `S` has no `param x`. The fix flips the
/// first assertion to the missing-member diagnostic of the control without `A`,
/// `let_member_does_not_satisfy_param_requirement`.
#[test]
fn overridden_trait_param_default_falsely_satisfies_param_requirement() {
    let run = conform_source(
        r"
            trait A { param x : Real = 1.0 }
            trait C { param x : Real }
            structure def S : A + C { let x : Real = 2.0 }
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "current behaviour (#9410): A's overridden default still satisfies C's \
         `param x`, so nothing is reported; got: {:?}",
        run.diagnostics
    );
    assert!(
        injected_named(&run, "x").is_empty(),
        "the conformer declares `x`, so nothing is injected for it; got: {:?}",
        run.injected_cells
    );
}

/// Pass 2, compile error: `let a = b` fails on the unresolved `b`. The root cause is
/// reported exactly once and `a` is not injected. `a` is also poisoned in scope, so
/// the dependent `let c = a` compiles silently against the poison instead of
/// cascading into a second "unresolved name" — which is how `c` still gets injected.
#[test]
fn trait_let_with_compile_error_reports_root_cause_once_and_is_not_injected() {
    let run = conform_source(
        r"
            trait T {
                let a = b
                let c = a
            }
            structure def S : T {}
            ",
    );

    let errors: Vec<_> = run
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(
        errors.len(),
        1,
        "expected only the root-cause error, with no cascade for `c`; got: {:?}",
        run.diagnostics
    );
    assert_eq!(errors[0].code, Some(DiagnosticCode::UnresolvedName));
    assert!(
        errors[0].message.contains("unresolved name: b"),
        "the root cause is the unresolved `b`; got: {}",
        errors[0].message
    );
    assert!(
        injected_named(&run, "a").is_empty(),
        "`a` failed to compile and must not be injected; got: {:?}",
        run.injected_cells
    );
    let injected_c = injected_named(&run, "c");
    assert_eq!(
        injected_c.len(),
        1,
        "`c` compiles against the poisoned `a` and is injected once; got: {:?}",
        run.injected_cells
    );
    assert_eq!(injected_c[0].kind, ValueCellKind::Let);
}

// --- Requirement checks and member annotations: what a conformer must provide,
// and how its own annotations resolve (inline `.ri` through `conform_source`;
// each asserts the EXACT diagnostic count, which the narrow harness keeps
// meaningful) ---

/// A `param` requirement that neither the structure nor any trait default provides
/// is reported as a missing member.
#[test]
fn param_requirement_without_member_or_default_reports_missing_member() {
    let run = conform_source(
        r"
            trait T { param w : Real }
            structure def S : T {}
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::MissingRequiredMember, &["'w'"]);
}

/// A `let` member is a computed slot, not a settable one, so it cannot satisfy a
/// `param` requirement. The diagnostic names the `param` slot the structure must
/// provide; the properly provided `width` produces nothing.
#[test]
fn let_member_does_not_satisfy_param_requirement() {
    let run = conform_source(
        r"
            trait T {
                param width : Real
                param length : Real
            }
            structure def S : T {
                param width : Real
                let length : Real = 2.0
            }
            ",
    );

    assert_sole_diagnostic(
        &run,
        DiagnosticCode::MissingRequiredMember,
        &["'length'", "`param` slot"],
    );
}

/// A structure member whose type does not convert to the required type is a type
/// mismatch, however the trait chain's defaults look.
#[test]
fn param_member_of_wrong_type_reports_type_mismatch() {
    let run = conform_source(
        r"
            trait T { param w : Real }
            structure def S : T { param w : Bool }
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::TypeMismatchForTraitMember, &["'w'"]);
}

/// With no member of its own, a `param` requirement can still be met by another
/// trait's default — but only when that default's type fits. A Bool default does
/// not satisfy a Real requirement.
#[test]
fn param_requirement_met_only_by_wrong_typed_default_reports_mismatch() {
    let run = conform_source(
        r"
            trait A { param w : Real }
            trait B { param w : Bool = true }
            structure def S : A + B {}
            ",
    );

    assert_sole_diagnostic(
        &run,
        DiagnosticCode::TypeMismatchForTraitMember,
        &["available default", "'w'"],
    );
}

/// A `sub` requirement the structure does not declare is reported by name.
#[test]
fn missing_required_sub_component_is_reported() {
    let run = conform_source(
        r"
            structure def Hole {}
            trait T { sub mount = Hole() }
            structure def S : T {}
            ",
    );

    assert_sole_diagnostic(
        &run,
        DiagnosticCode::MissingRequiredSubComponent,
        &["'mount'"],
    );
}

/// An enum-typed `param` requirement is satisfied by a structure `param` of the same
/// enum type: the member's annotation resolves through the enum table.
#[test]
fn enum_typed_param_requirement_is_satisfied_by_enum_typed_member() {
    let run = conform_source(
        r"
            enum Polarity { In, Out }
            trait T { param dir : Polarity }
            structure def S : T { param dir : Polarity }
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
}

/// A conformer `param` that gives a non-generic enum type arguments
/// (`Polarity<Real>`) is a user-facing error, reported once: the one coded
/// enum arity error of the type-argument binder (task 9358 α₁). It is a
/// diagnostic rather than a `debug_assert!`, so release builds surface it too.
#[test]
fn enum_with_type_args_emits_error_diagnostic() {
    let run = conform_source(
        r"
            enum Polarity { In, Out }
            trait T {}
            structure def S : T { param dir : Polarity<Real> }
            ",
    );

    let diagnostic = sole_diagnostic(&run);
    assert_eq!(diagnostic.code, Some(DiagnosticCode::TypeArgArity));
    assert_eq!(
        diagnostic.message,
        "E_TYPE_ARG_ARITY: enum 'Polarity' expects 0 type argument(s), got 1"
    );
}

/// An unknown type name given type arguments (`NotAnEnum<Real>`) is one unresolved
/// type, even with an enum declared. It neither resolves silently nor draws the
/// enum arity error, which needs the name to be a declared enum.
#[test]
fn unknown_named_type_with_type_args_produces_unresolved_diagnostic() {
    let run = conform_source(
        r"
            enum Polarity { In, Out }
            trait T {}
            structure def S : T { param p : NotAnEnum<Real> }
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::UnresolvedType, &["NotAnEnum"]);
}

// --- Default injection: what conformance adds to the conformer ---

/// A trait's `param` default and its unlabeled constraint, which the conformer does
/// not override, are both injected: one Param cell carrying the default expression,
/// and one constraint compiled against that cell.
#[test]
fn non_overridden_param_default_and_constraint_are_injected() {
    let run = conform_source(
        r"
            trait T {
                param x : Real = 1.0
                constraint x > 0.0
            }
            structure def S : T {}
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    assert_eq!(
        run.injected_cells.len(),
        1,
        "expected exactly the `x` cell; got: {:?}",
        run.injected_cells
    );
    let x = &run.injected_cells[0];
    assert_eq!(x.id.member, "x");
    assert_eq!(x.kind, ValueCellKind::Param);
    assert_eq!(x.cell_type, Type::dimensionless_scalar());
    assert!(
        x.default_expr.is_some(),
        "the trait's default expression must travel with the injected cell"
    );
    assert_eq!(
        run.injected_constraints.len(),
        1,
        "the unlabeled constraint default must be injected; got: {:?}",
        run.injected_constraints
    );
}

/// A conformer constraint with the same label as a trait's constraint default
/// replaces it: the trait's is not injected. The control is
/// [`labeled_trait_constraint_default_is_injected_when_the_conformer_lacks_that_label`].
#[test]
fn conformer_constraint_with_the_trait_constraints_label_suppresses_the_default() {
    let run = conform_source_with_labeled_constraints(
        r"
            trait T {
                param x : Real = 1.0
                constraint x > 0.0
            }
            structure def S : T { constraint x > 1.0 }
            ",
        "pos",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    assert!(
        run.injected_constraints.is_empty(),
        "the conformer's own `pos` constraint must stand in for the trait's; got: {:?}",
        run.injected_constraints
    );
}

/// A trait's labeled constraint default is injected, label intact, when the
/// conformer declares no constraint with that label.
#[test]
fn labeled_trait_constraint_default_is_injected_when_the_conformer_lacks_that_label() {
    let run = conform_source_with_labeled_constraints(
        r"
            trait T {
                param x : Real = 1.0
                constraint x > 0.0
            }
            structure def S : T {}
            ",
        "pos",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    assert_eq!(
        run.injected_constraints.len(),
        1,
        "the labeled constraint default must be injected; got: {:?}",
        run.injected_constraints
    );
    assert_eq!(run.injected_constraints[0].label.as_deref(), Some("pos"));
}

/// A trait `param` whose default names an enum variant is injected as an enum-typed
/// Param cell: the fixture's declared variants reach the compile of the default.
#[test]
fn enum_variant_param_default_is_injected_as_enum_typed_param() {
    let run = conform_source(
        r"
            enum Polarity { In, Out }
            trait T { param dir : Polarity = Polarity.In }
            structure def S : T {}
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    let dir = injected_named(&run, "dir");
    assert_eq!(dir.len(), 1, "got: {:?}", run.injected_cells);
    assert_eq!(dir[0].kind, ValueCellKind::Param);
    assert_eq!(
        dir[0].cell_type,
        reify_test_support::enum_type_in("conformance_test", "Polarity")
    );
    assert!(
        dir[0].default_expr.is_some(),
        "the variant default must travel with the injected cell"
    );
}

/// An unannotated trait `let` is compiled against every annotated default, wherever
/// it is declared: `positive` reads `w` before `w` is declared, and still resolves.
/// Its injected cell carries the type inferred from the expression (Bool), not the
/// dimensionless-scalar fallback.
#[test]
fn unannotated_trait_let_sees_annotated_defaults_and_is_injected_with_inferred_type() {
    let run = conform_source(
        r"
            trait T {
                let positive = w > 0.0
                param w : Real = 1.0
            }
            structure def S : T {}
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    let w = injected_named(&run, "w");
    assert_eq!(w.len(), 1, "got: {:?}", run.injected_cells);
    assert_eq!(w[0].kind, ValueCellKind::Param);
    assert_eq!(w[0].cell_type, Type::dimensionless_scalar());
    let positive = injected_named(&run, "positive");
    assert_eq!(positive.len(), 1, "got: {:?}", run.injected_cells);
    assert_eq!(positive[0].kind, ValueCellKind::Let);
    assert_eq!(
        positive[0].cell_type,
        Type::Bool,
        "the injected let's type is inferred from `w > 0.0`"
    );
}

/// An unannotated trait `let` whose expression compiles with only a warning is
/// still a success: the warning is reported, the cell is injected, and its type is
/// the one the warning says it defaulted to. An empty list literal warns "cannot
/// infer element type ... defaulting to Real".
#[test]
fn unannotated_trait_let_with_warning_only_compile_is_injected() {
    let run = conform_source(
        r"
            trait T { let xs = [] }
            structure def S : T {}
            ",
    );

    assert!(
        run.diagnostics
            .iter()
            .all(|d| d.severity != Severity::Error),
        "a warning-only compile must not be treated as a failure; got: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Warning),
        "the empty list literal must still warn; got: {:?}",
        run.diagnostics
    );
    let xs = injected_named(&run, "xs");
    assert_eq!(xs.len(), 1, "got: {:?}", run.injected_cells);
    assert_eq!(xs[0].kind, ValueCellKind::Let);
    assert_eq!(
        xs[0].cell_type,
        Type::List(Box::new(Type::dimensionless_scalar()))
    );
}

/// The one cell conformance injected for `member`, asserted to be of `kind`, to carry
/// an `Option` type, and to carry a default whose type is that same declared type:
/// a `none` default takes the declared `Option<T>` of the member it initialises.
fn assert_injected_none_default_takes_declared_type(
    run: &ConformanceRun,
    member: &str,
    kind: ValueCellKind,
) {
    let cells = injected_named(run, member);
    assert_eq!(cells.len(), 1, "got: {:?}", run.injected_cells);
    let cell = cells[0];
    assert_eq!(cell.kind, kind);
    assert!(
        matches!(cell.cell_type, Type::Option(_)),
        "the injected cell keeps its declared Option type; got: {:?}",
        cell.cell_type
    );
    let default_expr = cell
        .default_expr
        .as_ref()
        .expect("the trait's `none` default must travel with the injected cell");
    assert_eq!(
        default_expr.result_type, cell.cell_type,
        "`none` must take the member's declared Option type, not Option<Real>"
    );
}

/// An annotated trait `let` whose value is `none` is injected with the `none` typed
/// by the annotation, so the annotation check has nothing to report. Without the
/// retype, `none` compiles as `Option<Real>` and the check reports a false
/// `type mismatch for trait let`.
#[test]
fn trait_let_none_default_takes_its_annotated_option_type() {
    let run = conform_source(
        r"
            trait T { let m : Option<Length> = none }
            structure def S : T {}
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    assert_injected_none_default_takes_declared_type(&run, "m", ValueCellKind::Let);
}

/// A trait `param` whose default is `none` is injected with the `none` typed by the
/// param's declared type, as the same member written on the structure would be.
#[test]
fn trait_param_none_default_takes_its_declared_option_type() {
    let run = conform_source(
        r"
            trait T { param m : Option<Length> = none }
            structure def S : T {}
            ",
    );

    assert!(
        run.diagnostics.is_empty(),
        "expected no diagnostics; got: {:?}",
        run.diagnostics
    );
    assert_injected_none_default_takes_declared_type(&run, "m", ValueCellKind::Param);
}

// --- assoc fns (task 3939 δ): requirement matching and the dispatch table ---

/// A required associated function that the conforming structure does not
/// provide must surface an `E_TRAIT_FN_NOT_SATISFIED`
/// (`DiagnosticCode::TraitFnNotSatisfied`) diagnostic naming the declaring
/// trait and the missing fn.
#[test]
fn required_assoc_fn_not_provided_emits_trait_fn_not_satisfied() {
    let run = conform_source(
        r"
            trait Shape { fn req(self) -> Real }
            structure def S : Shape {}
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::TraitFnNotSatisfied, &["Shape", "req"]);
}

/// A provided assoc fn whose RETURN TYPE differs from the trait requirement
/// must surface `TraitFnSignatureMismatch` (§8.8 same-name-different-type)
/// and must NOT also surface `TraitFnNotSatisfied` — the fn IS present, it
/// is just mis-typed.
#[test]
fn provided_assoc_fn_with_wrong_return_type_emits_signature_mismatch() {
    let run = conform_source(
        r"
            trait Shape { fn area(self) -> Real }
            structure def S : Shape { fn area(self) -> Length { 5mm } }
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::TraitFnSignatureMismatch, &["area"]);
}

/// A provided assoc fn with the wrong ARITY (an extra non-self param) is also
/// a signature mismatch. Same assertions as the return-type case.
#[test]
fn provided_assoc_fn_with_wrong_arity_emits_signature_mismatch() {
    let run = conform_source(
        r"
            trait Shape { fn area(self) -> Real }
            structure def S : Shape { fn area(self, extra : Real) -> Real { 0.0 } }
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::TraitFnSignatureMismatch, &["area"]);
}

/// A trait's default-providing assoc fn is injected into the conformer's
/// assoc-fn table when the structure does NOT override it —
/// `is_override == false`, keyed by `(trait, fn)`.
#[test]
fn default_assoc_fn_injected_into_table_when_not_overridden() {
    let run = conform_source(
        r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape {}
            ",
    );

    // A default-providing fn imposes no requirement, so conformance is clean.
    assert!(
        run.diagnostics.is_empty(),
        "a default-providing assoc fn should conform cleanly; got: {:?}",
        run.diagnostics
    );
    assert_eq!(
        run.assoc_fns.len(),
        1,
        "expected exactly one injected assoc-fn table entry; got: {:?}",
        run.assoc_fns
    );
    let entry = &run.assoc_fns[0];
    assert_eq!(
        entry.trait_name, "Shape",
        "entry should be keyed by the declaring trait"
    );
    assert_eq!(
        entry.fn_name, "area",
        "entry should be keyed by the fn name"
    );
    assert!(
        !entry.is_override,
        "a non-overridden default must have is_override == false; got: {:?}",
        entry
    );
    assert_eq!(entry.function.name, "area");
    assert_eq!(
        entry.function.return_type,
        Type::dimensionless_scalar(),
        "the injected default's compiled return type should be Real"
    );
}

/// When the structure overrides a trait's default-providing assoc fn, the
/// table entry is the OVERRIDE (`is_override == true`) and its compiled
/// `function.content_hash` differs from the injected-default's (distinct
/// body ⇒ distinct hash).
#[test]
fn override_assoc_fn_beats_default_in_table() {
    // Reference run: no override → the injected default body (1.0).
    let default_run = conform_source(
        r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape {}
            ",
    );
    assert_eq!(
        default_run.assoc_fns.len(),
        1,
        "default run should populate one entry"
    );
    assert!(!default_run.assoc_fns[0].is_override);

    // Override run: structure provides `fn area(self) -> Real { 2.0 }`.
    let override_run = conform_source(
        r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape { fn area(self) -> Real { 2.0 } }
            ",
    );
    assert_eq!(
        override_run.assoc_fns.len(),
        1,
        "override run should populate one entry"
    );
    let entry = &override_run.assoc_fns[0];
    assert_eq!(entry.trait_name, "Shape");
    assert_eq!(entry.fn_name, "area");
    assert!(
        entry.is_override,
        "a structure-provided body must set is_override == true; got: {:?}",
        entry
    );

    // override-beats-default: distinct body (2.0 vs 1.0) ⇒ distinct hash.
    assert_ne!(
        entry.function.content_hash, default_run.assoc_fns[0].function.content_hash,
        "the override body (2.0) must compile to a different content hash than \
         the injected default body (1.0)"
    );
}

/// An override of a default-providing assoc fn with a mismatched signature
/// emits `TraitFnSignatureMismatch` and stays out of the dispatch table.
#[test]
fn override_of_default_assoc_fn_with_wrong_signature_emits_mismatch_and_skips_table() {
    let run = conform_source(
        r"
            trait Shape { fn area(self) -> Real { 1.0 } }
            structure def S : Shape { fn area(self) -> Length { 5mm } }
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::TraitFnSignatureMismatch, &["area"]);
    assert!(
        run.assoc_fns.is_empty(),
        "a signature-mismatched default override must be kept out of the \
         assoc-fn table; got: {:?}",
        run.assoc_fns
    );
}

/// A required-fn override with an unresolvable return annotation reports only
/// the `UnresolvedType` root cause — no `TraitFnNotSatisfied` and no cascaded
/// `TraitFnSignatureMismatch` — and stays out of the dispatch table.
#[test]
fn required_assoc_fn_override_with_unresolved_annotation_yields_single_diagnostic() {
    let run = conform_source(
        r"
            trait Shape { fn area(self) -> Real }
            structure def S : Shape { fn area(self) -> Nonexistent { 0.0 } }
            ",
    );

    assert_sole_diagnostic(&run, DiagnosticCode::UnresolvedType, &["Nonexistent"]);
    assert!(
        run.assoc_fns.is_empty(),
        "an errored / sig-mismatched required override must be kept out of the \
         assoc-fn table; got: {:?}",
        run.assoc_fns
    );
}

// ── unit tests for the resolve_let_advertised_type helper (task 1914) ──

/// Pins the annotation-wins branch of `resolve_let_advertised_type`.
///
/// When a cell_type annotation is present, the helper must return it unchanged
/// regardless of what the inferred expression type is. This matches the behavior
/// at the advertisement site (site 1) where annotated Let defaults bypass the
/// inferred cache entirely.
#[test]
fn resolve_let_advertised_type_prefers_annotation_over_inferred() {
    let inferred = CompiledExpr::literal(Value::Real(0.0), Type::dimensionless_scalar());
    let result = resolve_let_advertised_type(&Some(Type::length()), Some(&inferred));
    assert_eq!(
        result,
        Type::length(),
        "Expected annotation type (Length) to win over inferred type (Real)"
    );
}

/// Pins the inferred-fallback branch of `resolve_let_advertised_type`.
///
/// When there is no cell_type annotation but an inferred CompiledExpr is available,
/// the helper must return the inferred expression's result_type. This is the common
/// path for unannotated let defaults that passed Pass 2 compilation successfully.
/// After task 1914 suggestion #1, this is the only non-defensive path for
/// unannotated lets: a let recorded as `DefaultDisposition::CompileError` never reaches
/// this helper.
#[test]
fn resolve_let_advertised_type_uses_inferred_when_no_annotation() {
    let inferred = CompiledExpr::literal(Value::Real(0.0), Type::dimensionless_scalar());
    let result = resolve_let_advertised_type(&None, Some(&inferred));
    assert_eq!(
        result,
        Type::dimensionless_scalar(),
        "Expected inferred type (Real) when no annotation is present"
    );
}

/// Pins the anti-cascade-poison fallback branch of `resolve_let_advertised_type`.
///
/// When neither a cell_type annotation nor an inferred expression is available,
/// the helper returns `Type::Error` (anti-cascade poison). This arm should not be
/// reached in practice: at the advertisement call site (site 1) it means phase drift,
/// which injection reports. The `Type::Error` fallback is defense in depth for release
/// builds, where that report's `debug_assert!` is a no-op (task 3749, tightening of the
/// 3639 G-allow carve-out).
#[test]
fn resolve_let_advertised_type_falls_back_to_error_when_neither_annotation_nor_inferred() {
    let result = resolve_let_advertised_type(&None, None);
    assert_eq!(
        result,
        Type::Error,
        "Expected Type::Error anti-cascade poison when no annotation and no inferred expression"
    );
}
