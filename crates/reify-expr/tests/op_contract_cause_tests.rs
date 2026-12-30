//! A determined op-contract refusal records exactly one undef cause.
//!
//! Every test evaluates through the public seam — `eval_expr` with an
//! undef-cause sink attached — and checks that an operator which refuses
//! fully determined inputs yields `Value::Undef` together with exactly one
//! `UndefCause::OpContractFailed { code: OpContractViolation }`. The negative
//! controls give valid inputs and expect a determined value and an empty sink,
//! or let a lambda body or match arm produce the Undef and expect an empty sink:
//! that Undef is propagated, never a refusal.
//!
//! Calls are built with `std_call` and a placeholder `Real` result type: the
//! intercepts dispatch on the bare name and never read the result type.

use std::cell::RefCell;
use std::sync::Arc;

use reify_core::{DiagnosticCode, DimensionVector, Type, ValueCellId};
use reify_expr::{EvalContext, eval_expr};
use reify_ir::{
    BinOp, CompiledExpr, CompiledMatchArm, CompiledPattern, FieldSourceKind, UndefCause, Value,
    ValueMap,
};
use reify_test_support::builders::{field_literal_expr, std_call};
use reify_test_support::sampled_field_fixtures::sampled_field_1d;
use reify_test_support::values::{real_literal, uniaxial_stress_tensor};

// ── Helpers ──────────────────────────────────────────────────────────────────

fn eval_with_cause_sink(expr: &CompiledExpr) -> (Value, Vec<UndefCause>) {
    let values = ValueMap::new();
    let sink: RefCell<Vec<UndefCause>> = RefCell::new(Vec::new());
    let ctx = EvalContext::simple(&values).with_undef_cause_sink(&sink);
    let value = eval_expr(expr, &ctx);
    (value, sink.into_inner())
}

fn assert_one_op_contract_cause(label: &str, value: &Value, causes: &[UndefCause]) {
    assert!(value.is_undef(), "{label}: expected Undef, got {value:?}");
    assert_eq!(
        causes.len(),
        1,
        "{label}: expected exactly one undef cause, got {causes:?}"
    );
    assert!(
        matches!(
            causes[0],
            UndefCause::OpContractFailed {
                code: DiagnosticCode::OpContractViolation,
                ..
            }
        ),
        "{label}: expected OpContractFailed {{ OpContractViolation }}, got {causes:?}"
    );
}

fn assert_determined_without_cause(label: &str, value: &Value, causes: &[UndefCause]) {
    assert!(
        !value.is_undef(),
        "{label}: expected a determined value, got Undef"
    );
    assert!(
        causes.is_empty(),
        "{label}: expected an empty sink, got {causes:?}"
    );
}

fn assert_undef_without_cause(label: &str, value: &Value, causes: &[UndefCause]) {
    assert!(value.is_undef(), "{label}: expected Undef, got {value:?}");
    assert!(
        causes.is_empty(),
        "{label}: expected an empty sink, got {causes:?}"
    );
}

fn param_ids(names: &[&str]) -> Vec<(String, ValueCellId)> {
    names
        .iter()
        .map(|&n| (n.to_string(), ValueCellId::new("$lambda0.S", n)))
        .collect()
}

fn make_value_lambda(params: Vec<(String, ValueCellId)>, body: CompiledExpr) -> Value {
    Value::Lambda {
        params,
        body: Box::new(body),
        captures: ValueMap::new(),
    }
}

/// A lambda over `names` whose body is the literal `result`.
fn constant_lambda(names: &[&str], result: Value, result_type: Type) -> Value {
    make_value_lambda(param_ids(names), CompiledExpr::literal(result, result_type))
}

fn analytical_field(domain: Type, codomain: Type, lambda: Value) -> CompiledExpr {
    field_literal_expr(domain, codomain, FieldSourceKind::Analytical, lambda)
}

fn real() -> Type {
    Type::dimensionless_scalar()
}

fn point3() -> Type {
    Type::point3(real())
}

/// An Analytical `Point3 → Real` field: differentiable, but neither a vector
/// field nor a tensor field.
fn scalar_point3_field() -> CompiledExpr {
    analytical_field(
        point3(),
        real(),
        constant_lambda(&["x", "y", "z"], Value::Real(1.0), real()),
    )
}

/// A valid Analytical `Real → Real` field, `f(x) = x`.
fn identity_real_field() -> CompiledExpr {
    let params = param_ids(&["x"]);
    let body = CompiledExpr::value_ref(params[0].1.clone(), real());
    analytical_field(real(), real(), make_value_lambda(params, body))
}

