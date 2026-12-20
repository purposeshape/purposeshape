//! Builtin type arguments judged against type-parameter bounds (task #7838).
//!
//! A builtin type (`Bool`, `Length`, ...) can never declare conformance to a
//! user trait, so a WRITTEN builtin type argument against a trait bound is a
//! bound violation. The green pins guard the cases that must stay clean: kind
//! bounds (`Dimension`), geometry arguments, generic-fn inference, and
//! arguments that already failed to resolve.

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, Severity, diagnostics::DiagnosticCode};
use reify_test_support::{bootstrap_compile_source, bootstrap_compile_source_with_stdlib};

fn bound_errors(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && d.message.contains("does not satisfy bound"))
        .collect()
}

fn errors(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn label_messages(diagnostic: &Diagnostic) -> Vec<&str> {
    diagnostic
        .labels
        .iter()
        .map(|l| l.message.as_str())
        .collect()
}

fn has_builtin_trait_label(diagnostic: &Diagnostic, bound: &str) -> bool {
    let suffix = format!("cannot satisfy trait bound '{bound}'");
    label_messages(diagnostic)
        .iter()
        .any(|m| m.starts_with("builtin type '") && m.ends_with(&suffix))
}

const SEAL_HOUSING: &str = r#"
    trait Seal { param od : Scalar<Length> }
    structure def Housing<T: Seal> { param n : Real = 1.0 }
"#;

// ── RED: written builtin args against trait bounds ─────────────────

#[test]
fn sub_builtin_bool_arg_violates_trait_bound() {
    let source = format!("{SEAL_HOUSING}\nstructure def Root {{ sub g = Housing<Bool>() }}\n");
    let module = bootstrap_compile_source(&source);
    let errs = bound_errors(&module);
    assert_eq!(
        errs.len(),
        1,
        "expected exactly one bound error, got: {errs:#?}"
    );

    let err = errs[0];
    for needle in ["'Bool'", "'Seal'", "'T'", "'Housing'"] {
        assert!(
            err.message.contains(needle),
            "bound error must name {needle}, got: {}",
            err.message
        );
    }
    assert!(
        label_messages(err).contains(&"builtin type 'Bool' cannot satisfy trait bound 'Seal'"),
        "expected the builtin-type label, got: {:?}",
        label_messages(err)
    );
}

#[test]
fn sub_builtin_scalar_arg_violates_trait_bound() {
    let source = format!("{SEAL_HOUSING}\nstructure def Root {{ sub h = Housing<Length>() }}\n");
    let module = bootstrap_compile_source(&source);
    let errs = bound_errors(&module);
    assert_eq!(
        errs.len(),
        1,
        "expected exactly one bound error, got: {errs:#?}"
    );

    let err = errs[0];
    for needle in ["'Seal'", "'Housing'"] {
        assert!(
            err.message.contains(needle),
            "bound error must name {needle}, got: {}",
            err.message
        );
    }
    assert!(
        has_builtin_trait_label(err, "Seal"),
        "expected a builtin-type label against 'Seal', got: {:?}",
        label_messages(err)
    );
}

#[test]
fn task_fixture_emits_one_bound_error_per_sub() {
    let source = r#"
        trait Seal { param od : Scalar<Length> }
        structure def Housing<T: Seal> { param n : Real = 1.0 }
        structure def Root {
            sub h = Housing<Length>()
            sub g = Housing<Bool>()
        }
    "#;
    let module = bootstrap_compile_source(source);
    let errs = bound_errors(&module);
    assert_eq!(
        errs.len(),
        2,
        "expected one bound error per sub, got: {errs:#?}"
    );
    assert!(
        errs.iter().all(|e| has_builtin_trait_label(e, "Seal")),
        "every bound error must carry the builtin-type label, got: {errs:#?}"
    );
}

#[test]
fn trait_conformance_builtin_arg_violates_trait_bound() {
    let source = r#"
        trait Rigid { param mass : Mass }
        trait Container<T: Rigid> { param count : Int }
        structure def Crate : Container<Bool> { param count : Int = 5 }
    "#;
    let module = bootstrap_compile_source(source);
    let errs = bound_errors(&module);
    assert_eq!(
        errs.len(),
        1,
        "expected exactly one bound error, got: {errs:#?}"
    );

    let err = errs[0];
    for needle in ["'Bool'", "'Rigid'", "'Container'"] {
        assert!(
            err.message.contains(needle),
            "bound error must name {needle}, got: {}",
            err.message
        );
    }
    assert!(
        label_messages(err).contains(&"builtin type 'Bool' cannot satisfy trait bound 'Rigid'"),
        "expected the builtin-type label, got: {:?}",
        label_messages(err)
    );
}

// ── GREEN pins: cases that must stay clean ─────────────────────────

#[test]
fn dim_param_example_still_checks_clean() {
    const DIM_PARAM: &str = include_str!("../../../../examples/generics/dim_param.ri");
    let module = bootstrap_compile_source_with_stdlib(DIM_PARAM);
    let errs = errors(&module);
    assert!(
        errs.is_empty(),
        "examples/generics/dim_param.ri (scale_q, `Q: Dimension`) must compile clean, got: {errs:#?}"
    );
}

/// On the generic-fn path `T` is inferred from the argument's compiled
/// `result_type`, and a geometry constructor's `result_type` is the placeholder
/// `Real`, so a builtin binding there is not evidence of a builtin argument
/// (PRD docs/prds/v0_6/generic-user-functions.md B6: conforming arg → clean).
#[test]
fn fn_path_geometry_arg_to_geometry_trait_bound_stays_clean() {
    let source = r#"
        fn f<T: Solid>(x: T) -> T { x }
        structure def S { let a = f(box(10mm, 10mm, 10mm)) }
    "#;
    let module = bootstrap_compile_source_with_stdlib(source);
    assert!(
        errors(&module).is_empty(),
        "expected a clean compile, got: {:#?}",
        errors(&module)
    );
    let errs = bound_errors(&module);
    assert!(errs.is_empty(), "expected no bound errors, got: {errs:#?}");
}

#[test]
fn written_builtin_arg_against_dimension_kind_bound_stays_clean() {
    let source = r#"
        structure def Box2<T: Dimension> { param x : Real = 1.0 }
        structure def Root { sub b = Box2<Length>() }
    "#;
    let module = bootstrap_compile_source(source);
    let errs = errors(&module);
    assert!(errs.is_empty(), "expected a clean compile, got: {errs:#?}");
}

#[test]
fn written_geometry_arg_against_geometry_trait_stays_clean() {
    let source = r#"
        structure def Holder<T: Geometry> { param n : Real = 1.0 }
        structure def Root { sub h = Holder<Solid>() }
    "#;
    let module = bootstrap_compile_source_with_stdlib(source);
    assert!(
        errors(&module).is_empty(),
        "expected a clean compile, got: {:#?}",
        errors(&module)
    );
    let errs = bound_errors(&module);
    assert!(errs.is_empty(), "expected no bound errors, got: {errs:#?}");
}

#[test]
fn malformed_type_arg_does_not_cascade_into_bound_error() {
    let source = format!("{SEAL_HOUSING}\nstructure def Root {{ sub g = Housing<2>() }}\n");
    let module = bootstrap_compile_source(&source);
    assert!(
        module.diagnostics.iter().any(|d| d
            .message
            .contains("unexpected dimensional expression in type argument")),
        "expected the malformed-type-arg error, got: {:#?}",
        module.diagnostics
    );
    let errs = bound_errors(&module);
    assert!(
        errs.is_empty(),
        "expected no cascading bound error, got: {errs:#?}"
    );
}

// ── Value-cell annotations (coded `TypeArgBound` path) ─────────────

#[test]
fn applied_annotation_builtin_arg_violates_trait_bound() {
    let source = format!("{SEAL_HOUSING}\nstructure def Bad {{ param c : Housing<Bool> }}\n");
    let module = bootstrap_compile_source(&source);
    let coded: Vec<&Diagnostic> = module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeArgBound))
        .collect();
    assert_eq!(
        coded.len(),
        1,
        "expected exactly one TypeArgBound diagnostic, got: {coded:#?}"
    );

    let err = coded[0];
    assert_eq!(err.severity, Severity::Error);
    for needle in ["'Bool'", "'Seal'"] {
        assert!(
            err.message.contains(needle),
            "bound error must name {needle}, got: {}",
            err.message
        );
    }
    assert!(
        label_messages(err).contains(&"builtin type 'Bool' cannot satisfy trait bound 'Seal'"),
        "expected the builtin-type label, got: {:?}",
        label_messages(err)
    );
    assert!(
        !module
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::TypeArgArity)),
        "arity is correct, expected no TypeArgArity diagnostic, got: {:#?}",
        module.diagnostics
    );
}

