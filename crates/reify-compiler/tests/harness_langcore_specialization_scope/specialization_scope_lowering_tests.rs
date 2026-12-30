//! Source-driven rewrite of the leaf-signal test from
//! phase-3-grammar-fiction-triage-log.md §B3 (task 3571).
//!
//! User-observable leaf signal: existing `compile_pipeline_invokes_specialization_scope_validator`
//! test (hand-built AST) rewritten to start from `.ri` source and continues to pass.
//!
//! These tests parse `.ri` source through the full
//! `reify_syntax::parse → reify_compiler::compile` pipeline and verify that
//! a sub's form holds a `ColonBody::Members` when the `specialization_body`
//! CST node is present (task 3571).
//!
//! Tests filter `compiled.diagnostics` by `DiagnosticCode::SpecializationForbiddenDecl`
//! to isolate the relevant diagnostics from unrelated noise (e.g. unresolved-name
//! diagnostics from stub types like `"Foo"`).

use reify_ast::SubForm;
use reify_core::{DiagnosticCode, ModulePath, Severity};
use reify_test_support::specialization_fixtures::specialization_body;

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Filter a slice of diagnostics to only those with
/// `code == DiagnosticCode::SpecializationForbiddenDecl`.
fn forbidden_diagnostics(diagnostics: &[reify_core::Diagnostic]) -> Vec<&reify_core::Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::SpecializationForbiddenDecl))
        .collect()
}

// ── Leaf-signal test (RED before step-2) ─────────────────────────────────────

/// Source-driven rewrite of `compile_pipeline_invokes_specialization_scope_validator`.
///
/// Parses `.ri` source `structure S { sub scope : Foo { sub inner : Bar } }`, runs
/// the full compile pipeline, and asserts that the specialization-scope validator
/// fires `SpecializationForbiddenDecl` for the forbidden nested `sub` declaration —
/// which requires `lower_sub` to populate `body: Some([MemberDecl::Sub(...)])`.
///
/// Using `sub inner : Bar` (instead of the `param x` in the AST-shape pin below)
/// ensures each test covers a distinct forbidden-decl variant: Sub here, Param in
/// the shape-pin test.
///
/// This test is RED before step-2 because `lower_sub` currently hardcodes
/// `body: None` — the validator's walker is a no-op when `body.is_none()`, so
/// `sub inner` is never visited and no `SpecializationForbiddenDecl` is emitted.
///
/// Leaf signal from phase-3-grammar-fiction-triage-log.md §B3.
#[test]
fn compile_pipeline_invokes_specialization_scope_validator_from_source() {
    let source = "structure S { sub scope : Foo { sub inner : Bar } }";
    let parsed = reify_syntax::parse(source, ModulePath::single("test_spec_scope_validator"));

    assert!(
        parsed.errors.is_empty(),
        "expected no parse errors (grammar from task 3569 must accept this form), got: {:?}",
        parsed.errors
    );

    let compiled = reify_compiler::compile(&parsed);
    let diags = forbidden_diagnostics(&compiled.diagnostics);

    assert!(
        !diags.is_empty(),
        "expected at least one SpecializationForbiddenDecl diagnostic confirming the validator \
         fires when body is populated — lower_sub must set body: Some([Param(x)]) for the \
         validator to visit `param x` and emit the diagnostic; got none.\n\
         All diagnostics: {:#?}",
        compiled.diagnostics
    );

    assert_eq!(
        diags[0].severity,
        Severity::Error,
        "SpecializationForbiddenDecl must be Error severity"
    );
}

// ── Regression and shape pins (step-3) ───────────────────────────────────────

