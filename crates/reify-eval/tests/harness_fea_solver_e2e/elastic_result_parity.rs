//! PRD `trampoline-decode-and-result-build.md` §4 C4 / §5 T9 (task 8690): the
//! `ElasticResult` the public elastic-static trampoline returns, on both its tet
//! and shell arms, writes exactly the fields `std.solver.elastic` declares, the
//! layout read from the Engine's structure registry.

use reify_core::Type;
use reify_eval::compute_targets::elastic_static::solve_elastic_static_trampoline;
use reify_eval::{CancellationHandle, ComputeOutcome};
use reify_ir::Value;
use reify_test_support::result_parity::{key_set_parity, registry_with_layout};
use reify_test_support::stdlib_defaults::stdlib_instance;

use crate::common::as_printed::{
    FEA_H, FEA_L, FEA_W, elastic_options, isotropic_material, length, point_load_list, support_list,
};

fn solve(value_inputs: [Value; 7]) -> Value {
    match solve_elastic_static_trampoline(
        &value_inputs,
        &[],
        &Value::Undef,
        None,
        &CancellationHandle::new(),
    ) {
        ComputeOutcome::Completed { result, .. } => result,
        other => panic!("expected Completed, got {other:?}"),
    }
}

/// The tet arm: the cantilever fea_cold_start_heuristic_e2e solves.
fn tet_arm_result() -> Value {
    solve([
        isotropic_material(2.0e9),
        length(FEA_L),
        length(FEA_W),
        length(FEA_H),
        point_load_list(1000.0),
        support_list(),
        elastic_options(false),
    ])
}

/// The shell arm: a thin 50 mm × 10 mm × 1 mm flexure with `shell_force` on.
fn shell_arm_result() -> Value {
    let result = solve([
        isotropic_material(2.0e9),
        length(0.05),
        length(0.01),
        length(0.001),
        point_load_list(10.0),
        support_list(),
        stdlib_instance("ElasticOptions(shell_force: ShellForce.On)"),
    ]);
    let Value::StructureInstance(data) = &result else {
        panic!("expected an ElasticResult StructureInstance, got {result:?}");
    };
    assert!(
        matches!(
            data.fields.get("shell_channels"),
            Some(Value::StructureInstance(channels)) if channels.type_name == "ShellStress"
        ),
        "the thin flexure must take the shell route; shell_channels = {:?}",
        data.fields.get("shell_channels")
    );
    result
}

#[test]
fn elastic_result_written_equals_declared() {
    let engine = reify_test_support::bootstrap_make_engine();
    let registry = engine.structure_registry();
    assert_eq!(
        key_set_parity(registry, &tet_arm_result(), &[]),
        Ok(()),
        "tet arm"
    );
    assert_eq!(
        key_set_parity(registry, &shell_arm_result(), &[]),
        Ok(()),
        "shell arm"
    );
}

#[test]
fn a_registry_lacking_warm_started_names_it_undeclared() {
    let engine = reify_test_support::bootstrap_make_engine();
    let seeded = registry_with_layout(engine.structure_registry(), "ElasticResult", |layout| {
        layout.retain(|(name, _)| name != "warm_started")
    });
    let mismatch = key_set_parity(&seeded, &shell_arm_result(), &[])
        .expect_err("a .ri lacking warm_started must break parity");
    assert_eq!(mismatch.undeclared_written, ["warm_started"]);
    assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
}

#[test]
fn a_registry_declaring_an_extra_field_names_it_unwritten() {
    let engine = reify_test_support::bootstrap_make_engine();
    let seeded = registry_with_layout(engine.structure_registry(), "ElasticResult", |layout| {
        layout.push(("reaction_forces".to_string(), Type::Bool))
    });
    let mismatch = key_set_parity(&seeded, &shell_arm_result(), &[])
        .expect_err("a declared field the builder never writes must break parity");
    assert_eq!(mismatch.declared_unwritten, ["reaction_forces"]);
    assert!(mismatch.undeclared_written.is_empty(), "{mismatch:?}");
}
