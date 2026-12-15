use reify_ir::Value;
use reify_ir::field_disposition::FieldDispositionDeclaration;
use reify_test_support::result_parity::{disposition_partition, key_set_parity};

use super::MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE;

/// Asserts C4 parity (PRD §4 C4 / §5 T9) against the prelude's registry: the
/// `ModalResult` `result` and every entry of its non-empty `modes` write
/// exactly the fields `std.modal.analysis` declares, `topology` admitted only
/// by its registry entry beside `build_modal_result` (#7097).
pub(crate) fn assert_modal_result_parity(result: &Value) {
    let engine = reify_test_support::make_engine();
    let registry = engine.structure_registry();
    let undeclared_writes = [MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE];
    assert_eq!(
        key_set_parity(registry, result, &undeclared_writes),
        Ok(()),
        "ModalResult"
    );
    let Value::StructureInstance(data) = result else {
        panic!("expected a ModalResult StructureInstance, got {result:?}");
    };
    let Some(Value::List(modes)) = data.fields.get("modes") else {
        panic!(
            "ModalResult.modes must be a List; got {:?}",
            data.fields.get("modes")
        );
    };
    assert!(!modes.is_empty(), "parity over zero modes is vacuous");
    for (i, mode) in modes.iter().enumerate() {
        assert_eq!(
            key_set_parity(registry, mode, &undeclared_writes),
            Ok(()),
            "modes[{i}]"
        );
    }
}

/// Asserts each of `decls` holds (INV-PD-2 C1′): its populated, degraded and
/// allowlisted sets partition the fields its structure declares in the
/// prelude's registry, and its producer is a registered production compute
/// target.
pub(crate) fn assert_declarations_hold(decls: &[FieldDispositionDeclaration]) {
    let prelude = reify_test_support::make_engine();
    let mut production = crate::Engine::new(
        crate::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        None,
    );
    production.register_production_compute_fns(crate::compute_targets::MorphRegistration::Unavailable {
        reason: "reify-mesh-morph is a dev-only dep of reify-eval (task 4744) — a normal dep back would cycle",
    });
    for decl in decls {
        assert_eq!(
            disposition_partition(prelude.structure_registry(), decl),
            Ok(()),
            "the {} declaration for {}",
            decl.producer,
            decl.structure
        );
        assert!(
            production.compute_dispatch(decl.producer).is_some(),
            "the {} declaration names {}, which is not a registered compute target",
            decl.structure,
            decl.producer
        );
    }
}
