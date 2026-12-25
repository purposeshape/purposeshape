//! Direct unit tests for `reify_expr::find_matching_compiled_function`.
//!
//! The contract (PRD cross-module-lexical-scoping C-I8): a call node carries
//! the callee the compiler matched, and evaluation looks it up EXACTLY — by
//! the callee's defining module, name and declared parameter types. The
//! argument list plays no part, and table order does not either.

use reify_core::{ContentHash, DefRef, ModulePath, Type};
use reify_expr::find_matching_compiled_function;
use reify_ir::{CompiledExpr, CompiledFnBody, CompiledFunction, FnRef, TypeParam, Value};

/// `fn <name>(x0: params[0], ..)` of `module`, generic over `type_params`.
/// `tag` seeds the content hash so the selected function is identifiable.
fn function(
    module: &str,
    name: &str,
    params: &[Type],
    type_params: &[&str],
    tag: &str,
) -> CompiledFunction {
    let params: Vec<(String, Type)> = params
        .iter()
        .enumerate()
        .map(|(i, ty)| (format!("x{i}"), ty.clone()))
        .collect();
    CompiledFunction {
        module: ModulePath::from_dotted(module).unwrap(),
        name: name.to_string(),
        doc: None,
        is_pub: false,
        param_defaults: CompiledFunction::no_defaults_for(&params),
        params,
        return_type: Type::Int,
        body: CompiledFnBody {
            let_bindings: vec![],
            result_expr: CompiledExpr::literal(Value::Int(0), Type::Int),
        },
        content_hash: ContentHash::of_str(tag),
        annotations: vec![],
        optimized_target: None,
        type_params: type_params
            .iter()
            .map(|n| TypeParam {
                name: n.to_string(),
                bounds: vec![],
                default: None,
            })
            .collect(),
    }
}

fn callee(module: &str, name: &str, params: &[Type]) -> FnRef {
    FnRef::new(
        DefRef::new(ModulePath::from_dotted(module).unwrap(), name),
        params.to_vec(),
    )
}

fn arg(ty: Type) -> CompiledExpr {
    CompiledExpr::literal(Value::Undef, ty)
}

fn real() -> Type {
    Type::dimensionless_scalar()
}

/// The tag of the function the lookup returns, or `None`.
fn selected(fns: &[CompiledFunction], callee: &FnRef, args: &[CompiledExpr]) -> Option<ContentHash> {
    find_matching_compiled_function(fns, callee, args).map(|f| f.content_hash)
}

/// (a) Two modules each declare `f(Real)`: the callee's module selects,
/// whatever order the table lists them in.
#[test]
fn the_callee_module_selects_between_same_signature_functions() {
    let a = function("a", "f", &[real()], &[], "a::f");
    let b = function("b", "f", &[real()], &[], "b::f");
    let args = [arg(real())];
    for fns in [vec![a.clone(), b.clone()], vec![b.clone(), a.clone()]] {
        assert_eq!(
            selected(&fns, &callee("b", "f", &[real()]), &args),
            Some(ContentHash::of_str("b::f")),
            "b's callee must select b's f, table order {:?}",
            fns.iter().map(|f| f.module.to_dotted()).collect::<Vec<_>>()
        );
        assert_eq!(
            selected(&fns, &callee("a", "f", &[real()]), &args),
            Some(ContentHash::of_str("a::f")),
            "a's callee must select a's f, table order {:?}",
            fns.iter().map(|f| f.module.to_dotted()).collect::<Vec<_>>()
        );
    }
}

/// (b) `f(Int)` and `f(Real)` of one module: the callee's declared params
/// select, and the argument list is ignored — the args passed here match the
/// OTHER overload.
#[test]
fn the_callee_params_select_and_the_arguments_are_ignored() {
    let fns = [
        function("m", "f", &[Type::Int], &[], "f(Int)"),
        function("m", "f", &[real()], &[], "f(Real)"),
    ];
    assert_eq!(
        selected(&fns, &callee("m", "f", &[real()]), &[arg(Type::Int)]),
        Some(ContentHash::of_str("f(Real)"))
    );
    assert_eq!(
        selected(&fns, &callee("m", "f", &[Type::Int]), &[arg(real())]),
        Some(ContentHash::of_str("f(Int)"))
    );
}

/// (c) A generic `g<T>(x: T)` is found by its declared params `[T]`, not by
/// an instantiation of them.
#[test]
fn a_generic_function_is_found_by_its_declared_params() {
    let t = Type::TypeParam("T".to_string());
    let fns = [function("m", "g", std::slice::from_ref(&t), &["T"], "g<T>")];
    assert_eq!(
        selected(&fns, &callee("m", "g", &[t]), &[arg(Type::Int)]),
        Some(ContentHash::of_str("g<T>"))
    );
    assert_eq!(
        selected(&fns, &callee("m", "g", &[Type::Int]), &[arg(Type::Int)]),
        None,
        "an instantiated param list names no declared function"
    );
}

/// (d) A callee naming a module, a name or a param list no function has is
/// not found, even when a function of the same bare name would accept the
/// arguments.
#[test]
fn a_callee_no_function_has_is_not_found() {
    let fns = [function("m", "f", &[real()], &[], "m::f")];
    let args = [arg(real())];
    for missing in [
        callee("other", "f", &[real()]),
        callee("m", "g", &[real()]),
        callee("m", "f", &[Type::Int]),
        callee("m", "f", &[real(), real()]),
        callee("m", "f", &[]),
    ] {
        assert_eq!(selected(&fns, &missing, &args), None, "{missing:?}");
    }
}