fn pressure_matrix_type() -> Type {
    Type::Matrix {
        m: 3,
        n: 3,
        quantity: Box::new(Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        }),
    }
}

/// A valid Analytical `Point3 → Matrix3x3<Pressure>` field returning a constant tensor.
fn constant_stress_field() -> CompiledExpr {
    let lambda = constant_lambda(
        &["x", "y", "z"],
        uniaxial_stress_tensor(),
        pressure_matrix_type(),
    );
    analytical_field(point3(), pressure_matrix_type(), lambda)
}

// ── Field-op constructor intercepts ──────────────────────────────────────────

#[test]
fn gradient_of_a_non_field_records_one_cause() {
    let expr = std_call(
        "gradient",
        vec![CompiledExpr::literal(Value::Real(1.0), real())],
        real(),
    );
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause("gradient(Real)", &value, &causes);
}

#[test]
fn gradient_of_a_field_with_an_uncallable_lambda_slot_records_one_cause() {
    let field = analytical_field(real(), real(), Value::Real(10.0));
    let (value, causes) = eval_with_cause_sink(&std_call("gradient", vec![field], real()));
    assert_one_op_contract_cause("gradient(uncallable slot)", &value, &causes);
}

#[test]
fn differential_ops_of_an_unsupported_source_record_one_cause() {
    for op in ["divergence", "curl", "laplacian"] {
        let field = field_literal_expr(
            point3(),
            Type::vec3(real()),
            FieldSourceKind::VonMises,
            constant_lambda(&["x", "y", "z"], Value::Real(1.0), real()),
        );
        let (value, causes) = eval_with_cause_sink(&std_call(op, vec![field], real()));
        assert_one_op_contract_cause(&format!("{op}(VonMises source)"), &value, &causes);
    }
}

#[test]
fn divergence_of_a_scalar_field_records_one_cause() {
    let (value, causes) =
        eval_with_cause_sink(&std_call("divergence", vec![scalar_point3_field()], real()));
    assert_one_op_contract_cause("divergence(Point3 -> Real)", &value, &causes);
}

#[test]
fn curl_of_a_two_dimensional_field_records_one_cause() {
    let field = analytical_field(
        Type::point2(real()),
        Type::vec2(real()),
        constant_lambda(
            &["x", "y"],
            Value::Vector(vec![Value::Real(1.0), Value::Real(2.0)]),
            Type::vec2(real()),
        ),
    );
    let (value, causes) = eval_with_cause_sink(&std_call("curl", vec![field], real()));
    assert_one_op_contract_cause("curl(Point2 -> Vec2)", &value, &causes);
}

#[test]
fn laplacian_of_a_vector_field_records_one_cause() {
    let field = analytical_field(
        point3(),
        Type::vec3(real()),
        constant_lambda(
            &["x", "y", "z"],
            Value::Vector(vec![Value::Real(1.0), Value::Real(2.0), Value::Real(3.0)]),
            Type::vec3(real()),
        ),
    );
    let (value, causes) = eval_with_cause_sink(&std_call("laplacian", vec![field], real()));
    assert_one_op_contract_cause("laplacian(Point3 -> Vec3)", &value, &causes);
}

#[test]
fn stress_analysis_of_a_non_tensor_field_records_one_cause() {
    for op in ["von_mises", "principal_stresses", "max_shear"] {
        let (value, causes) =
            eval_with_cause_sink(&std_call(op, vec![scalar_point3_field()], real()));
        assert_one_op_contract_cause(&format!("{op}(Point3 -> Real)"), &value, &causes);
    }
}

#[test]
fn safety_factor_with_a_non_numeric_yield_records_one_cause() {
    let yield_strength = CompiledExpr::literal(Value::String("x".to_string()), Type::String);
    let expr = std_call(
        "safety_factor",
        vec![constant_stress_field(), yield_strength],
        real(),
    );
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause("safety_factor(field, String)", &value, &causes);
}

#[test]
fn gradient_of_a_valid_field_records_no_cause() {
    let (value, causes) =
        eval_with_cause_sink(&std_call("gradient", vec![identity_real_field()], real()));
    assert!(
        matches!(value, Value::Field { .. }),
        "expected a Field, got {value:?}"
    );
    assert_determined_without_cause("gradient(Real -> Real)", &value, &causes);
}

#[test]
fn von_mises_of_a_valid_stress_field_records_no_cause() {
    let (value, causes) = eval_with_cause_sink(&std_call(
        "von_mises",
        vec![constant_stress_field()],
        real(),
    ));
    assert!(
        matches!(value, Value::Field { .. }),
        "expected a Field, got {value:?}"
    );
    assert_determined_without_cause("von_mises(stress field)", &value, &causes);
}

