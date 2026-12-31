//! Which enum an unqualified brace-form variant head `V { … }` binds to when
//! more than one enum in scope declares a variant named `V` (task #8879).
//!
//! NS-P1 (docs/prds/v0_6/stdlib-namespace.md §3.1): the module-local
//! declaration wins over a same-named PRELUDE one, while a prelude variant the
//! local enums do not declare stays reachable. Within one tier the
//! first-declared enum wins. A binding's type annotation naming an enum that
//! declares the variant overrides both rules; an annotation naming an enum
//! that does NOT declare it is one `VariantNotInAnnotatedEnum` error, even when
//! another enum in scope declares the variant.
//!
//! Every source is compiled with the full prelude, and the contract is read
//! off the compiled `Value::Enum` literal: its enum name, variant, and payload
//! field names.

use reify_compiler::CompiledModule;
use reify_core::ty::Type;
use reify_core::{Diagnostic, DiagnosticCode};
use reify_ir::{CompiledExpr, CompiledExprKind, Value};
use reify_test_support::{bootstrap_compile_source_with_stdlib, errors_only, get_value_cell_in};

/// The expression `Widget.<cell>` defaults to.
fn widget_default<'a>(module: &'a CompiledModule, cell: &str) -> &'a CompiledExpr {
    get_value_cell_in(module, "Widget", cell)
        .default_expr
        .as_ref()
        .unwrap_or_else(|| panic!("Widget.{cell} has no default expression"))
}

/// `(enum name, variant, payload field names)` of `expr`, a `Value::Enum`
/// literal; `what` names `expr` in panic messages.
///
/// Panics with the actual expression on any other shape, and if the literal's
/// `result_type` disagrees with the enum name it carries.
fn enum_literal<'a>(expr: &'a CompiledExpr, what: &str) -> (&'a str, &'a str, Vec<&'a str>) {
    match &expr.kind {
        CompiledExprKind::Literal(Value::Enum {
            type_name,
            variant,
            payload,
        }) => {
            assert!(
                matches!(&expr.result_type, Type::Enum(def) if def.name == *type_name),
                "{what}: the literal's result_type {:?} disagrees with its enum name {type_name}",
                expr.result_type
            );
            let fields = payload.iter().map(|(name, _)| name.as_str()).collect();
            (type_name.as_str(), variant.as_str(), fields)
        }
        _ => panic!("{what}: expected a Literal(Value::Enum {{ .. }}), got {expr:?}"),
    }
}

/// [`enum_literal`] of the expression `Widget.<cell>` defaults to.
fn constructed_enum<'a>(
    module: &'a CompiledModule,
    cell: &str,
) -> (&'a str, &'a str, Vec<&'a str>) {
    enum_literal(widget_default(module, cell), &format!("Widget.{cell}"))
}

/// [`enum_literal`] of the one element of the list literal `Widget.<cell>`
/// defaults to.
fn constructed_enum_in_singleton_list<'a>(
    module: &'a CompiledModule,
    cell: &str,
) -> (&'a str, &'a str, Vec<&'a str>) {
    let list = widget_default(module, cell);
    match &list.kind {
        CompiledExprKind::ListLiteral(elements) => match elements.as_slice() {
            [only] => enum_literal(only, &format!("Widget.{cell}[0]")),
            _ => panic!("Widget.{cell}: expected one element, got {elements:?}"),
        },
        _ => panic!("Widget.{cell}: expected a ListLiteral, got {list:?}"),
    }
}

const MINE_WITH_CONVERGED: &str = "enum Mine {\n    Converged { x: Length },\n    Other,\n}\n";

const MINE_WITH_OK: &str = "enum Mine {\n    Ok { value: Length },\n    Other,\n}\n";