#[test]
fn applied_annotation_builtin_arg_against_dimension_kind_bound_stays_clean() {
    let source = r#"
        structure def Box2<T: Dimension> { param x : Real = 1.0 }
        structure def Ok { param c : Box2<Length> }
    "#;
    let module = bootstrap_compile_source(source);
    assert!(
        errors(&module).is_empty(),
        "expected a clean compile, got: {:#?}",
        errors(&module)
    );
    let coded: Vec<&Diagnostic> = module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeArgBound))
        .collect();
    assert!(
        coded.is_empty(),
        "expected no TypeArgBound diagnostics, got: {coded:#?}"
    );
}

fn type_arg_bound_diagnostics(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeArgBound))
        .collect()
}

/// An un-annotated `let` whose type is a generic fn's substituted return type
/// carries whatever the fn call inferred for `T`. Here that is the placeholder
/// `Real` of the geometry constructor `box(..)`, so the `Holder<Real>` inside
/// `h`'s type is not evidence of a builtin argument: the value-cell walk must
/// give it no verdict, exactly as the fn-call check of the same call does.
#[test]
fn generic_fn_return_substitution_placeholder_stays_clean() {
    let source = r#"
        structure def Holder<T: Solid> { param n : Real = 1.0 }
        fn mk<T: Solid>(x: T) -> List<Holder<T>> { [] }
        structure def S { let h = mk(box(10mm, 10mm, 10mm)) }
    "#;
    let module = bootstrap_compile_source_with_stdlib(source);
    assert!(
        errors(&module).is_empty(),
        "expected a clean compile, got: {:#?}",
        errors(&module)
    );
}