// ── Eval-time refusals in `sample` and `match` ───────────────────────────────

/// `match <discriminant> { _ => <body> }`.
fn match_with_wildcard_arm(discriminant: CompiledExpr, body: Value) -> CompiledExpr {
    let arm = CompiledMatchArm {
        patterns: vec![CompiledPattern::Wildcard],
        body: CompiledExpr::literal(body, Type::Int),
    };
    CompiledExpr::match_expr(discriminant, vec![arm], Type::Int)
}

fn enum_literal() -> CompiledExpr {
    CompiledExpr::literal(
        Value::enum_unit("Shape", "Point"),
        reify_test_support::test_enum_type("Shape"),
    )
}

#[test]
fn sample_of_a_non_field_records_one_cause() {
    let expr = std_call("sample", vec![real_literal(1.0), real_literal(0.0)], real());
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause("sample(Real, Real)", &value, &causes);
}

#[test]
fn sample_of_a_field_with_an_unrecognised_lambda_slot_records_one_cause() {
    let field = analytical_field(real(), real(), Value::Real(10.0));
    let (value, causes) =
        eval_with_cause_sink(&std_call("sample", vec![field, real_literal(0.0)], real()));
    assert_one_op_contract_cause("sample(uncallable slot)", &value, &causes);
}

#[test]
fn match_on_a_non_enum_discriminant_records_one_cause() {
    let discriminant = CompiledExpr::literal(Value::Int(3), Type::Int);
    let expr = match_with_wildcard_arm(discriminant, Value::Int(0));
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause("match on Int", &value, &causes);
}

#[test]
fn sample_of_a_valid_field_records_no_cause() {
    let expr = std_call(
        "sample",
        vec![identity_real_field(), real_literal(2.5)],
        real(),
    );
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_eq!(value, Value::Real(2.5));
    assert_determined_without_cause("sample(Real -> Real)", &value, &causes);
}

#[test]
fn match_on_an_enum_discriminant_records_no_cause() {
    let expr = match_with_wildcard_arm(enum_literal(), Value::Int(0));
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_eq!(value, Value::Int(0));
    assert_determined_without_cause("match on enum", &value, &causes);
}

#[test]
fn sampling_a_field_whose_lambda_body_is_undef_records_no_cause() {
    let field = analytical_field(
        real(),
        real(),
        constant_lambda(&["x"], Value::Undef, real()),
    );
    let expr = std_call("sample", vec![field, real_literal(2.5)], real());
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_undef_without_cause("sample(x -> undef)", &value, &causes);
}

#[test]
fn match_whose_selected_arm_is_undef_records_no_cause() {
    let expr = match_with_wildcard_arm(enum_literal(), Value::Undef);
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_undef_without_cause("match on enum { _ => undef }", &value, &causes);
}

// ── At-point refusals inside derived-field sampling ──────────────────────────

/// `field` as a literal expression typed by its own domain and codomain.
fn field_expr(field: Value) -> CompiledExpr {
    let Value::Field {
        domain_type,
        codomain_type,
        ..
    } = &field
    else {
        panic!("expected a Field, got {field:?}");
    };
    let field_type = Type::Field {
        domain: Box::new(domain_type.clone()),
        codomain: Box::new(codomain_type.clone()),
    };
    CompiledExpr::literal(field, field_type)
}

/// Evaluate `op(inner)` without a sink, so the derived field's codomain is
/// stamped exactly as production stamps it, and return it as a literal.
fn derived_field(op: &str, inner: CompiledExpr) -> CompiledExpr {
    let values = ValueMap::new();
    let field = eval_expr(
        &std_call(op, vec![inner], real()),
        &EvalContext::simple(&values),
    );
    assert!(
        matches!(field, Value::Field { .. }),
        "{op}(inner) should construct a Field, got {field:?}"
    );
    field_expr(field)
}

fn point_literal() -> CompiledExpr {
    CompiledExpr::literal(
        Value::Point(vec![Value::Real(1.0), Value::Real(2.0), Value::Real(3.0)]),
        point3(),
    )
}

/// `sample(field, (1, 2, 3))`.
fn sample_at_point(field: CompiledExpr) -> CompiledExpr {
    std_call("sample", vec![field, point_literal()], real())
}

