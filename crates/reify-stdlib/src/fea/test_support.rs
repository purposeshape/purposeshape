//! Fixture builders that more than one fea group's tests use. A helper with
//! a single consumer group stays in that group's test module.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use reify_core::{DimensionVector, Type};
use reify_ir::{
    FieldSourceKind, InterpolationKind, PersistentMap, SampledField, SampledGridKind,
    StructureInstanceData, Value,
};

/// Construct a 1-D `SampledField` from per-axis grid coords and data.
pub(super) fn make_sampled_1d(name: &str, axis: Vec<f64>, data: Vec<f64>) -> SampledField {
    let bounds_min = vec![*axis.first().expect("axis must be non-empty")];
    let bounds_max = vec![*axis.last().expect("axis must be non-empty")];
    let spacing = if axis.len() >= 2 {
        vec![axis[1] - axis[0]]
    } else {
        vec![1.0]
    };
    SampledField {
        name: name.to_string(),
        kind: SampledGridKind::Regular1D,
        bounds_min,
        bounds_max,
        spacing,
        axis_grids: vec![axis],
        interpolation: InterpolationKind::Linear,
        data,
        oob_emitted: AtomicBool::new(false),
    }
}

/// Construct a 1-D `SampledField` carrying a 3×3 tensor codomain.
/// `tensors` is a list of per-grid-point row-major 9-float windows
/// (one window per axis grid point; `tensors.len() == axis.len()`).
/// The resulting `SampledField.data` has length `axis.len() * 9` —
/// the stride-9 layout established locally for envelope_von_mises /
/// envelope_max_principal in step-4 / step-6.
pub(super) fn make_sampled_tensor_3x3_1d(
    name: &str,
    axis: Vec<f64>,
    tensors: Vec<[f64; 9]>,
) -> SampledField {
    assert_eq!(
        tensors.len(),
        axis.len(),
        "tensor count must match axis grid point count"
    );
    let mut data: Vec<f64> = Vec::with_capacity(axis.len() * 9);
    for t in &tensors {
        data.extend_from_slice(t);
    }
    // Reuse make_sampled_1d's grid-metadata derivation so the bounds /
    // spacing handling stays single-sourced. The only difference is the
    // data length — make_sampled_1d does not enforce data.len() ==
    // axis.len(), so it accepts our stride-9 buffer unchanged.
    make_sampled_1d(name, axis, data)
}

/// Construct a 1-D `SampledField` carrying a Vector3 codomain.
/// `vectors` is a list of per-grid-point [x, y, z] triples (one per
/// axis grid point). The resulting `SampledField.data` has length
/// `axis.len() * 3` — the stride-3 layout established locally for
/// envelope_displacement_magnitude in step-8.
pub(super) fn make_sampled_vector3_1d(name: &str, axis: Vec<f64>, vectors: Vec<[f64; 3]>) -> SampledField {
    assert_eq!(
        vectors.len(),
        axis.len(),
        "vector count must match axis grid point count"
    );
    let mut data: Vec<f64> = Vec::with_capacity(axis.len() * 3);
    for v in &vectors {
        data.extend_from_slice(v);
    }
    make_sampled_1d(name, axis, data)
}

/// Wrap a `SampledField` in a `Value::Field { source: Sampled, .. }`.
pub(super) fn wrap_sampled_field(sf: SampledField, domain: Type, codomain: Type) -> Value {
    Value::Field {
        domain_type: domain,
        codomain_type: codomain,
        source: FieldSourceKind::Sampled,
        lambda: Arc::new(Value::SampledField(sf)),
    }
}

/// Build a `Value::Map` from `(case_name, Value::Field)` pairs.
pub(super) fn make_envelope_map(cases: &[(&str, Value)]) -> Value {
    let mut map = BTreeMap::new();
    for (name, field) in cases {
        map.insert(Value::String((*name).to_string()), field.clone());
    }
    Value::Map(map)
}

