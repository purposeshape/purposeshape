//! A free `fn`'s body and param defaults resolve unit literals against the
//! module's unit registry, exactly as a structure member of the same module
//! does (task #8173).
//!
//! Each fn-position literal is compared with the same literal in a structure
//! member of the SAME module, so both positions share the module's imports and
//! the member's compiled value fixes the expected one.
//!
//! The registry covers three kinds of unit symbol:
//! - compound literals such as `300mm/s`, which only a registry can resolve;
//! - stdlib registry units such as `GPa`, `um` and `N`, which reify-core's
//!   builtin table does not hold;
//! - the module's own `unit` declarations.

use reify_compiler::CompiledModule;
use reify_core::{DimensionVector, Type};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};
use reify_test_support::{compile_source_with_stdlib, errors_only};

use crate::common::assert_eq_rel;

const REL_TOL: f64 = 1e-12;

/// Compile `source` with the stdlib and assert it reports no Error diagnostic.
fn compile_clean(source: &str) -> CompiledModule {
    let module = compile_source_with_stdlib(source);
    let errors = errors_only(&module);
    assert!(
        errors.is_empty(),
        "expected no Error diagnostics, got: {errors:#?}\nsource:\n{source}"
    );
    module
}

fn function<'m>(module: &'m CompiledModule, name: &str) -> &'m CompiledFunction {
    module
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("fn '{name}' not found in module.functions"))
}

/// The default expression of `member` in the structure template `template`.
fn member_default<'m>(
    module: &'m CompiledModule,
    template: &str,
    member: &str,
) -> &'m CompiledExpr {
    let t = module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| panic!("template '{template}' not found"));
    t.value_cells
        .iter()
        .find(|c| c.id.member == member)
        .unwrap_or_else(|| panic!("value cell '{template}.{member}' not found"))
        .default_expr
        .as_ref()
        .unwrap_or_else(|| panic!("value cell '{template}.{member}' has no default_expr"))
}

/// The `(si_value, dimension)` of a scalar literal, or a panic naming `what`.
fn scalar_literal(expr: &CompiledExpr, what: &str) -> (f64, DimensionVector) {
    match &expr.kind {
        CompiledExprKind::Literal(Value::Scalar {
            si_value,
            dimension,
        }) => (*si_value, *dimension),
        other => panic!("{what}: expected a scalar literal, got {other:?}"),
    }
}

fn param_default<'m>(f: &'m CompiledFunction, index: usize) -> &'m CompiledExpr {
    f.param_defaults[index]
        .as_ref()
        .unwrap_or_else(|| panic!("fn '{}' param {index} has no compiled default", f.name))
}

/// Assert the fn-position literal equals the structure-member control literal,
/// and that both carry `dimension`.
fn assert_literal_parity(
    fn_expr: &CompiledExpr,
    member_expr: &CompiledExpr,
    dimension: DimensionVector,
    what: &str,
) {
    let (fn_si, fn_dim) = scalar_literal(fn_expr, &format!("{what} (fn position)"));
    let (member_si, member_dim) = scalar_literal(member_expr, &format!("{what} (member control)"));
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
    let body = &function(&module, "speed").body.result_expr;
    assert_literal_parity(
        body,
        member_default(&module, "S", "v"),
        DimensionVector::VELOCITY,
        "300mm/s",
    );
    assert_eq_rel(
        scalar_literal(body, "speed()").0,
        0.3,
        REL_TOL,
        "300mm/s in SI",
    );
}

#[test]
fn registry_units_in_a_fn_body_match_the_same_literals_in_a_structure_member() {
    // (type name, expression, dimension, is the expression a bare literal)
    let rows: [(&str, &str, DimensionVector, bool); 3] = [
        ("Pressure", "200GPa", DimensionVector::PRESSURE, true),
        ("Length", "5um", DimensionVector::LENGTH, true),
        ("Force", "5.0 * 1N", DimensionVector::FORCE, false),
    ];
    for (ty, expr, dimension, is_literal) in rows {
        let module = compile_clean(&format!(
            "fn f() -> {ty} {{ {expr} }}\n\
             structure def S {{ param p : {ty} = {expr} }}"
        ));
        let f = function(&module, "f");
        if is_literal {
            assert_literal_parity(
                &f.body.result_expr,
                member_default(&module, "S", "p"),
                dimension,
                expr,
            );
        } else {
            assert_eq!(
                f.body.result_expr.result_type,
                Type::Scalar { dimension },
                "{expr}: fn result type"
            );
        }
    }
}

#[test]
fn a_compound_literal_in_a_fn_param_default_matches_a_structure_member() {
    let module = compile_clean(
        "fn feed(v : Velocity = 300mm/s) -> Velocity { v }\n\
         structure def S { param v : Velocity = 300mm/s }",
    );
    let default = param_default(function(&module, "feed"), 0);
    assert_literal_parity(
        default,
        member_default(&module, "S", "v"),
        DimensionVector::VELOCITY,
        "300mm/s default",
    );
    assert_eq_rel(
        scalar_literal(default, "feed's default").0,
        0.3,
        REL_TOL,
        "300mm/s in SI",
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
    let return_type_diags: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("declares return type"))
        .collect();
    assert!(
        return_type_diags.is_empty(),
        "a fn body using the module's own unit must type as its declared return: \
         {return_type_diags:#?}"
    );

    let (span_si, span_dim) = scalar_literal(&function(&module, "span").body.result_expr, "span()");
    assert_eq!(span_dim, DimensionVector::TIME, "span() dimension");
    assert_eq_rel(span_si, 2_419_200.0, REL_TOL, "2fortnight in SI");

    let (wait_si, wait_dim) = scalar_literal(
        param_default(function(&module, "wait"), 0),
        "wait's default",
    );
    assert_eq!(wait_dim, DimensionVector::TIME, "wait's default dimension");
    assert_eq_rel(wait_si, 1_209_600.0, REL_TOL, "1fortnight in SI");
}

#[test]
fn a_compound_literal_in_a_local_trait_static_fn_body_compiles() {
    let module = compile_clean("trait Clock { fn tick() -> Velocity { 300mm/s } }");
    let (si, dim) = scalar_literal(
        &function(&module, "Clock::tick").body.result_expr,
        "Clock::tick()",
    );
    assert_eq!(dim, DimensionVector::VELOCITY, "Clock::tick() dimension");
    assert_eq_rel(si, 0.3, REL_TOL, "300mm/s in SI");
}
