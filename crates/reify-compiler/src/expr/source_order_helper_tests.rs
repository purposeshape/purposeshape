//! task 5494: the fn-body pending-default helper, `pending_default_error`.
use super::*;

fn sig_stub(name: &str, params: &[(&str, Type)]) -> CompiledFunction {
    let params: Vec<(String, Type)> = params
        .iter()
        .map(|(n, t)| (n.to_string(), t.clone()))
        .collect();
    CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: name.to_string(),
        doc: None,
        is_pub: false,
        param_defaults: CompiledFunction::no_defaults_for(&params),
        params,
        return_type: Type::dimensionless_scalar(),
        body: reify_ir::CompiledFnBody {
            let_bindings: Vec::new(),
            result_expr: CompiledExpr::literal(Value::Real(0.0), Type::dimensionless_scalar()),
        },
        content_hash: ContentHash::of_str(name),
        annotations: Vec::new(),
        optimized_target: None,
        type_params: Vec::new(),
    }
}

fn solve_real_opts() -> CompiledFunction {
    sig_stub(
        "solve",
        &[
            ("x", Type::dimensionless_scalar()),
            ("o", Type::StructureRef("Opts".to_string())),
        ],
    )
}

fn pending_solve() -> crate::call_table::PendingDefaults {
    let mut pending = crate::call_table::PendingDefaults::default();
    pending.insert(
        "solve",
        &solve_real_opts().params,
        HashSet::from(["o".to_string()]),
    );
    pending
}

fn span() -> reify_core::SourceSpan {
    reify_core::SourceSpan::new(0, 1)
}

#[test]
fn pending_default_error_names_the_omitted_pending_param() {
    let pending = pending_solve();
    let mut scope = CompilationScope::unbound("S");
    scope.fns_with_pending_defaults = Some(&pending);
    let solve = solve_real_opts();
    let diag = pending_default_error(
        &scope,
        "solve",
        &[&solve],
        &[Type::dimensionless_scalar()],
        span(),
    )
    .expect("omitting only `o`, which is pending, is FnDefaultNotYetAvailable");
    assert_eq!(diag.code, Some(DiagnosticCode::FnDefaultNotYetAvailable));
    assert!(
        diag.message.contains("'solve'") && diag.message.contains("'o'"),
        "{}",
        diag.message
    );
}

#[test]
fn pending_default_error_is_none_when_an_omitted_param_has_no_default() {
    let pending = pending_solve();
    let mut scope = CompilationScope::unbound("S");
    scope.fns_with_pending_defaults = Some(&pending);
    let solve = solve_real_opts();
    assert!(pending_default_error(&scope, "solve", &[&solve], &[], span()).is_none());
}

#[test]
fn pending_default_error_ignores_a_same_name_overload_that_is_not_pending() {
    let pending = pending_solve();
    let mut scope = CompilationScope::unbound("S");
    scope.fns_with_pending_defaults = Some(&pending);
    let solve = solve_real_opts();
    let string_overload = sig_stub(
        "solve",
        &[("x", Type::String), ("o", Type::dimensionless_scalar())],
    );
    assert!(
        pending_default_error(
            &scope,
            "solve",
            &[&solve, &string_overload],
            &[Type::String],
            span()
        )
        .is_none()
    );
}

#[test]
fn pending_default_error_is_none_without_a_pending_set() {
    let scope = CompilationScope::unbound("S");
    let solve = solve_real_opts();
    assert!(
        pending_default_error(
            &scope,
            "solve",
            &[&solve],
            &[Type::dimensionless_scalar()],
            span()
        )
        .is_none()
    );
}
