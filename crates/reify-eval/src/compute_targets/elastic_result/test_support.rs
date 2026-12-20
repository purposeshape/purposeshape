use reify_ir::Value;
use reify_test_support::result_parity::key_set_parity;

/// Asserts C4 parity (PRD §4 C4 / §5 T9) against the prelude's registry:
/// `result` writes exactly the fields `structure def ElasticResult` declares.
/// `build_elastic_result` has no undeclared-write registry entry, so none is
/// admitted.
pub(crate) fn assert_elastic_result_parity(result: &Value) {
    let engine = reify_test_support::bootstrap_make_engine();
    assert_eq!(
        key_set_parity(engine.structure_registry(), result, &[]),
        Ok(()),
        "ElasticResult"
    );
}