/// An Analytical field over `Point3` whose lambda takes TWO parameters, so its
/// arity matches neither the three coordinates nor a single point parameter.
fn two_param_point3_field(codomain: Type, result: Value) -> CompiledExpr {
    let lambda = constant_lambda(&["x", "y"], result, codomain.clone());
    analytical_field(point3(), codomain, lambda)
}

#[test]
fn sampling_a_derived_field_of_a_mismatched_arity_lambda_records_one_cause() {
    let vector = Value::Vector(vec![Value::Real(1.0), Value::Real(2.0), Value::Real(3.0)]);
    let cases = [
        ("gradient", real(), Value::Real(1.0)),
        ("laplacian", real(), Value::Real(1.0)),
        ("divergence", Type::vec3(real()), vector.clone()),
        ("curl", Type::vec3(real()), vector),
    ];
    for (op, codomain, result) in cases {
        let field = derived_field(op, two_param_point3_field(codomain, result));
        let (value, causes) = eval_with_cause_sink(&sample_at_point(field));
        assert_one_op_contract_cause(&format!("sample({op}(2-param lambda))"), &value, &causes);
    }
}

#[test]
fn sampling_a_safety_factor_field_whose_slot_is_not_a_field_yield_pair_records_one_cause() {
    let field = field_literal_expr(
        point3(),
        real(),
        FieldSourceKind::SafetyFactor,
        Value::Real(1.0),
    );
    let (value, causes) = eval_with_cause_sink(&sample_at_point(field));
    assert_one_op_contract_cause("sample(SafetyFactor over Real slot)", &value, &causes);
}

#[test]
fn sampling_the_gradient_of_a_matching_arity_lambda_records_no_cause() {
    let params = param_ids(&["x", "y", "z"]);
    let coord = |i: usize| CompiledExpr::value_ref(params[i].1.clone(), real());
    let sum = CompiledExpr::binop(
        BinOp::Add,
        CompiledExpr::binop(BinOp::Add, coord(0), coord(1), real()),
        coord(2),
        real(),
    );
    let inner = analytical_field(point3(), real(), make_value_lambda(params.clone(), sum));
    let field = derived_field("gradient", inner);
    let (value, causes) = eval_with_cause_sink(&sample_at_point(field));
    assert!(
        matches!(value, Value::Vector(_)),
        "expected a Vector, got {value:?}"
    );
    assert_determined_without_cause("sample(gradient(x + y + z))", &value, &causes);
}

#[test]
fn sampling_the_gradient_of_a_lambda_whose_body_is_undef_records_no_cause() {
    let lambda = constant_lambda(&["x", "y", "z"], Value::Undef, real());
    let field = derived_field("gradient", analytical_field(point3(), real(), lambda));
    let (value, causes) = eval_with_cause_sink(&sample_at_point(field));
    assert_undef_without_cause("sample(gradient((x, y, z) -> undef))", &value, &causes);
}

// ── Undetermined fields and the remaining sampling refusals ──────────────────

/// A `Value::Field` whose lambda slot is `slot`.
fn field_value(domain: Type, codomain: Type, source: FieldSourceKind, slot: Value) -> Value {
    Value::Field {
        domain_type: domain,
        codomain_type: codomain,
        source,
        lambda: Arc::new(slot),
    }
}

/// A Field whose lambda slot is Undef: the shape reify-eval's `elaborate_field`
/// builds when it cannot determine a field's backing. It is not `Value::Undef`,
/// so it passes the strict undef-arg short-circuit, yet its Undef is propagated.
fn undetermined_field(codomain: Type) -> Value {
    field_value(point3(), codomain, FieldSourceKind::Sampled, Value::Undef)
}

#[test]
fn field_ops_of_an_undetermined_field_record_no_cause() {
    let tensor = pressure_matrix_type();
    let undetermined = |codomain: Type| field_expr(undetermined_field(codomain));
    let cases = [
        ("sample", vec![undetermined(real()), point_literal()]),
        ("gradient", vec![undetermined(real())]),
        ("divergence", vec![undetermined(Type::vec3(real()))]),
        ("curl", vec![undetermined(Type::vec3(real()))]),
        ("laplacian", vec![undetermined(real())]),
        ("von_mises", vec![undetermined(tensor.clone())]),
        ("principal_stresses", vec![undetermined(tensor.clone())]),
        ("max_shear", vec![undetermined(tensor.clone())]),
        (
            "safety_factor",
            vec![undetermined(tensor), real_literal(250e6)],
        ),
    ];
    for (op, args) in cases {
        let (value, causes) = eval_with_cause_sink(&std_call(op, args, real()));
        assert_undef_without_cause(&format!("{op}(undetermined field)"), &value, &causes);
    }
}