/// The prelude's `ConvergenceStatus::Converged` must not capture the local
/// `Mine::Converged`: the construction supplies the LOCAL variant's fields.
///
/// `s` is the witness that the names really collide: in the same module, an
/// annotation reaches the prelude's `ConvergenceStatus::Converged`.
#[test]
fn local_converged_variant_wins_over_prelude_convergence_status() {
    let source = format!(
        "{MINE_WITH_CONVERGED}\nstructure def Widget {{\n    \
         let r = Converged {{ x: 1mm }}\n    \
         let s : ConvergenceStatus = Converged {{ final_indicator: 0.5 }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(
        constructed_enum(&module, "r"),
        ("Mine", "Converged", vec!["x"])
    );
    assert_eq!(
        constructed_enum(&module, "s"),
        ("ConvergenceStatus", "Converged", vec!["final_indicator"])
    );
}

/// The local `Mine::Ok` wins over the prelude `Result::Ok`, so the match on
/// `r` is exhaustive over `Mine`, not `Result`.
#[test]
fn local_ok_variant_wins_over_prelude_result_under_local_annotation() {
    let source = format!(
        "{MINE_WITH_OK}\nstructure def Widget {{\n    \
         let r : Mine = Ok {{ value: 3mm }}\n    \
         let v = match r {{ Ok {{ value: v }} => v, Other => 0mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(constructed_enum(&module, "r").0, "Mine");
}

/// Same as the annotated case: the local variant wins without the `: Mine`
/// annotation too.
#[test]
fn local_ok_variant_wins_over_prelude_result_unannotated() {
    let source = format!(
        "{MINE_WITH_OK}\nstructure def Widget {{\n    \
         let r = Ok {{ value: 3mm }}\n    \
         let v = match r {{ Ok {{ value: v }} => v, Other => 0mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(constructed_enum(&module, "r").0, "Mine");
}

/// Local-first precedence must not hide a prelude variant that no local enum
/// declares: `Err` still resolves to the prelude `Result`.
#[test]
fn prelude_variant_the_local_enum_does_not_declare_stays_reachable() {
    let source = format!(
        "{MINE_WITH_OK}\nstructure def Widget {{\n    let e = Err {{ error: \"bad\" }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(
        constructed_enum(&module, "e"),
        ("Result", "Err", vec!["error"])
    );
}

const TWO_LOCAL_ENUMS_SHARING_V: &str =
    "enum A {\n    V { x: Length },\n}\n\nenum B {\n    V { x: Length },\n}\n";

/// A `Result<…>` annotation reaches the prelude `Result::Ok` even though the
/// local `Mine` declares `Ok` and would otherwise win.
#[test]
fn result_annotation_selects_prelude_ok_over_local_ok() {
    let source = format!(
        "{MINE_WITH_OK}\nstructure def Widget {{\n    \
         param r : Result<Length, String> = Ok {{ value: 3mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(
        constructed_enum(&module, "r"),
        ("Result", "Ok", vec!["value"])
    );
}

/// A `param` annotation picks the second of two local enums sharing `V`.
#[test]
fn param_annotation_selects_the_second_of_two_local_enums() {
    let source = format!(
        "{TWO_LOCAL_ENUMS_SHARING_V}\nstructure def Widget {{\n    param p : B = V {{ x: 1mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(constructed_enum(&module, "p").0, "B");
}

/// A `let` annotation picks the second of two local enums sharing `V`.
#[test]
fn let_annotation_selects_the_second_of_two_local_enums() {
    let source = format!(
        "{TWO_LOCAL_ENUMS_SHARING_V}\nstructure def Widget {{\n    let p : B = V {{ x: 1mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(constructed_enum(&module, "p").0, "B");
}

/// A collection literal's element type is an annotation too: `List<B>` picks
/// the second of two local enums sharing `V` for the element.
#[test]
fn list_element_annotation_selects_the_second_of_two_local_enums() {
    let source = format!(
        "{TWO_LOCAL_ENUMS_SHARING_V}\nstructure def Widget {{\n    let xs : List<B> = [V {{ x: 1mm }}]\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(constructed_enum_in_singleton_list(&module, "xs").0, "B");
}

/// Without an annotation, a collision between two local enums keeps
/// first-declared-wins (the local tier keeps declaration order in
/// `enums_phase::bind_resolution_enums`), so local-first precedence cannot be
/// implemented as a reverse scan.
#[test]
fn unannotated_same_tier_collision_keeps_first_declared_enum() {
    let source = format!(
        "{TWO_LOCAL_ENUMS_SHARING_V}\nstructure def Widget {{\n    let p = V {{ x: 1mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got {errors:#?}"
    );
    assert_eq!(constructed_enum(&module, "p").0, "A");
}

/// The one `Severity::Error` diagnostic `module` carries.
///
/// Panics listing every error when there are none or more than one.
fn the_only_error(module: &CompiledModule) -> &Diagnostic {
    match errors_only(module).as_slice() {
        [only] => only,
        errors => panic!("expected exactly one Error diagnostic, got {errors:#?}"),
    }
}

/// Asserts `module`'s one Error is `VariantNotInAnnotatedEnum` naming both
/// `variant` and the annotated `enum_name`.
fn assert_only_error_is_variant_not_in_annotated_enum(
    module: &CompiledModule,
    variant: &str,
    enum_name: &str,
) {
    let error = the_only_error(module);
    assert_eq!(
        error.code,
        Some(DiagnosticCode::VariantNotInAnnotatedEnum),
        "unexpected code on {error:#?}"
    );
    for named in [format!("'{variant}'"), format!("'{enum_name}'")] {
        assert!(
            error.message.contains(&named),
            "the message should name {named}: {:?}",
            error.message
        );
    }
}

const TWO_LOCAL_ENUMS_NOT_SHARING_A_VARIANT: &str =
    "enum A {\n    V { x: Length },\n}\n\nenum B {\n    W { x: Length },\n}\n";

/// A `let` annotation naming `A` rejects `W`, which only `B` declares, rather
/// than silently building a `B`.
#[test]
fn let_annotation_naming_an_enum_without_the_variant_is_an_error() {
    let source = format!(
        "{TWO_LOCAL_ENUMS_NOT_SHARING_A_VARIANT}\nstructure def Widget {{\n    let p : A = W {{ x: 1mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    assert_only_error_is_variant_not_in_annotated_enum(&module, "W", "A");
}

/// The same mismatch at a `param` site is reported once: the construction's
/// error must not be followed by a conformance type mismatch on the default.
#[test]
fn param_annotation_naming_an_enum_without_the_variant_is_one_error() {
    let source = format!(
        "{TWO_LOCAL_ENUMS_NOT_SHARING_A_VARIANT}\nstructure def Widget {{\n    param p : A = W {{ x: 1mm }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    assert_only_error_is_variant_not_in_annotated_enum(&module, "W", "A");
}

/// A `List<A>` element annotation rejects `W`, which only `B` declares, with
/// the same one error as a `let` or `param` site.
#[test]
fn list_element_annotation_naming_an_enum_without_the_variant_is_one_error() {
    let source = format!(
        "{TWO_LOCAL_ENUMS_NOT_SHARING_A_VARIANT}\nstructure def Widget {{\n    let xs : List<A> = [W {{ x: 1mm }}]\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    assert_only_error_is_variant_not_in_annotated_enum(&module, "W", "A");
}

/// A `: Mine` annotation rejects `Err`, which only the prelude `Result`
/// declares, rather than silently building a `Result`.
#[test]
fn local_annotation_rejects_a_prelude_only_variant() {
    let source = format!(
        "{MINE_WITH_OK}\nstructure def Widget {{\n    let r : Mine = Err {{ error: \"x\" }}\n}}\n"
    );
    let module = bootstrap_compile_source_with_stdlib(&source);

    assert_only_error_is_variant_not_in_annotated_enum(&module, "Err", "Mine");
}
