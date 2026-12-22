//! A free `fn`'s body and param defaults resolve unit literals against the
//! module's unit registry, exactly as a structure member of the same module
//! does (task #8173).
//!
//! Each fn-position expression is compared with the same expression in a
//! structure member of the SAME module, so both positions share the module's
//! imports and the member's compiled default fixes the expected value (for a
//! bare literal) or the expected type (for a product such as `5.0 * 1N`).
//!
//! The registry covers three kinds of unit symbol:
//! - compound literals such as `300mm/s`, which only a registry can resolve;
//! - stdlib registry units such as `GPa`, `um` and `N`, which reify-core's
//!   builtin table does not hold;
//! - the module's own `unit` declarations.

use reify_compiler::CompiledModule;
use reify_core::{DiagnosticCode, DimensionVector, Type};
use reify_ir::{CompiledExpr, CompiledFunction};
use reify_test_support::{
    bootstrap_compile_source_with_stdlib, diags_with_code, errors_only, get_function_in, get_let_expr_in,
};

use crate::common::{assert_eq_rel, expect_scalar};

const REL_TOL: f64 = 1e-12;

/// Compile `source` with the stdlib and assert it reports no Error diagnostic.
fn compile_clean(source: &str) -> CompiledModule {
    let module = bootstrap_compile_source_with_stdlib(source);
    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got: {errors:#?}\nsource:\n{source}"
    );
    module
}

fn param_default(f: &CompiledFunction, index: usize) -> &CompiledExpr {
    f.param_defaults[index]
        .as_ref()
        .unwrap_or_else(|| panic!("fn '{}' param {index} has no compiled default", f.name))
}

/// Assert the fn-position literal equals the structure-member control literal,
/// and that both carry `dimension`. `what` labels every assertion message.
fn assert_literal_parity(
    fn_expr: &CompiledExpr,
    member_expr: &CompiledExpr,
    dimension: DimensionVector,
    what: &str,
) {
    let (fn_si, fn_dim) = expect_scalar(fn_expr);
    let (member_si, member_dim) = expect_scalar(member_expr);
    assert_eq!(fn_dim, dimension, "{what}: fn-position literal dimension");
    assert_eq!(
        member_dim, dimension,
        "{what}: member-control literal dimension"
    );
    assert_eq_rel(
        fn_si,
        member_si,
        REL_TOL,
        &format!("{what}: fn-position literal must equal the structure-member literal"),
    );
}

#[test]
fn a_compound_literal_in_a_fn_body_matches_the_same_literal_in_a_structure_member() {
    let module = compile_clean(
        "fn speed() -> Velocity { 300mm/s }\n\
         structure def S { param v : Velocity = 300mm/s }",
    );
    let body = &get_function_in(&module, "speed").body.result_expr;
    assert_literal_parity(
        body,
        get_let_expr_in(&module, "S", "v"),
        DimensionVector::VELOCITY,
        "300mm/s",
    );
    assert_eq_rel(
        expect_scalar(body).0,
        0.3,
        REL_TOL,
        "speed(): 300mm/s in SI",
    );
}

#[test]
fn registry_units_in_a_fn_body_match_the_same_literals_in_a_structure_member() {
    // (type name, bare literal, dimension)
    let rows: [(&str, &str, DimensionVector); 2] = [
        ("Pressure", "200GPa", DimensionVector::PRESSURE),
        ("Length", "5um", DimensionVector::LENGTH),
    ];
    for (ty, literal, dimension) in rows {
        let module = compile_clean(&format!(
            "fn f() -> {ty} {{ {literal} }}\n\
             structure def S {{ param p : {ty} = {literal} }}"
        ));
        assert_literal_parity(
            &get_function_in(&module, "f").body.result_expr,
            get_let_expr_in(&module, "S", "p"),
            dimension,
            literal,
        );
    }
}

#[test]
fn a_product_over_a_registry_unit_in_a_fn_body_types_like_the_same_product_in_a_structure_member() {
    let module = compile_clean(
        "fn f() -> Force { 5.0 * 1N }\n\
         structure def S { param p : Force = 5.0 * 1N }",
    );
    let fn_type = &get_function_in(&module, "f").body.result_expr.result_type;
    let member_type = &get_let_expr_in(&module, "S", "p").result_type;
    assert_eq!(
        member_type,
        &Type::Scalar {
            dimension: DimensionVector::FORCE
        },
        "5.0 * 1N: member-control result type"
    );
    assert_eq!(
        fn_type, member_type,
        "5.0 * 1N: fn result type must equal the structure member's"
    );
}

#[test]
fn a_compound_literal_in_a_fn_param_default_matches_a_structure_member() {
    let module = compile_clean(
        "fn feed(v : Velocity = 300mm/s) -> Velocity { v }\n\
         structure def S { param v : Velocity = 300mm/s }",
    );
    let default = param_default(get_function_in(&module, "feed"), 0);
    assert_literal_parity(
        default,
        get_let_expr_in(&module, "S", "v"),
        DimensionVector::VELOCITY,
        "300mm/s default",
    );
    assert_eq_rel(
        expect_scalar(default).0,
        0.3,
        REL_TOL,
        "feed's default: 300mm/s in SI",
    );
}

#[test]
fn a_modules_own_unit_resolves_in_its_fn_body_and_param_default() {
    let module = compile_clean(
        "unit fortnight : Time = 1209600.0\n\
         fn span() -> Time { 2fortnight }\n\
         fn wait(t : Time = 1fortnight) -> Time { t }\n\
         structure def Entry {\n\
             let s = span()\n\
             let q = 3fortnight\n\
         }",
    );
    let return_type_diags =
        diags_with_code(&module.diagnostics, DiagnosticCode::FnReturnTypeMismatch);
    assert!(
        return_type_diags.is_empty(),
        "a fn body using the module's own unit must type as its declared return: \
         {return_type_diags:#?}"
    );

    let (span_si, span_dim) = expect_scalar(&get_function_in(&module, "span").body.result_expr);
    assert_eq!(span_dim, DimensionVector::TIME, "span() dimension");
    assert_eq_rel(span_si, 2_419_200.0, REL_TOL, "span(): 2fortnight in SI");

    let (wait_si, wait_dim) = expect_scalar(param_default(get_function_in(&module, "wait"), 0));
    assert_eq!(wait_dim, DimensionVector::TIME, "wait's default dimension");
    assert_eq_rel(
        wait_si,
        1_209_600.0,
        REL_TOL,
        "wait's default: 1fortnight in SI",
    );
}

#[test]
fn a_compound_literal_in_a_local_trait_static_fn_body_compiles() {
    let module = compile_clean("trait Clock { fn tick() -> Velocity { 300mm/s } }");
    let (si, dim) = expect_scalar(&get_function_in(&module, "Clock::tick").body.result_expr);
    assert_eq!(dim, DimensionVector::VELOCITY, "Clock::tick() dimension");
    assert_eq_rel(si, 0.3, REL_TOL, "Clock::tick(): 300mm/s in SI");
}
