use reify_core::DimensionVector;
use reify_ir::Value;
use reify_ir::field_disposition::FieldDispositionDeclaration;
use reify_test_support::field_honesty::{
    HonestyViolation, Witness, degraded_fields_are_undef, populated_fields_are_witnessed,
};
use reify_test_support::result_parity::{disposition_partition, key_set_parity};

use super::MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE;

/// Asserts C4 parity (PRD §4 C4 / §5 T9) against the prelude's registry: the
/// `ModalResult` `result` and every entry of its non-empty `modes` write
/// exactly the fields `std.modal.analysis` declares, `topology` admitted only
/// by its registry entry beside `build_modal_result` (#7097).
pub(crate) fn assert_modal_result_parity(result: &Value) {
    let engine = reify_test_support::bootstrap_make_engine();
    let registry = engine.structure_registry();
    let undeclared_writes = [MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE];
    assert_eq!(
        key_set_parity(registry, result, &undeclared_writes),
        Ok(()),
        "ModalResult"
    );
    for (i, mode) in modal_result_modes(result).iter().enumerate() {
        assert_eq!(
            key_set_parity(registry, mode, &undeclared_writes),
            Ok(()),
            "modes[{i}]"
        );
    }
}

/// Asserts each of `decls` holds (INV-PD-2 C1′): it partitions its structure
/// ([`assert_declarations_partition`]) and names a registered producer
/// ([`assert_declarations_name_registered_producers`]).
pub(crate) fn assert_declarations_hold(decls: &[FieldDispositionDeclaration]) {
    assert_declarations_partition(decls);
    assert_declarations_name_registered_producers(decls);
}

/// Asserts the populated, degraded and allowlisted sets of each of `decls`
/// partition the fields its structure declares in the prelude's registry.
pub(crate) fn assert_declarations_partition(decls: &[FieldDispositionDeclaration]) {
    let prelude = reify_test_support::bootstrap_make_engine();
    for decl in decls {
        assert_eq!(
            disposition_partition(prelude.structure_registry(), decl),
            Ok(()),
            "the {} declaration for {}",
            decl.producer,
            decl.structure
        );
    }
}

/// Asserts the producer each of `decls` names is a registered production
/// compute target.
pub(crate) fn assert_declarations_name_registered_producers(decls: &[FieldDispositionDeclaration]) {
    let mut production = crate::Engine::new(
        crate::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        None,
    );
    production.register_production_compute_fns(crate::compute_targets::MorphRegistration::Unavailable {
        reason: "reify-mesh-morph is a dev-only dep of reify-eval (task 4744) — a normal dep back would cycle",
    });
    for decl in decls {
        assert!(
            production.compute_dispatch(decl.producer).is_some(),
            "the {} declaration names {}, which is not a registered compute target",
            decl.structure,
            decl.producer
        );
    }
}

/// The `modes` of the `ModalResult` `result`.
///
/// # Panics
///
/// When `result` is not a `ModalResult` instance or its `modes` is not a
/// non-empty list: a per-`Mode` check over zero modes is vacuous.
pub(crate) fn modal_result_modes(result: &Value) -> &[Value] {
    let Value::StructureInstance(data) = result else {
        panic!("expected a ModalResult StructureInstance, got {result:?}");
    };
    match data.fields.get("modes") {
        Some(Value::List(modes)) if !modes.is_empty() => modes,
        other => panic!("ModalResult.modes must be a non-empty List; got {other:?}"),
    }
}

/// Panics with `violation`, located at `what`, when `check` found one.
#[track_caller]
pub(crate) fn assert_honest(what: &str, check: Result<(), Box<HonestyViolation>>) {
    if let Err(violation) = check {
        panic!("{what}: {violation}");
    }
}

