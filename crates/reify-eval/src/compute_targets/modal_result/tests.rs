use reify_core::DimensionVector;
use reify_ir::{PersistentMap, Value};
use reify_test_support::result_parity::key_set_parity;

use super::{ModalResultParts, ModeParts, build_modal_result, build_mode};

/// A free-vibration (FEA) mode: every field computed.
fn fea_mode() -> ModeParts {
    ModeParts {
        frequency_hz: 12.5,
        shape: Some(vec![[0.0, 0.1, 0.2], [0.3, 0.4, 0.5], [0.6, 0.7, 0.8]]),
        participation_mass: Some(0.75),
        damping_ratio: 0.02,
    }
}

/// A lumped mechanism mode: no per-node shape, no participation mass.
fn mechanism_mode() -> ModeParts {
    ModeParts {
        frequency_hz: 3.0,
        shape: None,
        participation_mass: None,
        damping_ratio: 0.0,
    }
}

fn fea_result_parts() -> ModalResultParts {
    ModalResultParts {
        modes: vec![fea_mode(), fea_mode()],
        boundary_conditions: Value::List(vec![Value::String("x_min".to_string())]),
        damping: Value::Real(0.5),
        mass_matrix_norm: 1.5,
        stiffness_matrix_norm: 2.5e9,
    }
}

fn mechanism_result_parts() -> ModalResultParts {
    ModalResultParts {
        modes: vec![mechanism_mode(), mechanism_mode()],
        boundary_conditions: Value::Undef,
        damping: Value::Undef,
        mass_matrix_norm: 2.1,
        stiffness_matrix_norm: 5.1e4,
    }
}

/// The fields of `value`, which must be a `type_name` structure instance.
fn fields_of<'a>(value: &'a Value, type_name: &str) -> &'a PersistentMap<String, Value> {
    match value {
        Value::StructureInstance(data) if data.type_name == type_name => &data.fields,
        other => panic!("expected a {type_name} instance, got {other:?}"),
    }
}

#[test]
fn build_mode_writes_an_fea_shaped_mode() {
    let mode = build_mode(fea_mode());
    let fields = fields_of(&mode, "Mode");
    assert_eq!(
        fields.get("frequency"),
        Some(&Value::Scalar {
            si_value: 12.5,
            dimension: DimensionVector::FREQUENCY,
        })
    );
    let node = |xyz: [f64; 3]| Value::Vector(xyz.map(Value::Real).to_vec());
    assert_eq!(
        fields.get("shape"),
        Some(&Value::List(vec![
            node([0.0, 0.1, 0.2]),
            node([0.3, 0.4, 0.5]),
            node([0.6, 0.7, 0.8]),
        ]))
    );
    assert_eq!(fields.get("participation_mass"), Some(&Value::Real(0.75)));
    assert_eq!(fields.get("damping_ratio"), Some(&Value::Real(0.02)));
}

#[test]
fn build_mode_writes_an_uncomputed_shape_and_participation_mass_as_undef() {
    let mode = build_mode(mechanism_mode());
    let fields = fields_of(&mode, "Mode");
    assert_eq!(fields.get("shape"), Some(&Value::Undef));
    assert_eq!(fields.get("participation_mass"), Some(&Value::Undef));
    assert_eq!(fields.get("damping_ratio"), Some(&Value::Real(0.0)));
}

#[test]
fn build_modal_result_writes_every_field() {
    let parts = fea_result_parts();
    let expected_modes: Vec<Value> = parts.modes.iter().cloned().map(build_mode).collect();
    let (boundary_conditions, damping) = (parts.boundary_conditions.clone(), parts.damping.clone());
    let result = build_modal_result(parts);
    let fields = fields_of(&result, "ModalResult");
    assert_eq!(fields.get("modes"), Some(&Value::List(expected_modes)));
    assert_eq!(
        fields.get("boundary_conditions"),
        Some(&boundary_conditions)
    );
    assert_eq!(fields.get("damping"), Some(&damping));
    assert_eq!(fields.get("mass_matrix_norm"), Some(&Value::Real(1.5)));
    assert_eq!(
        fields.get("stiffness_matrix_norm"),
        Some(&Value::Real(2.5e9))
    );
    assert_eq!(fields.get("topology"), Some(&Value::Undef));
}

#[test]
fn build_modal_result_part_is_the_zero_field_part_placeholder() {
    let result = build_modal_result(mechanism_result_parts());
    let part = fields_of(&result, "ModalResult")
        .get("part")
        .expect("ModalResult writes part");
    assert!(
        fields_of(part, "Part").is_empty(),
        "the #7097 Part placeholder is zero-field; got {part:?}"
    );
}

/// PRD §4 C4 / §5 T9: with production-shaped parts, the builders write exactly
/// the fields `std.modal.analysis` declares, `topology` admitted only by the
/// interim undeclared-write list (#7097).
#[test]
fn built_modal_results_write_exactly_the_declared_fields() {
    let engine = reify_test_support::make_engine();
    let registry = engine.structure_registry();
    for (shape, parts) in [
        ("FEA-shaped", fea_result_parts()),
        ("mechanism-shaped", mechanism_result_parts()),
    ] {
        let result = build_modal_result(parts);
        assert_eq!(
            key_set_parity(registry, &result),
            Ok(()),
            "{shape} ModalResult"
        );
        let Some(Value::List(modes)) = fields_of(&result, "ModalResult").get("modes") else {
            panic!("{shape} ModalResult.modes must be a List");
        };
        for (i, mode) in modes.iter().enumerate() {
            assert_eq!(key_set_parity(registry, mode), Ok(()), "{shape} modes[{i}]");
        }
    }
}