/// (a) AST-shape pin: `structure S { sub scope : Foo { param x } }` lowers to a
/// `SubDecl` whose specialization body holds one member, the `MemberDecl::Param`
/// named `"x"`.
#[test]
fn specialization_body_with_param_lowers_to_ast_body_some() {
    let source = "structure S { sub scope : Foo { param x } }";
    let parsed = reify_syntax::parse(source, ModulePath::single("test_body_some_param"));

    assert!(
        parsed.errors.is_empty(),
        "expected no parse errors, got: {:?}",
        parsed.errors
    );

    let s = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            reify_ast::Declaration::Structure(s) if s.name == "S" => Some(s),
            _ => None,
        })
        .expect("structure S should be in parsed declarations");

    let sub_decl = s
        .members
        .iter()
        .find_map(|m| match m {
            reify_ast::MemberDecl::Sub(sub) if sub.name == "scope" => Some(sub),
            _ => None,
        })
        .expect("sub 'scope' should be lowered into S.members");

    let (body, _) = specialization_body(sub_decl);

    assert_eq!(
        body.len(),
        1,
        "expected body.len() == 1 (one param x), got {}",
        body.len()
    );

    match &body[0] {
        reify_ast::MemberDecl::Param(p) => {
            assert_eq!(p.name, "x", "expected param named 'x', got '{}'", p.name);
        }
        other => panic!("expected body[0] to be MemberDecl::Param, got: {:?}", other),
    }
}

/// (b) Permitted-only body emits zero `SpecializationForbiddenDecl` diagnostics.
///
/// `structure S { sub motor : Foo { let m = 1.0  constraint m > 0.0 } }` lowers
/// with `body == Some([Let, Constraint])` (length 2) and produces zero
/// `SpecializationForbiddenDecl` diagnostics (the validator's wildcard arm lets
/// `let` and `constraint` through).
#[test]
fn permitted_only_body_emits_zero_forbidden_diagnostics() {
    let source = "structure S { sub motor : Foo { let m = 1.0  constraint m > 0.0 } }";
    let parsed = reify_syntax::parse(source, ModulePath::single("test_permitted_body"));

    assert!(
        parsed.errors.is_empty(),
        "expected no parse errors, got: {:?}",
        parsed.errors
    );

    // AST-shape: body should be Some with 2 members (let + constraint).
    let s = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            reify_ast::Declaration::Structure(s) if s.name == "S" => Some(s),
            _ => None,
        })
        .expect("structure S should be in parsed declarations");

    let sub_decl = s
        .members
        .iter()
        .find_map(|m| match m {
            reify_ast::MemberDecl::Sub(sub) if sub.name == "motor" => Some(sub),
            _ => None,
        })
        .expect("sub 'motor' should be lowered into S.members");

    let (body, _) = specialization_body(sub_decl);

    assert_eq!(
        body.len(),
        2,
        "expected body.len() == 2 (let + constraint), got {}",
        body.len()
    );

    assert!(
        matches!(&body[0], reify_ast::MemberDecl::Let(_)),
        "body[0] should be MemberDecl::Let, got: {:?}",
        &body[0]
    );

    assert!(
        matches!(&body[1], reify_ast::MemberDecl::Constraint(_)),
        "body[1] should be MemberDecl::Constraint, got: {:?}",
        &body[1]
    );

    // Compile: zero SpecializationForbiddenDecl diagnostics.
    let compiled = reify_compiler::compile(&parsed);
    let diags = forbidden_diagnostics(&compiled.diagnostics);

    assert!(
        diags.is_empty(),
        "expected zero SpecializationForbiddenDecl diagnostics for permitted body, got: {:#?}",
        diags
    );
}

/// (c) Where-guard-before-body preserves both the sub's own guard and its body.
///
/// `structure S { sub left : TreeBracket where depth > 0 { depth = depth - 1 } }`
/// lowers to a `SubDecl` with `where_clause: Some(_)` AND a specialization body.
///
/// The `param_assignment` inside the body (`depth = depth - 1`) is one of the body's
/// `overrides`, applied as a runtime arg override (task 4694, ε-slice). `members`
/// holds only `_member` decls (let/constraint/param/port/sub), so here it is empty.
#[test]
fn where_guard_before_body_preserves_both_fields() {
    let source = "structure S { sub left : TreeBracket where depth > 0 { depth = depth - 1 } }";
    let parsed = reify_syntax::parse(source, ModulePath::single("test_where_guard_body"));

    assert!(
        parsed.errors.is_empty(),
        "expected no parse errors, got: {:?}",
        parsed.errors
    );

    let s = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            reify_ast::Declaration::Structure(s) if s.name == "S" => Some(s),
            _ => None,
        })
        .expect("structure S should be in parsed declarations");

    let sub_decl = s
        .members
        .iter()
        .find_map(|m| match m {
            reify_ast::MemberDecl::Sub(sub) if sub.name == "left" => Some(sub),
            _ => None,
        })
        .expect("sub 'left' should be lowered into S.members");

    assert!(
        sub_decl.where_clause.is_some(),
        "where_clause should be Some — body lowering must not consume the where_clause field"
    );

    let (members, overrides) = specialization_body(sub_decl);
    assert!(
        members.is_empty(),
        "param_assignment is captured in the body's overrides, not its members; \
         expected no _member decls, got: {members:?}"
    );
    assert!(
        overrides.iter().any(|o| o.name.to_string() == "depth"),
        "the body's overrides should contain an entry for 'depth'; got: {:?}",
        overrides.iter().map(|o| &o.name).collect::<Vec<_>>()
    );
}

