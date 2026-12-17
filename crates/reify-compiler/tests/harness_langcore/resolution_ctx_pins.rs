//! Behaviour floor for the ResolutionCtx rewrite (task #8643, compiler-module-namespace μ;
//! PRD `docs/prds/v0_6/compiler-module-namespace.md` §5 rows 6, 7, 11 and 12).
//!
//! These are characterization pins: they were written and green BEFORE the thread-local
//! type-resolution scopes were replaced by a context argument, and they stay unchanged
//! through that rewrite. Each pins the full diagnostic list (severity, code, message) plus
//! the resolved type of the member under test, so a rewrite that drops the enum fallback
//! from a dynamic extent (guarded members, conformance) or changes the alias-cycle report
//! turns them red.

use reify_compiler::CompiledModule;
use reify_core::{DiagnosticCode, Severity, Type};
use reify_test_support::compile_source_with_stdlib;

use crate::cell_type_lookup::member_cell_type;

/// Every diagnostic, in emission order, as `(severity, code, message)`.
fn diagnostics(module: &CompiledModule) -> Vec<(Severity, Option<DiagnosticCode>, String)> {
    module
        .diagnostics
        .iter()
        .map(|d| (d.severity, d.code, d.message.clone()))
        .collect()
}

/// The `cell_type` of `member` in `template`'s guarded groups, or `None` when no guarded
/// group carries a member of that name.
fn guarded_member_type(module: &CompiledModule, template: &str, member: &str) -> Option<Type> {
    let tpl = module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| panic!("template {template:?} not found"));
    tpl.guarded_groups
        .iter()
        .flat_map(|g| g.members.iter())
        .find(|m| m.id.member == member)
        .map(|m| m.cell_type.clone())
}

fn option_of_enum(name: &str) -> Type {
    Type::Option(Box::new(Type::Enum(name.to_string())))
}

/// §5 row 6: `tests/prd-gate/fixtures/s7_resolution_alias_cycle.ri`, inlined. `reify check`
/// reports `error: circular type alias 'C1'` then `error: unresolved type: C1` (rc 1).
#[test]
fn alias_cycle_reports_cycle_then_unresolved() {
    let module = compile_source_with_stdlib(
        "type C1 = C2\n\
         type C2 = C1\n\
         \n\
         structure def S {\n    param x : C1\n}\n",
    );
    assert_eq!(
        diagnostics(&module),
        vec![
            (
                Severity::Error,
                None,
                "circular type alias 'C1'".to_string()
            ),
            (
                Severity::Error,
                Some(DiagnosticCode::UnresolvedType),
                "unresolved type: C1".to_string(),
            ),
        ],
    );
}

/// §5 row 7: `tests/prd-gate/fixtures/s7_resolution_enum_in_option.ri`, inlined. An enum
/// inside a parameterized builtin resolves through the enum fallback (rc 0).
#[test]
fn enum_inside_option_param_resolves() {
    let module = compile_source_with_stdlib(
        "enum Mode { Fast, Slow }\n\
         \n\
         structure def S {\n    param m : Option<Mode> = none\n}\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
    assert_eq!(member_cell_type(&module, "S", "m"), option_of_enum("Mode"));
}

/// §5 row 11: the enum fallback reaches a guarded member, which compile_entity resolves
/// inside the fallback's dynamic extent.
///
/// Observed on the pre-rewrite branch and pinned as such: a guarded `let` whose annotation
/// does NOT resolve is dropped from its group with NO diagnostic, so the let's negative
/// control has teeth through the member's presence and type, not through a diagnostic. The
/// guarded `param` pair carries the diagnostic-side teeth: there an unresolved
/// `Option<NotAType>` is reported.
///
/// Known gap: the silent drop is a defect, and #8183 flips the let's negative control to
/// expect an `unresolved type` error.
#[test]
fn guarded_let_option_enum_auto_resolves() {
    // Positive: the guarded auto let resolves `Option<E>`.
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         structure def S { param on : Bool = true  where on { let x : Option<E> = auto } }\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
    assert_eq!(
        guarded_member_type(&module, "S", "x"),
        Some(option_of_enum("E")),
        "the guarded `let x : Option<E> = auto` must resolve through the enum fallback",
    );

    // Negative control: an unresolvable inner name leaves no member (and, observed, no
    // diagnostic: the defect #8183 fixes).
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         structure def S { param on : Bool = true  where on { let x : Option<NotAType> = auto } }\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
    assert_eq!(guarded_member_type(&module, "S", "x"), None);

    // Positive, guarded param: resolves with no diagnostic.
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         structure def S { param on : Bool = true  where on { param x : Option<E> = none } }\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
    assert_eq!(
        guarded_member_type(&module, "S", "x"),
        Some(option_of_enum("E"))
    );

    // Negative control, guarded param: the unresolved inner name IS reported.
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         structure def S { param on : Bool = true  where on { param x : Option<NotAType> = none } }\n",
    );
    assert_eq!(
        diagnostics(&module),
        vec![(
            Severity::Error,
            Some(DiagnosticCode::UnresolvedType),
            "unresolved type: Option<NotAType>".to_string(),
        )],
    );
}

/// §5 row 12: a structure conforming to a trait that requires an `Option<E>` member.
///
/// Observed on the pre-rewrite branch and pinned as such: the CONFORMER's member resolves
/// to `Option<E>` inside compile_entity's extent and draws no conformance or mismatch
/// error, while the TRAIT's own declaration of `Option<E>` is resolved outside every
/// enum-fallback extent and reports `unresolved type in trait 'T': Option<E>`. The rewrite
/// is behaviour-preserving, so both halves are pinned.
///
/// Known gap: the trait-side error is a defect, and #12211 flips this assertion to expect
/// no diagnostic.
#[test]
fn trait_side_option_enum_unresolved_conformer_side_resolves() {
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         trait T { param m : Option<E> }\n\
         structure def S : T { param m : Option<E> = none }\n",
    );
    assert_eq!(
        diagnostics(&module),
        vec![(
            Severity::Error,
            Some(DiagnosticCode::UnresolvedType),
            "unresolved type in trait 'T': Option<E>".to_string(),
        )],
    );
    assert_eq!(member_cell_type(&module, "S", "m"), option_of_enum("E"));
}
