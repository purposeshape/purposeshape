use reify_core::DimensionVector;
use reify_ir::field_disposition::FieldDispositionDeclaration;
use reify_ir::{PersistentMap, Value};
use reify_test_support::result_parity::{disposition_partition, key_set_parity};

use super::test_support::assert_modal_result_parity;
use super::{
    FREE_VIBRATION_MODAL_RESULT_DISPOSITIONS, FREE_VIBRATION_MODE_DISPOSITIONS,
    MECHANISM_MODAL_MODAL_RESULT_DISPOSITIONS, MECHANISM_MODAL_MODE_DISPOSITIONS,
    MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE, ModalResultParts, ModeParts, build_modal_result,
    build_mode, decode_modal_result_modes,
};
use crate::compute_targets::stdlib_inputs::{DecodeFailure, DecodeStdlibInput, InputDecodeError};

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
/// the fields `std.modal.analysis` declares, `topology` admitted only by its
/// registry entry, [`MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE`] (#7097).
#[test]
fn built_modal_results_write_exactly_the_declared_fields() {
    assert_modal_result_parity(&build_modal_result(fea_result_parts()));
    assert_modal_result_parity(&build_modal_result(mechanism_result_parts()));
}

/// PVAC C1′-2: `ModalResult.topology`, which [`build_modal_result`] writes and
/// `std.modal.analysis` does not declare, is admitted only by its registry
/// entry beside the builder.
#[test]
fn the_topology_undeclared_write_is_admitted_only_by_its_registry_entry() {
    let engine = reify_test_support::make_engine();
    let registry = engine.structure_registry();
    let result = build_modal_result(fea_result_parts());
    let mismatch = key_set_parity(registry, &result, &[])
        .expect_err("with no registry entry passed, topology is an undeclared write");
    assert_eq!(mismatch.undeclared_written, ["topology"], "{mismatch:?}");
    assert_eq!(
        key_set_parity(registry, &result, &[MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE]),
        Ok(())
    );
}

/// `value`, a structure instance, with `field` set to `to`, or removed for `None`.
fn with_field(value: Value, field: &str, to: Option<Value>) -> Value {
    let Value::StructureInstance(mut data) = value else {
        panic!("expected a structure instance, got {value:?}");
    };
    match to {
        Some(to) => data.fields.insert(field.to_string(), to),
        None => data.fields.remove(&field.to_string()),
    }
    Value::StructureInstance(data)
}

#[test]
fn mode_decode_inverts_build_mode() {
    for parts in [fea_mode(), mechanism_mode()] {
        assert_eq!(ModeParts::decode(&build_mode(parts.clone())), Ok(parts));
    }
}

#[test]
fn modal_result_modes_decode_to_the_built_mode_parts() {
    for parts in [fea_result_parts(), mechanism_result_parts()] {
        let modes = parts.modes.clone();
        assert_eq!(
            decode_modal_result_modes(&build_modal_result(parts)),
            Ok(modes)
        );
    }
}

#[test]
fn a_mode_without_participation_mass_is_missing() {
    let mode = with_field(build_mode(fea_mode()), "participation_mass", None);
    assert_eq!(
        ModeParts::decode(&mode),
        Err(InputDecodeError::new(
            "Mode",
            Some("participation_mass"),
            DecodeFailure::Missing
        ))
    );
}

#[test]
fn a_defined_non_list_shape_is_the_wrong_shape() {
    let mode = with_field(build_mode(fea_mode()), "shape", Some(Value::Real(1.0)));
    let err = ModeParts::decode(&mode).expect_err("a Real shape is not a list of Vector3");
    assert_eq!((err.input, err.field), ("Mode", Some("shape")));
    assert!(
        matches!(err.failure, DecodeFailure::WrongShape { .. }),
        "{err:?}"
    );
}

#[test]
fn a_non_structure_mode_entry_is_not_a_structure() {
    let modal_result = with_field(
        build_modal_result(fea_result_parts()),
        "modes",
        Some(Value::List(vec![Value::Real(1.0)])),
    );
    let err = decode_modal_result_modes(&modal_result).expect_err("a Real is not a Mode");
    assert_eq!((err.input, err.field), ("Mode", None));
    assert!(
        matches!(err.failure, DecodeFailure::NotAStructure { .. }),
        "{err:?}"
    );
}

#[test]
fn an_undef_frequency_is_unresolved() {
    let mode = with_field(build_mode(fea_mode()), "frequency", Some(Value::Undef));
    let err = ModeParts::decode(&mode).expect_err("an Undef frequency has not resolved");
    assert!(err.is_unresolved(), "{err:?}");
}

/// Every field-disposition declaration of the modal builders: `ModalResult`
/// and `Mode`, for each producer that builds them.
const MODAL_DISPOSITIONS: [FieldDispositionDeclaration; 4] = [
    FREE_VIBRATION_MODAL_RESULT_DISPOSITIONS,
    FREE_VIBRATION_MODE_DISPOSITIONS,
    MECHANISM_MODAL_MODAL_RESULT_DISPOSITIONS,
    MECHANISM_MODAL_MODE_DISPOSITIONS,
];

#[test]
fn every_modal_disposition_declaration_partitions_its_structure() {
    let engine = reify_test_support::make_engine();
    for decl in &MODAL_DISPOSITIONS {
        assert_eq!(
            disposition_partition(engine.structure_registry(), decl),
            Ok(()),
            "the {} declaration for {}",
            decl.producer,
            decl.structure
        );
    }
}

#[test]
fn every_modal_disposition_declaration_names_a_registered_producer() {
    let mut engine = crate::Engine::new(
        crate::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        None,
    );
    engine.register_production_compute_fns(crate::compute_targets::MorphRegistration::Unavailable {
        reason: "reify-mesh-morph is a dev-only dep of reify-eval (task 4744) — a normal dep back would cycle",
    });
    for decl in &MODAL_DISPOSITIONS {
        assert!(
            engine.compute_dispatch(decl.producer).is_some(),
            "the {} declaration names {}, which is not a registered compute target",
            decl.structure,
            decl.producer
        );
    }
}