/// An un-annotated `let` typed by a builtin constructor signature carries the
/// argument's declared type: `couple(a, 2.0)` with `a : Axis` types to
/// `Coupling<Axis>`, and `Axis` there is evidence. It fails each bound of
/// `Coupling<P: DrivingJoint + HasMotion>` once.
#[test]
fn inferred_let_builtin_arg_violates_each_bound() {
    let source = r#"
        structure def S {
            param a : Axis
            let c = couple(a, 2.0)
        }
    "#;
    let module = bootstrap_compile_source_with_stdlib(source);
    let coded = type_arg_bound_diagnostics(&module);
    assert_eq!(
        coded.len(),
        2,
        "expected one TypeArgBound diagnostic per bound, got: {coded:#?}"
    );
    for bound in ["DrivingJoint", "HasMotion"] {
        assert!(
            coded.iter().any(|d| has_builtin_trait_label(d, bound)
                && label_messages(d).iter().any(|m| m.contains("'Axis'"))),
            "expected a builtin-type label for 'Axis' against '{bound}', got: {coded:#?}"
        );
    }
}

/// A geometric builtin (`Plane`, `Axis`, `Point`, ...) is judged like `Bool`:
/// it declares no trait conformance, and unlike `Geometry` its membership in a
/// geometry marker trait is not inferred from kernel results. So a written
/// `Plane` against the stdlib marker `Transformable` is a bound violation.
#[test]
fn written_geometric_builtin_arg_violates_geometry_marker_trait_bound() {
    let source = r#"
        structure def Mover<T: Transformable> { param n : Real = 1.0 }
        structure def Root { sub m = Mover<Plane>() }
    "#;
    let module = bootstrap_compile_source_with_stdlib(source);
    let errs = bound_errors(&module);
    assert_eq!(
        errs.len(),
        1,
        "expected exactly one bound error, got: {errs:#?}"
    );
    assert!(
        label_messages(errs[0])
            .contains(&"builtin type 'Plane' cannot satisfy trait bound 'Transformable'"),
        "expected the builtin-type label, got: {:?}",
        label_messages(errs[0])
    );
}
