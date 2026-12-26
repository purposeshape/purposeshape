//! A real `modal_analysis` result fed to `simulate_trajectory` and to the TOTS
//! arm of `input_shape` is refused with the coded `ModalParticipationMismatch`
//! Error (task 12411).
//!
//! A `ModalResult` mode carries a per-node shape: one `Vector3` per FE node.
//! The forward simulator needs a mode's participation in joint-DOF space, one
//! entry per mechanism DOF, because it dots the participation with the joint
//! torques. No mapping from FE nodes to mechanism joints exists yet, so both
//! builtins must refuse a per-node shape rather than dot the torques against
//! a prefix of its components.
//!
//! The source is the `trajectory_simulate_probe` of
//! `crates/reify-eval/tests/no_stale_undef_invariant_gate.rs` (a 1-mode P1
//! 200x10x2 mm steel cantilever and a two-waypoint cubic ramp), plus a
//! `TOTSShaper` over the same modes. It compiles through the check-faithful
//! rung and runs in a debug build.

use std::sync::Arc;

use reify_core::{DiagnosticCode, Severity, ValueCellId};
use reify_ir::{Value, ValueMap};
use reify_test_support::check_faithful::check_source_as;
use reify_test_support::make_simple_engine;

const SRC: &str = r#"module simulate_trajectory_real_modal_refusal

import std.fea.multi_case
import std.materials.fea
import std.modal.analysis
import std.si_units
import std.solver.elastic
import std.trajectory

structure RealModalRefusal {
    param length : Length = 200mm
    param width  : Length = 10mm
    param height : Length = 2mm

    let material = Steel_AISI_1045()
    let mi = FEAMaterialInput(material: material)
    let root = FixedSupport(target: face(beam, "x_min"))

    let modal_opts = ModalOptions(
        n_modes: 1,
        boundary_conditions: [root],
        damping: NoDamping(),
        shift_frequency: 0Hz,
        tol: 0.000000001,
        max_iters: 200,
        reference_direction: dir(0.0, 0.0, 1.0),
        element_order: ElementOrder.P1
    )
    let modal = modal_analysis(mi.material, length, width, height, modal_opts)

    let wp0 = Waypoint(t: 0.0s, values: [0.0], vels: none, accels: none)
    let wp1 = Waypoint(t: 1.0s, values: [1.0], vels: none, accels: none)
    let profile = PiecewisePolynomialProfile(
        mechanism: 1.0,
        waypoints: [wp0, wp1],
        boundary: NaturalSpline(),
        spline_kind: SplineKind.CubicSpline
    )

    let track = simulate_trajectory(profile, 1.0, modal)

    let jl = JointLimit(joint: 0.0, max_force: 100N)
    let shaper = TOTSShaper(
        modes: modal.modes,
        actuator_limits: [jl],
        velocity_limit: 300mm/s,
        acceleration_limit: 5000mm/s^2,
        vibration_tolerance: 0.02
    )
    let shaped = input_shape(profile, shaper)

    let beam = box(length, width, height)
}
"#;

/// The structure the source declares; every cell below lives under it.
const STRUCTURE: &str = "RealModalRefusal";

fn cell<'r>(values: &'r ValueMap, name: &str) -> &'r Value {
    values
        .get(&ValueCellId::new(STRUCTURE, name))
        .unwrap_or_else(|| panic!("cell {STRUCTURE}.{name} not found in the eval result"))
}

fn field<'v>(value: &'v Value, name: &str) -> Option<&'v Value> {
    match value {
        Value::StructureInstance(data) => data.fields.get(&name.to_string()),
        _ => None,
    }
}

fn type_name(value: &Value) -> Option<&str> {
    match value {
        Value::StructureInstance(data) => Some(data.type_name.as_str()),
        _ => None,
    }
}

#[test]
fn a_real_per_node_modal_result_is_refused_by_simulate_trajectory_and_the_tots_arm() {
    let check = check_source_as("simulate_trajectory_real_modal_refusal", SRC);
    let compile_errors = check.errors();
    assert!(
        compile_errors.is_empty(),
        "precondition: the source compiles clean, got: {compile_errors:#?}"
    );

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    let module = engine.load(Arc::new(
        check
            .program
            .expect("a source that compiled clean has a program"),
    ));
    let eval_result = engine.eval(&module);

    // (1) Non-vacuity: the modal solve really produced a per-node shape, more
    //     than one Vector3, so it is a real modal result, not a hand-built one.
    let modal = cell(&eval_result.values, "modal");
    let Some(Value::List(modes)) = field(modal, "modes") else {
        panic!("modal.modes must be a List, got modal = {modal:?}");
    };
    let first = modes.first().expect("a 1-mode solve yields one mode");
    match field(first, "shape") {
        Some(Value::List(nodes)) => {
            assert!(
                nodes.len() > 1 && nodes.iter().all(|n| matches!(n, Value::Vector(_))),
                "modes[0].shape must be a per-node List<Vector3> of more than one node, \
                 got {} entries",
                nodes.len()
            );
        }
        other => panic!("modes[0].shape must be a List<Vector3>, got {other:?}"),
    }

    // (2) Neither builtin produced its result from the per-node shape. A
    //     refused compute node leaves its cell without a value, so an absent
    //     cell counts as refused too.
    let track = eval_result
        .values
        .get(&ValueCellId::new(STRUCTURE, "track"));
    assert_ne!(
        track.and_then(type_name),
        Some("EndEffectorTrack"),
        "simulate_trajectory must refuse a per-node modal result, got track = {track:?}"
    );
    let shaped = eval_result
        .values
        .get(&ValueCellId::new(STRUCTURE, "shaped"));
    assert_ne!(
        shaped.and_then(type_name),
        Some("PiecewisePolynomialProfile"),
        "the TOTS arm must refuse a per-node modal result, got shaped = {shaped:?}"
    );

    // (3) Each builtin reports the refusal as the coded Error.
    let refusals: Vec<&str> = eval_result
        .diagnostics
        .iter()
        .filter(|d| {
            d.severity == Severity::Error
                && d.code == Some(DiagnosticCode::ModalParticipationMismatch)
        })
        .map(|d| d.message.as_str())
        .collect();
    for builtin in ["simulate_trajectory", "input_shape"] {
        assert!(
            refusals.iter().any(|m| m.starts_with(builtin)),
            "expected a ModalParticipationMismatch Error from {builtin}; the coded \
             refusals are {refusals:?}, and every diagnostic is {:#?}",
            eval_result.diagnostics
        );
    }
}
