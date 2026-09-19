//! TEMPORARY pre-2 measurement harness for task #7260 (leaf gamma). NOT FOR COMMIT.
//!
//! Measures the sigma = 0 buckling spectrum of the tiny trampoline geometry so a
//! shift can be DERIVED from it rather than guessed.

use reify_core::{DimensionVector, Severity};
use reify_eval::{CancellationHandle, ComputeOutcome, RealizationReadHandle};
use reify_ir::{OpaqueState, PersistentMap, StructureInstanceData, StructureTypeId, Value};

fn make_steel_material() -> Value {
    let fields: PersistentMap<String, Value> = [
        (
            "youngs_modulus".to_string(),
            Value::Scalar {
                si_value: 205.0e9,
                dimension: DimensionVector::PRESSURE,
            },
        ),
        ("poisson_ratio".to_string(), Value::Real(0.3)),
    ]
    .into_iter()
    .collect();
    Value::StructureInstance(Box::new(StructureInstanceData {
        type_id: StructureTypeId(u32::MAX),
        type_name: "ElasticMaterial".to_string(),
        version: 1,
        fields,
    }))
}

fn make_scalar_length(si_value: f64) -> Value {
    Value::Scalar {
        si_value,
        dimension: DimensionVector::LENGTH,
    }
}

fn make_buckling_options(n_modes: i64, extra: &[(&str, Value)]) -> Value {
    let mut map: Vec<(String, Value)> = vec![
        ("n_modes".to_string(), Value::Int(n_modes)),
        ("tol".to_string(), Value::Real(1e-4)),
        ("max_iters".to_string(), Value::Int(500)),
    ];
    for (name, val) in extra {
        map.push((name.to_string(), val.clone()));
    }
    let fields: PersistentMap<String, Value> = map.into_iter().collect();
    Value::StructureInstance(Box::new(StructureInstanceData {
        type_id: StructureTypeId(u32::MAX),
        type_name: "BucklingOptions".to_string(),
        version: 1,
        fields,
    }))
}

fn make_point_load(force: f64) -> Value {
    let fields: PersistentMap<String, Value> = [
        ("point".to_string(), Value::String("top".to_string())),
        ("force".to_string(), Value::Real(force)),
    ]
    .into_iter()
    .collect();
    Value::StructureInstance(Box::new(StructureInstanceData {
        type_id: StructureTypeId(u32::MAX),
        type_name: "PointLoad".to_string(),
        version: 1,
        fields,
    }))
}

fn run_loaded(lz: f64, lx: f64, ly: f64, loads: Vec<Value>, opts: Value) -> ComputeOutcome {
    let no_realization: &[RealizationReadHandle] = &[];
    let no_warm_state: Option<&OpaqueState> = None;
    let value_inputs = vec![
        make_steel_material(),
        make_scalar_length(lz),
        make_scalar_length(lx),
        make_scalar_length(ly),
        Value::List(loads),
        Value::List(vec![]),
        opts,
    ];
    reify_eval::compute_targets::buckling::solve_buckling_trampoline(
        &value_inputs,
        no_realization,
        &Value::Undef,
        no_warm_state,
        &CancellationHandle::new(),
    )
}

fn run(lz: f64, lx: f64, ly: f64, opts: Value) -> ComputeOutcome {
    let no_realization: &[RealizationReadHandle] = &[];
    let no_warm_state: Option<&OpaqueState> = None;
    let value_inputs = vec![
        make_steel_material(),
        make_scalar_length(lz),
        make_scalar_length(lx),
        make_scalar_length(ly),
        Value::List(vec![]),
        Value::List(vec![]),
        opts,
    ];
    reify_eval::compute_targets::buckling::solve_buckling_trampoline(
        &value_inputs,
        no_realization,
        &Value::Undef,
        no_warm_state,
        &CancellationHandle::new(),
    )
}

