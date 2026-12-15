use reify_ir::Value;
use reify_test_support::result_parity::key_set_parity;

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