/// (d) Bare-colon-no-body regression: `structure S { sub a : Foo }` lowers to a colon
/// form with `body: None`.
#[test]
fn bare_colon_no_body_lowers_to_body_none() {
    let source = "structure S { sub a : Foo }";
    let parsed = reify_syntax::parse(source, ModulePath::single("test_bare_colon_no_body"));

    assert!(
        parsed.errors.is_empty(),
        "expected no parse errors, got: {:?}",
        parsed.errors
    );

    let s = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            reify_ast::Declaration::Structure(s) if s.name == "S" => Some(s),
            _ => None,
        })
        .expect("structure S should be in parsed declarations");

    let sub_decl = s
        .members
        .iter()
        .find_map(|m| match m {
            reify_ast::MemberDecl::Sub(sub) if sub.name == "a" => Some(sub),
            _ => None,
        })
        .expect("sub 'a' should be lowered into S.members");

    assert!(
        matches!(sub_decl.form, SubForm::Colon { body: None, .. }),
        "bare-colon-no-body form should lower to body: None, got: {:?}",
        sub_decl.form
    );
}

/// (e) Instantiation-form regression: `structure S { sub a = Foo() }` still lowers to an
/// instantiation, which has no body.
#[test]
fn instantiation_form_lowers_to_no_body() {
    let source = "structure S { sub a = Foo() }";
    let parsed = reify_syntax::parse(source, ModulePath::single("test_instantiation_form"));

    assert!(
        parsed.errors.is_empty(),
        "expected no parse errors, got: {:?}",
        parsed.errors
    );

    let s = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            reify_ast::Declaration::Structure(s) if s.name == "S" => Some(s),
            _ => None,
        })
        .expect("structure S should be in parsed declarations");

    let sub_decl = s
        .members
        .iter()
        .find_map(|m| match m {
            reify_ast::MemberDecl::Sub(sub) if sub.name == "a" => Some(sub),
            _ => None,
        })
        .expect("sub 'a' should be lowered into S.members");

    assert!(
        matches!(sub_decl.form, SubForm::Instantiation { .. }),
        "instantiation form should lower to an instantiation, got: {:?}",
        sub_decl.form
    );
}

/// (f) Collection-form regression: `structure S { sub a : List<Foo> }` still lowers to a
/// collection, which has no body.
#[test]
fn collection_form_lowers_to_no_body() {
    let source = "structure S { sub a : List<Foo> }";
    let parsed = reify_syntax::parse(source, ModulePath::single("test_collection_form"));

    assert!(
        parsed.errors.is_empty(),
        "expected no parse errors, got: {:?}",
        parsed.errors
    );

    let s = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            reify_ast::Declaration::Structure(s) if s.name == "S" => Some(s),
            _ => None,
        })
        .expect("structure S should be in parsed declarations");

    let sub_decl = s
        .members
        .iter()
        .find_map(|m| match m {
            reify_ast::MemberDecl::Sub(sub) if sub.name == "a" => Some(sub),
            _ => None,
        })
        .expect("sub 'a' should be lowered into S.members");

    assert!(
        matches!(sub_decl.form, SubForm::Collection { .. }),
        "collection form should lower to a collection, got: {:?}",
        sub_decl.form
    );
}