#[test]
fn sampling_an_analysis_wrapper_over_an_undetermined_slot_records_no_cause() {
    let inner = undetermined_field(pressure_matrix_type());
    let cases = [
        (FieldSourceKind::VonMises, inner.clone()),
        (FieldSourceKind::PrincipalStresses, inner.clone()),
        (FieldSourceKind::MaxShear, inner.clone()),
        (
            FieldSourceKind::SafetyFactor,
            Value::List(vec![inner, Value::Real(250e6)]),
        ),
        (FieldSourceKind::VonMises, Value::Undef),
        (FieldSourceKind::SafetyFactor, Value::Undef),
    ];
    for (source, slot) in cases {
        let label = format!("sample({source:?} over {slot:?})");
        let wrapper = field_value(point3(), real(), source, slot);
        let (value, causes) = eval_with_cause_sink(&sample_at_point(field_expr(wrapper)));
        assert_undef_without_cause(&label, &value, &causes);
    }
}

#[test]
fn sampling_an_analysis_wrapper_without_a_tensor_backing_records_one_cause() {
    let cases = [
        (FieldSourceKind::VonMises, Value::Real(1.0)),
        (FieldSourceKind::PrincipalStresses, Value::Real(1.0)),
        (FieldSourceKind::MaxShear, Value::Real(1.0)),
        (
            FieldSourceKind::SafetyFactor,
            Value::List(vec![Value::Real(1.0), Value::Real(250e6)]),
        ),
    ];
    for (source, slot) in cases {
        let label = format!("sample({source:?} over {slot:?})");
        let wrapper = field_value(point3(), real(), source, slot);
        let (value, causes) = eval_with_cause_sink(&sample_at_point(field_expr(wrapper)));
        assert_one_op_contract_cause(&label, &value, &causes);
    }
}

#[test]
fn sampling_a_grid_safety_factor_with_a_non_numeric_yield_records_one_cause() {
    let grid = sampled_field_1d("stress", vec![0.0, 1.0], vec![0.0, 1.0]);
    let slot = Value::List(vec![grid, Value::String("x".to_string())]);
    let wrapper = field_value(real(), real(), FieldSourceKind::SafetyFactor, slot);
    let expr = std_call(
        "sample",
        vec![field_expr(wrapper), real_literal(0.5)],
        real(),
    );
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause(
        "sample(SafetyFactor over a grid, String yield)",
        &value,
        &causes,
    );
}

#[test]
fn sampling_a_field_of_a_mismatched_arity_lambda_records_one_cause() {
    let tensor_lambda = constant_lambda(
        &["x", "y"],
        uniaxial_stress_tensor(),
        pressure_matrix_type(),
    );
    let stress = analytical_field(point3(), pressure_matrix_type(), tensor_lambda);
    let cases = [
        (
            "sample(2-param lambda)",
            two_param_point3_field(real(), Value::Real(1.0)),
        ),
        (
            "sample(von_mises(2-param lambda))",
            derived_field("von_mises", stress),
        ),
    ];
    for (label, field) in cases {
        let (value, causes) = eval_with_cause_sink(&sample_at_point(field));
        assert_one_op_contract_cause(label, &value, &causes);
    }
}

#[test]
fn sampling_a_point3_field_in_either_calling_convention_records_no_cause() {
    let one_point_param = analytical_field(
        point3(),
        real(),
        constant_lambda(&["p"], Value::Real(1.0), real()),
    );
    let cases = [
        ("sample(one point parameter)", one_point_param),
        ("sample(three coordinates)", scalar_point3_field()),
    ];
    for (label, field) in cases {
        let (value, causes) = eval_with_cause_sink(&sample_at_point(field));
        assert_eq!(value, Value::Real(1.0), "{label}");
        assert_determined_without_cause(label, &value, &causes);
    }
}

#[test]
fn sampling_a_composition_whose_inner_sample_is_undef_records_no_cause() {
    let outer = field_value(
        point3(),
        real(),
        FieldSourceKind::Analytical,
        constant_lambda(&["x", "y", "z"], Value::Real(1.0), real()),
    );
    let inner = field_value(
        point3(),
        point3(),
        FieldSourceKind::Analytical,
        constant_lambda(&["p"], Value::Undef, point3()),
    );
    let composed = field_value(
        point3(),
        real(),
        FieldSourceKind::Composed,
        Value::List(vec![outer, inner]),
    );
    let (value, causes) = eval_with_cause_sink(&sample_at_point(field_expr(composed)));
    assert_undef_without_cause("sample(f . (p -> undef))", &value, &causes);
}
