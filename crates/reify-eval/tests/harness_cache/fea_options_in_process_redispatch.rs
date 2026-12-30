//! Pin (task #7052, PRD C9 / Q-H): within ONE engine, switching an FEA call to
//! `deterministic: true` is never served the warm-started result of an earlier
//! non-deterministic solve.
//!
//! Green on arrival, because no in-process reuse path reads an options key:
//! - the freshness Final-gate re-solves a cell whose source changed;
//! - a deterministic solve ignores warm state;
//! - the significance filter keeps a prior StructureInstance result only when
//!   the new one is bit-equal.
//!
//! It fails if a future in-process reuse, such as a memo keyed by
//! `ComputeNodeData.cache_key` or a widened significance filter, serves a
//! result across an options change.

use reify_core::ValueCellId;
use reify_ir::Value;
use reify_test_support::{make_simple_engine, bootstrap_parse_and_compile_with_stdlib};

static CANTILEVER_SRC: &str = include_str!("../../../../examples/fea_cantilever_smoke.ri");

const OPTIONS_CALL: &str = "[mount], ElasticOptions()";
const TIP_LOAD: &str = "force: 1000.0N";

/// The cantilever with tip load `force` newtons and `deterministic` options,
/// on the iterative tier: a direct solve never warm-starts.
fn cantilever(force: f64, deterministic: bool) -> String {
    for literal in [OPTIONS_CALL, TIP_LOAD] {
        assert_eq!(
            CANTILEVER_SRC.matches(literal).count(),
            1,
            "examples/fea_cantilever_smoke.ri must contain `{literal}` exactly once",
        );
    }
    CANTILEVER_SRC
        .replacen(
            OPTIONS_CALL,
            &format!(
                "[mount], ElasticOptions(deterministic: {deterministic}, \
                 linear_solver: LinearSolver.Iterative)"
            ),
            1,
        )
        .replacen(TIP_LOAD, &format!("force: {force:.1}N"), 1)
}

fn fea_engine() -> reify_eval::Engine {
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    engine
}

/// Field `name` of the `ElasticResult` in `FeaCantileverSmoke.result`.
fn result_field(engine: &reify_eval::Engine, name: &str) -> Value {
    let state = engine
        .eval_state()
        .expect("eval_state must be Some after an eval");
    let (result, _) = state
        .snapshot
        .values
        .get(&ValueCellId::new("FeaCantileverSmoke", "result"))
        .expect("FeaCantileverSmoke.result must be in the snapshot");
    match result {
        Value::StructureInstance(data) if data.type_name == "ElasticResult" => data
            .fields
            .get(name)
            .unwrap_or_else(|| panic!("ElasticResult has no `{name}` field"))
            .clone(),
        other => panic!("FeaCantileverSmoke.result must be an ElasticResult, got {other:?}"),
    }
}

/// Whether the result came from a solve that warm-started. Panics unless it
/// came from a converged solve: the `.ri` body that `edit_source` evaluates
/// inline also reports `warm_started: false`.
fn warm_started(engine: &reify_eval::Engine) -> bool {
    assert_eq!(
        result_field(engine, "converged"),
        Value::Bool(true),
        "FeaCantileverSmoke.result must come from a converged solve",
    );
    match result_field(engine, "warm_started") {
        Value::Bool(b) => b,
        other => panic!("warm_started must be a Bool, got {other:?}"),
    }
}

/// The sampled data of result channel `channel`, as bit patterns.
fn channel_bits(engine: &reify_eval::Engine, channel: &str) -> Vec<u64> {
    match result_field(engine, channel) {
        Value::Field { lambda, .. } => match lambda.as_ref() {
            Value::SampledField(sf) => sf.data.iter().map(|v| v.to_bits()).collect(),
            other => panic!("{channel} must be sampled, got {other:?}"),
        },
        other => panic!("{channel} must be a Field, got {other:?}"),
    }
}

/// Apply `source` as an edit. `edit_source` dirties the result cell; the
/// solve re-dispatches on the `eval` that follows.
fn edit(engine: &mut reify_eval::Engine, source: &str) {
    let module = bootstrap_parse_and_compile_with_stdlib(source);
    engine
        .edit_source(&module)
        .expect("edit_source must apply after an eval");
    engine.eval(&module);
}

#[test]
fn deterministic_switch_is_never_served_a_warm_started_result() {
    let mut engine = fea_engine();
    engine.eval(&bootstrap_parse_and_compile_with_stdlib(&cantilever(1000.0, false)));
    assert!(!warm_started(&engine), "the first solve is cold");

    edit(&mut engine, &cantilever(1010.0, false));
    assert!(
        warm_started(&engine),
        "precondition: a 1% load change must warm-start, or the switch below proves nothing",
    );

    let final_source = cantilever(1010.0, true);
    edit(&mut engine, &final_source);
    assert!(
        !warm_started(&engine),
        "a deterministic request must not be served the warm-started result",
    );

    let mut fresh = fea_engine();
    fresh.eval(&bootstrap_parse_and_compile_with_stdlib(&final_source));
    for channel in ["displacement", "stress"] {
        assert_eq!(
            channel_bits(&engine, channel),
            channel_bits(&fresh, channel),
            "{channel} must be bit-identical to a fresh engine's deterministic solve",
        );
    }
}