/// V7 (PRD result-field-vacuity-closure §5) over a modal producer's output:
/// every degraded field of the `ModalResult` `result` and of each of its
/// non-empty `modes` is written `Undef`.
#[track_caller]
pub(crate) fn assert_modal_degraded_fields_undef(
    result: &Value,
    result_decl: &FieldDispositionDeclaration,
    mode_decl: &FieldDispositionDeclaration,
) {
    assert_honest(
        "ModalResult",
        degraded_fields_are_undef(result_decl, result),
    );
    for (i, mode) in modal_result_modes(result).iter().enumerate() {
        assert_honest(
            &format!("modes[{i}]"),
            degraded_fields_are_undef(mode_decl, mode),
        );
    }
}

/// V8 (PRD result-field-vacuity-closure §5) over a modal producer's output:
/// every populated field of the `ModalResult` `result` meets its witness in
/// `result_witnesses`, and every populated field of each of its non-empty
/// `modes` meets its witness in `mode_witnesses`.
#[track_caller]
pub(crate) fn assert_modal_populated_fields_witnessed(
    result: &Value,
    result_decl: &FieldDispositionDeclaration,
    result_witnesses: &[Witness],
    mode_decl: &FieldDispositionDeclaration,
    mode_witnesses: &[Witness],
) {
    assert_honest(
        "ModalResult",
        populated_fields_are_witnessed(result_decl, result, result_witnesses),
    );
    for (i, mode) in modal_result_modes(result).iter().enumerate() {
        assert_honest(
            &format!("modes[{i}]"),
            populated_fields_are_witnessed(mode_decl, mode, mode_witnesses),
        );
    }
}

/// The fields `violation` reports failing their witness, in report order.
pub(crate) fn failed_witness_fields(violation: &HonestyViolation) -> Vec<&'static str> {
    violation
        .failed_witness
        .iter()
        .map(|(field, _)| *field)
        .collect()
}

/// V8 witness: a finite `Real` above zero, such as a solved matrix norm or a
/// damping ratio under a damping descriptor that damps every mode.
pub(crate) fn is_finite_positive_real(value: &Value) -> bool {
    matches!(value, Value::Real(x) if x.is_finite() && *x > 0.0)
}

/// V8 witness: a finite `Real` at or above zero, such as a participation mass
/// whose mode may be orthogonal to the reference direction.
pub(crate) fn is_finite_non_negative_real(value: &Value) -> bool {
    matches!(value, Value::Real(x) if x.is_finite() && *x >= 0.0)
}

/// V8 witness: a finite, positive `Scalar<Frequency>`.
pub(crate) fn is_finite_positive_frequency(value: &Value) -> bool {
    matches!(
        value,
        Value::Scalar { si_value, dimension }
            if *dimension == DimensionVector::FREQUENCY && si_value.is_finite() && *si_value > 0.0
    )
}

/// V8 witness: a non-empty list of `Vector`s, at least one component of which
/// is a non-zero `Real`: a mode shape, never the `[]` fake.
pub(crate) fn is_non_zero_vector_list(value: &Value) -> bool {
    let Value::List(nodes) = value else {
        return false;
    };
    let mut components = Vec::new();
    for node in nodes {
        let Value::Vector(node_components) = node else {
            return false;
        };
        components.extend(node_components);
    }
    components
        .iter()
        .any(|component| matches!(component, Value::Real(x) if *x != 0.0))
}

/// Whether `value` is a `Mode` instance.
fn is_mode(value: &Value) -> bool {
    matches!(value, Value::StructureInstance(data) if data.type_name == "Mode")
}

/// V8 witness: a non-empty list of `Mode` instances.
pub(crate) fn is_non_empty_mode_list(value: &Value) -> bool {
    let Value::List(modes) = value else {
        return false;
    };
    !modes.is_empty() && modes.iter().all(is_mode)
}

/// V8 witness: a non-empty list of `Mode` instances, at least one of which
/// carries a participation mass above zero, never the all-zero fake.
pub(crate) fn is_mode_list_with_positive_participation(value: &Value) -> bool {
    let Value::List(modes) = value else {
        return false;
    };
    is_non_empty_mode_list(value)
        && modes.iter().any(|mode| {
            let Value::StructureInstance(data) = mode else {
                return false;
            };
            data.fields
                .get("participation_mass")
                .is_some_and(is_finite_positive_real)
        })
}
