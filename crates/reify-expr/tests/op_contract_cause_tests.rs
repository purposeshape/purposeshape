//! A determined op-contract refusal records exactly one undef cause.
//!
//! Every test evaluates through the public seam — `eval_expr` with an
//! undef-cause sink attached — and checks that an operator which refuses
//! fully determined inputs yields `Value::Undef` together with exactly one
//! `UndefCause::OpContractFailed { code: OpContractViolation }`. The negative
//! controls give valid inputs and expect a determined value and an empty sink.

use std::cell::RefCell;
use std::sync::Arc;

use reify_core::{ContentHash, DiagnosticCode, DimensionVector, Type, ValueCellId};
use reify_expr::{EvalContext, eval_expr};
use reify_ir::{
    BinOp, CompiledExpr, CompiledExprKind, CompiledMatchArm, CompiledPattern, FieldSourceKind,
    ResolvedFunction, UndefCause, Value, ValueMap,
};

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

/// A stdlib `FunctionCall`. The field-op intercepts never read the call's
/// result type, so a placeholder is used.
fn call(name: &str, args: Vec<CompiledExpr>) -> CompiledExpr {
    CompiledExpr {
        kind: CompiledExprKind::FunctionCall {
            function: ResolvedFunction {
                name: name.to_string(),
                qualified_name: format!("std::{name}"),
            },
            args,
        },
        result_type: Type::dimensionless_scalar(),
        content_hash: ContentHash::of(name.as_bytes()),
    }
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

/// A `Value::Field` literal expression with the given source and lambda slot.
fn field_literal(
    domain: Type,
    codomain: Type,
    source: FieldSourceKind,
    lambda: Value,
) -> CompiledExpr {
    let field = Value::Field {
        domain_type: domain.clone(),
        codomain_type: codomain.clone(),
        source,
        lambda: Arc::new(lambda),
    };
    let field_type = Type::Field {
        domain: Box::new(domain),
        codomain: Box::new(codomain),
    };
    CompiledExpr::literal(field, field_type)
}

fn analytical_field(domain: Type, codomain: Type, lambda: Value) -> CompiledExpr {
    field_literal(domain, codomain, FieldSourceKind::Analytical, lambda)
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

/// A uniaxial 3×3 stress tensor with PRESSURE-dimensioned elements.
fn uniaxial_stress_tensor() -> Value {
    let row = |values: [f64; 3]| {
        Value::Tensor(
            values
                .iter()
                .map(|&v| Value::Scalar {
                    si_value: v,
                    dimension: DimensionVector::PRESSURE,
                })
                .collect(),
        )
    };
    Value::Tensor(vec![
        row([100e6, 0.0, 0.0]),
        row([0.0, 0.0, 0.0]),
        row([0.0, 0.0, 0.0]),
    ])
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
    let expr = call(
        "gradient",
        vec![CompiledExpr::literal(Value::Real(1.0), real())],
    );
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause("gradient(Real)", &value, &causes);
}

#[test]
fn gradient_of_a_field_with_an_uncallable_lambda_slot_records_one_cause() {
    let field = analytical_field(real(), real(), Value::Real(10.0));
    let (value, causes) = eval_with_cause_sink(&call("gradient", vec![field]));
    assert_one_op_contract_cause("gradient(uncallable slot)", &value, &causes);
}

#[test]
fn differential_ops_of_an_unsupported_source_record_one_cause() {
    for op in ["divergence", "curl", "laplacian"] {
        let field = field_literal(
            point3(),
            Type::vec3(real()),
            FieldSourceKind::VonMises,
            constant_lambda(&["x", "y", "z"], Value::Real(1.0), real()),
        );
        let (value, causes) = eval_with_cause_sink(&call(op, vec![field]));
        assert_one_op_contract_cause(&format!("{op}(VonMises source)"), &value, &causes);
    }
}

#[test]
fn divergence_of_a_scalar_field_records_one_cause() {
    let (value, causes) = eval_with_cause_sink(&call("divergence", vec![scalar_point3_field()]));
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
    let (value, causes) = eval_with_cause_sink(&call("curl", vec![field]));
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
    let (value, causes) = eval_with_cause_sink(&call("laplacian", vec![field]));
    assert_one_op_contract_cause("laplacian(Point3 -> Vec3)", &value, &causes);
}

#[test]
fn stress_analysis_of_a_non_tensor_field_records_one_cause() {
    for op in ["von_mises", "principal_stresses", "max_shear"] {
        let (value, causes) = eval_with_cause_sink(&call(op, vec![scalar_point3_field()]));
        assert_one_op_contract_cause(&format!("{op}(Point3 -> Real)"), &value, &causes);
    }
}

#[test]
fn safety_factor_with_a_non_numeric_yield_records_one_cause() {
    let yield_strength = CompiledExpr::literal(Value::String("x".to_string()), Type::String);
    let expr = call(
        "safety_factor",
        vec![constant_stress_field(), yield_strength],
    );
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause("safety_factor(field, String)", &value, &causes);
}

#[test]
fn gradient_of_a_valid_field_records_no_cause() {
    let (value, causes) = eval_with_cause_sink(&call("gradient", vec![identity_real_field()]));
    assert!(
        matches!(value, Value::Field { .. }),
        "expected a Field, got {value:?}"
    );
    assert_determined_without_cause("gradient(Real -> Real)", &value, &causes);
}

#[test]
fn von_mises_of_a_valid_stress_field_records_no_cause() {
    let (value, causes) = eval_with_cause_sink(&call("von_mises", vec![constant_stress_field()]));
    assert!(
        matches!(value, Value::Field { .. }),
        "expected a Field, got {value:?}"
    );
    assert_determined_without_cause("von_mises(stress field)", &value, &causes);
}

// ── Eval-time refusals in `sample` and `match` ───────────────────────────────

fn real_literal(v: f64) -> CompiledExpr {
    CompiledExpr::literal(Value::Real(v), real())
}

/// `match <discriminant> { _ => 0 }`.
fn match_with_wildcard_arm(discriminant: CompiledExpr) -> CompiledExpr {
    let arm = CompiledMatchArm {
        patterns: vec![CompiledPattern::Wildcard],
        body: CompiledExpr::literal(Value::Int(0), Type::Int),
    };
    CompiledExpr::match_expr(discriminant, vec![arm], Type::Int)
}

#[test]
fn sample_of_a_non_field_records_one_cause() {
    let expr = call("sample", vec![real_literal(1.0), real_literal(0.0)]);
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_one_op_contract_cause("sample(Real, Real)", &value, &causes);
}

#[test]
fn sample_of_a_field_with_an_unrecognised_lambda_slot_records_one_cause() {
    let field = analytical_field(real(), real(), Value::Real(10.0));
    let (value, causes) = eval_with_cause_sink(&call("sample", vec![field, real_literal(0.0)]));
    assert_one_op_contract_cause("sample(uncallable slot)", &value, &causes);
}

#[test]
fn match_on_a_non_enum_discriminant_records_one_cause() {
    let discriminant = CompiledExpr::literal(Value::Int(3), Type::Int);
    let (value, causes) = eval_with_cause_sink(&match_with_wildcard_arm(discriminant));
    assert_one_op_contract_cause("match on Int", &value, &causes);
}

#[test]
fn sample_of_a_valid_field_records_no_cause() {
    let expr = call("sample", vec![identity_real_field(), real_literal(2.5)]);
    let (value, causes) = eval_with_cause_sink(&expr);
    assert_eq!(value, Value::Real(2.5));
    assert_determined_without_cause("sample(Real -> Real)", &value, &causes);
}

#[test]
fn match_on_an_enum_discriminant_records_no_cause() {
    let discriminant = CompiledExpr::literal(
        Value::enum_unit("Shape", "Point"),
        Type::Enum("Shape".to_string()),
    );
    let (value, causes) = eval_with_cause_sink(&match_with_wildcard_arm(discriminant));
    assert_eq!(value, Value::Int(0));
    assert_determined_without_cause("match on enum", &value, &causes);
}

// ── At-point refusals inside derived-field sampling ──────────────────────────

/// Evaluate `op(inner)` without a sink, so the derived field's codomain is
/// stamped exactly as production stamps it, and return it as a literal.
fn derived_field(op: &str, inner: CompiledExpr) -> CompiledExpr {
    let values = ValueMap::new();
    let field = eval_expr(&call(op, vec![inner]), &EvalContext::simple(&values));
    let Value::Field {
        domain_type,
        codomain_type,
        ..
    } = &field
    else {
        panic!("{op}(inner) should construct a Field, got {field:?}");
    };
    let field_type = Type::Field {
        domain: Box::new(domain_type.clone()),
        codomain: Box::new(codomain_type.clone()),
    };
    CompiledExpr::literal(field, field_type)
}

fn point_literal() -> CompiledExpr {
    CompiledExpr::literal(
        Value::Point(vec![Value::Real(1.0), Value::Real(2.0), Value::Real(3.0)]),
        point3(),
    )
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
        let (value, causes) = eval_with_cause_sink(&call("sample", vec![field, point_literal()]));
        assert_one_op_contract_cause(&format!("sample({op}(2-param lambda))"), &value, &causes);
    }
}

#[test]
fn sampling_a_safety_factor_field_whose_slot_is_not_a_field_yield_pair_records_one_cause() {
    let field = field_literal(
        point3(),
        real(),
        FieldSourceKind::SafetyFactor,
        Value::Real(1.0),
    );
    let (value, causes) = eval_with_cause_sink(&call("sample", vec![field, point_literal()]));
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
    let (value, causes) = eval_with_cause_sink(&call("sample", vec![field, point_literal()]));
    assert!(
        matches!(value, Value::Vector(_)),
        "expected a Vector, got {value:?}"
    );
    assert_determined_without_cause("sample(gradient(x + y + z))", &value, &causes);
}
