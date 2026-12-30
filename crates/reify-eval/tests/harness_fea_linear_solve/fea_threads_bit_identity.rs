//! `ElasticOptions.threads` never changes a bit of a solve's fields, on one
//! realized plate with a hole far above the size at which the solver once
//! switched to parallel, order-varying sums.
//!
//! Heavy: an atom of `REIFY_HEAVY_NEXTEST_FILTER` moves every test of this
//! module off the merge gate, so nothing cheap belongs here.
//!
//! The plate is meshed once and the solver's own inputs are captured, then
//! replayed at each thread count: gmsh's meshing varies from run to run, and
//! that is not this test's subject.

#![cfg(has_gmsh)]

extern crate reify_kernel_gmsh as _;
extern crate reify_kernel_occt as _;

use std::sync::Mutex;

use reify_core::DiagnosticCode;
use reify_eval::compute_targets::elastic_static::solve_elastic_static_trampoline;
use reify_eval::{CancellationHandle, ComputeOutcome, RealizationReadHandle};
use reify_ir::{OpaqueState, Value};
use reify_test_support::check_faithful;
use reify_test_support::stdlib_defaults::with_fields;

const PLATE_WITH_HOLE: &str = r#"
import std.fea.multi_case
import std.materials.fea
import std.si_units
import std.solver.elastic

structure PlateWithHole {
    let body = difference(box(300mm, 50mm, 5mm), cylinder_centered(5mm, 20mm))
    let tip_load = PointLoad(point: vertex(body, "tip"), force: 100N)
    let mount = FixedSupport(target: face(body, "root"))
    let result = solve_elastic_static(
        Steel_AISI_1045(), body, [tip_load], [mount], ElasticOptions()
    )
}
"#;

/// The options of the body overload's `value_inputs`.
const OPTIONS: usize = 4;

type SolverInputs = (Vec<Value>, Vec<RealizationReadHandle>);

static CAPTURED: Mutex<Option<SolverInputs>> = Mutex::new(None);

/// Keeps the inputs of the dispatch that carries the realized mesh, and
/// solves nothing.
fn capturing_trampoline(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    _options: &Value,
    _prior: Option<&OpaqueState>,
    _cancellation: &CancellationHandle,
) -> ComputeOutcome {
    if realization_inputs.iter().any(|h| h.volume_mesh().is_some()) {
        *CAPTURED.lock().unwrap() = Some((value_inputs.to_vec(), realization_inputs.to_vec()));
    }
    ComputeOutcome::Failed {
        diagnostics: Vec::new(),
        structured_detail: Vec::new(),
    }
}

fn realized_plate_inputs() -> SolverInputs {
    let check = check_faithful::check_source_as("plate_with_hole", PLATE_WITH_HOLE);
    assert!(check.errors().is_empty(), "{:?}", check.errors());
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        Some(Box::new(reify_kernel_occt::OcctKernelHandle::spawn())),
    );
    // Only the VolumeMesh demand: `register_compute_fns` adds the boundary
    // demand, whose attributed mesher crashes on a seamed face (#4876).
    engine.register_compute_fn("solver::elastic_static", capturing_trampoline);
    engine.register_volume_mesh_demand("solver::elastic_static");
    assert!(engine.ensure_gmsh_kernel());
    let build = engine.build(check.entry(), reify_ir::ExportFormat::Step);
    CAPTURED.lock().unwrap().take().unwrap_or_else(|| {
        panic!(
            "no dispatch carried a realized mesh: {:#?}",
            build.diagnostics
        )
    })
}

/// The bits of the sampled field `name` of an `ElasticResult`.
fn field_bits(result: &Value, name: &str) -> Vec<u64> {
    let Value::StructureInstance(data) = result else {
        panic!("expected an ElasticResult, got {result:?}");
    };
    let Some(Value::Field { lambda, .. }) = data.fields.get(&name.to_string()) else {
        panic!("{name} must be a field");
    };
    let Value::SampledField(sampled) = lambda.as_ref() else {
        panic!("{name} must be a sampled field");
    };
    sampled.data.iter().map(|v| v.to_bits()).collect()
}

#[test]
fn a_realized_plate_solves_to_the_same_bits_on_1_4_and_16_threads() {
    if !reify_kernel_occt::OCCT_AVAILABLE {
        eprintln!("skipping: no BRep kernel to build the plate");
        return;
    }
    let (inputs, handles) = realized_plate_inputs();
    let solve = |threads: i64| {
        let mut inputs = inputs.clone();
        inputs[OPTIONS] = with_fields(
            inputs[OPTIONS].clone(),
            &[
                (
                    "threads",
                    Value::Option(Some(Box::new(Value::Int(threads)))),
                ),
                ("deterministic", Value::Bool(false)),
            ],
        );
        let outcome = solve_elastic_static_trampoline(
            &inputs,
            &handles,
            &Value::Undef,
            None,
            &CancellationHandle::new(),
        );
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            ..
        } = outcome
        else {
            panic!("the plate must solve on {threads} threads, got {outcome:?}");
        };
        let info = diagnostics
            .iter()
            .find(|d| d.code == Some(DiagnosticCode::FeaLinearSolveStrategy))
            .expect("a solve reports its strategy")
            .message
            .clone();
        (
            info,
            field_bits(&result, "displacement"),
            field_bits(&result, "stress"),
        )
    };

    let (info, displacement, stress) = solve(1);
    eprintln!("{info}");
    let n_dofs: usize = info
        .split_once(" DOFs")
        .and_then(|(before, _)| before.rsplit(' ').next())
        .and_then(|count| count.parse().ok())
        .unwrap_or_else(|| panic!("no DOF count in `{info}`"));
    assert!(n_dofs > 10_000, "premise: {info}");

    for threads in [4, 16] {
        let (other_info, other_displacement, other_stress) = solve(threads);
        assert_eq!(other_info, info, "{threads} threads");
        assert!(
            displacement == other_displacement,
            "{threads} threads: displacement"
        );
        assert!(stress == other_stress, "{threads} threads: stress");
    }
}