/// Pull `modes[*].eigenvalue` out of a BucklingResult-shaped Value.
fn eigenvalues_of(v: &Value) -> Vec<f64> {
    let data = match v {
        Value::StructureInstance(d) if d.type_name == "BucklingResult" => d,
        other => panic!("not a BucklingResult: {:?}", other),
    };
    let modes = match data.fields.get("modes") {
        Some(Value::List(l)) => l,
        other => panic!("no modes list: {:?}", other),
    };
    modes
        .iter()
        .map(|m| match m {
            Value::StructureInstance(md) => match md.fields.get("eigenvalue") {
                Some(Value::Real(r)) => *r,
                other => panic!("no eigenvalue: {:?}", other),
            },
            other => panic!("bad mode: {:?}", other),
        })
        .collect()
}

fn report(label: &str, outcome: ComputeOutcome) -> Vec<f64> {
    match outcome {
        ComputeOutcome::Completed {
            result, diagnostics, ..
        } => {
            let eigs = eigenvalues_of(&result);
            let converged = match result {
                Value::StructureInstance(ref d) => d.fields.get("converged").cloned(),
                _ => None,
            };
            eprintln!("PRE2 {label}: converged={converged:?} n_eigs={}", eigs.len());
            for (i, e) in eigs.iter().enumerate() {
                eprintln!("PRE2 {label}:   lambda[{i}] = {e:.10e}");
            }
            for d in &diagnostics {
                eprintln!(
                    "PRE2 {label}:   diag sev={:?} code={:?} msg={}",
                    d.severity, d.code, d.message
                );
                assert_ne!(d.severity, Severity::Error, "unexpected Error diagnostic");
            }
            eigs
        }
        other => panic!("PRE2 {label}: expected Completed, got {:?}", other),
    }
}

#[test]
fn pre2_measure_tiny_trampoline_geometry() {
    // (A) tiny geometry already used by buckling_option_unsupported.rs:
    //     lz = 1 mm, lx = ly = 10 mm, empty loads (1.0 N sentinel), P1 (nx=ny=8).
    for n_modes in [1_i64, 3, 6] {
        let eigs = report(
            &format!("tiny n_modes={n_modes} sigma=0"),
            run(0.001, 0.01, 0.01, make_buckling_options(n_modes, &[])),
        );
        assert!(!eigs.is_empty());
    }
}

/// Mesh arithmetic the trampoline performs, mirrored so the fixture header can
/// state n_indep without guessing. P1: nx=ny=8, cross=min(lx,ly)/4, nz=round(lz/cross).max(1).
fn p1_mesh_facts(lz: f64, lx: f64, ly: f64) -> (usize, usize, usize) {
    let (nx, ny) = (8usize, 8usize);
    let cross = lx.min(ly) / (nx / 2) as f64;
    let nz = ((lz / cross).round() as usize).max(1);
    let n_nodes = (nx + 1) * (ny + 1) * (nz + 1);
    // lateral (X,Y) clamp on both z-end faces + 1 axial anchor
    let n_indep = 3 * n_nodes - (2 * (nx + 1) * (ny + 1) * 2 + 1);
    (nz, n_nodes, n_indep)
}

#[test]
fn pre2_measure_fixture_column_candidates() {
    // (B) G2 fixture column candidates, real 1000 N PointLoad, P1.
    for (lz, lx, ly) in [(0.1_f64, 0.02_f64, 0.02_f64), (0.2, 0.02, 0.02)] {
        let (nz, n_nodes, n_indep) = p1_mesh_facts(lz, lx, ly);
        let n_modes = 4_i64;
        let dense_floor = std::cmp::max(64, 2 * n_modes as usize);
        eprintln!(
            "PRE2 fixture lz={lz} lx={lx} ly={ly}: nz={nz} n_nodes={n_nodes} n_indep={n_indep} \
             max(64,2*{n_modes})={dense_floor} routes_dense={}",
            dense_floor >= n_indep
        );
        let t0 = std::time::Instant::now();
        let eigs = report(
            &format!("fixture lz={lz} sigma=0"),
            run_loaded(
                lz,
                lx,
                ly,
                vec![make_point_load(1000.0)],
                make_buckling_options(n_modes, &[]),
            ),
        );
        eprintln!("PRE2 fixture lz={lz}: solve wall={:?}", t0.elapsed());
        assert!(!eigs.is_empty());
    }
}