/// Helper: extract the inner SampledField from a Sampled Value::Field.
pub(super) fn extract_sampled(v: &Value) -> &SampledField {
    match v {
        Value::Field {
            source: FieldSourceKind::Sampled,
            lambda,
            ..
        } => match lambda.as_ref() {
            Value::SampledField(sf) => sf,
            _ => panic!("expected SampledField in Sampled lambda slot"),
        },
        _ => panic!("expected Sampled Value::Field, got {:?}", v),
    }
}

/// Build a minimal fixture `ElasticResult`-shaped Map for case values.
///
/// Field values are placeholders (Int(0) / Bool / Real) sufficient to
/// distinguish cases by value in assertions; the exact field semantics
/// don't matter for `case_names` / `result_for` tests.
pub(super) fn make_fixture_elastic_result(iterations: i64) -> Value {
    let mut m = BTreeMap::new();
    m.insert(Value::String("displacement".to_string()), Value::Real(0.0));
    m.insert(Value::String("stress".to_string()), Value::Real(0.0));
    m.insert(Value::String("max_von_mises".to_string()), Value::Real(0.0));
    m.insert(Value::String("converged".to_string()), Value::Bool(true));
    m.insert(
        Value::String("iterations".to_string()),
        Value::Int(iterations),
    );
    Value::Map(m)
}

/// Build a fixture `ElasticResult`-shaped Map with Field-typed
/// displacement and stress fields. Used by linear_combine tests.
///
/// Unlike `make_fixture_elastic_result` (which uses Value::Real(0.0)
/// placeholders), this variant accepts actual Field-typed Values for
/// displacement and stress — required for linear_combine which reads
/// and arithmetic-combines those Fields.
pub(super) fn make_fixture_elastic_result_with_fields(displacement: Value, stress: Value) -> Value {
    let mut m = BTreeMap::new();
    m.insert(Value::String("displacement".to_string()), displacement);
    m.insert(Value::String("stress".to_string()), stress);
    m.insert(Value::String("max_von_mises".to_string()), Value::Real(0.0));
    m.insert(Value::String("converged".to_string()), Value::Bool(true));
    m.insert(Value::String("iterations".to_string()), Value::Int(0));
    Value::Map(m)
}

/// Build a fixture `ElasticResult`-shaped `Value::StructureInstance` with
/// Field-typed displacement and stress fields. Parallel to
/// `make_fixture_elastic_result_with_fields` but emits
/// `Value::StructureInstance` — matching the shape that `solve_load_cases`
/// (task 4088, `compute_targets::multi_case::solve_multi_case_trampoline`)
/// emits for each per-case result at
/// runtime.
pub(super) fn make_elastic_result_si_with_fields(displacement: Value, stress: Value) -> Value {
    let fields: PersistentMap<String, Value> = [
        ("displacement".to_string(), displacement),
        ("stress".to_string(), stress),
        ("max_von_mises".to_string(), Value::Real(0.0)),
        ("converged".to_string(), Value::Bool(true)),
        ("iterations".to_string(), Value::Int(0)),
    ]
    .into_iter()
    .collect();
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        "ElasticResult",
        fields,
    )))
}

pub(super) fn approx_eq_slice(a: &[f64], b: &[f64], tol: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() <= tol)
}

/// Build a 3-vector displacement field with the right codomain and
/// a stride-3 buffer matching the given grid count.
pub(super) fn make_valid_displacement_field_v3(grid: &[f64]) -> Value {
    let length = Type::Scalar {
        dimension: DimensionVector::LENGTH,
    };
    let vector_codomain = Type::Vector {
        n: 3,
        quantity: Box::new(length),
    };
    let vectors: Vec<[f64; 3]> = grid.iter().map(|_| [1.0, 0.0, 0.0]).collect();
    wrap_sampled_field(
        make_sampled_vector3_1d("valid_disp", grid.to_vec(), vectors),
        Type::dimensionless_scalar(),
        vector_codomain,
    )
}
