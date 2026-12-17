//! Behaviour floor for the ResolutionCtx rewrite (task #8643, compiler-module-namespace μ;
//! PRD `docs/prds/v0_6/compiler-module-namespace.md` §5 rows 6, 7, 11 and 12).
//!
//! These are characterization pins: they were written and green BEFORE the thread-local
//! type-resolution scopes were replaced by a context argument, and they stayed unchanged
//! through that rewrite. Each pins the full diagnostic list (severity, code, message) plus
//! the resolved type of the member under test, so a rewrite that drops the enum fallback
//! from a dynamic extent (guarded members, conformance) or changes the alias-cycle report
//! turns them red.
//!
//! One pinned half was a known defect: row 12's trait-side `unresolved type in trait`
//! error for an `Option<E>` member. #12211 flipped it, so row 12 now pins trait and
//! conformer resolving alike, beside the defaulted and assoc-fn forms of the same member.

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
/// The CONFORMER's member resolves to `Option<E>` inside compile_entity's enum-fallback
/// extent, and the TRAIT's own declaration of `Option<E>` resolves inside the extent
/// compile_trait derives over the same module enums (#12211), so neither side reports
/// anything and conformance compares two equal types.
#[test]
fn trait_and_conformer_option_enum_members_resolve() {
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         trait T { param m : Option<E> }\n\
         structure def S : T { param m : Option<E> = none }\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
    assert_eq!(member_cell_type(&module, "S", "m"), option_of_enum("E"));
}

/// Reproducer for defect `followup:8643:f0748d68c59e8957`.
///
/// The defaulted form of row 12, redeclared by the conformer. Before #12211 the trait's
/// `Option<E>` lowered to `Type::Error`, and the conformance collision check passed it to
/// `type_compat::implicitly_converts_to` as the expected type, which panics a debug build
/// in that function's expected-side debug_assert.
#[test]
fn trait_option_enum_param_default_redeclared_by_conformer_resolves() {
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         trait T { param m : Option<E> = none }\n\
         structure def S : T { param m : Option<E> = none }\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
    assert_eq!(member_cell_type(&module, "S", "m"), option_of_enum("E"));
}

/// A trait assoc-fn signature spelling `Option<E>` resolves in the same extent as the
/// trait's other members, so the trait-derived signature equals the conformer override's
/// exactly and conformance reports nothing.
#[test]
fn trait_assoc_fn_option_enum_signature_matches_conformer_override() {
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         trait T { fn tint(self, c: Option<E>) -> Int }\n\
         structure def S : T { fn tint(self, c: Option<E>) -> Int { 1 } }\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
}

/// Reproducer for defect `followup:8643:f0748d68c59e8957`.
///
/// The trait-let form of row 12, injected into a conformer that does not redeclare it.
/// Before #12211 the trait's `Option<E>` lowered to `Type::Error`, and the conformance
/// default injection passed it to `type_compat::type_compatible` as the expected type,
/// which panics a debug build in that function's expected-side debug_assert. Its `none`
/// value must also take the declared `Option<E>`, or the injection's annotation check
/// reports a false mismatch against `Option<Real>`.
#[test]
fn trait_option_enum_let_default_is_injected_resolved() {
    let module = compile_source_with_stdlib(
        "enum E { A, B }\n\
         trait T { let m : Option<E> = none }\n\
         structure def S : T { }\n",
    );
    assert_eq!(diagnostics(&module), vec![]);
    assert_eq!(member_cell_type(&module, "S", "m"), option_of_enum("E"));
}
