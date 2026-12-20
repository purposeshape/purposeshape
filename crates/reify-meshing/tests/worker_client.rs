//! The client against a real worker process: spawn, handshake, requests,
//! losses and the pool. Every test but the spawn failure needs the worker
//! binary named by `REIFY_MESH_WORKER`, built with `fault-injection` (the
//! verify gate builds and names it; see `common::worker_program`).

mod common;

use std::time::Duration;

use reify_meshing::protocol::ProbeReport;
use reify_meshing::wire::MeshReportWire;
use reify_meshing::{Fault, MeshError, MeshReport, StartError, WorkerMeshService, WorkerProcess};

#[test]
fn a_program_that_does_not_exist_cannot_start() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let program = dir.path().join("no-such-worker");

    let started =
        WorkerMeshService::start(common::config(program.clone(), 1, Duration::from_secs(60)));
    match started.err() {
        Some(StartError::Spawn { program: named, .. }) => assert_eq!(named, program),
        other => panic!(
            "expected a spawn failure naming {}, got {other:?}",
            program.display()
        ),
    }

    match WorkerProcess::spawn(&program).err() {
        Some(StartError::Spawn { program: named, .. }) => assert_eq!(named, program),
        other => panic!(
            "expected a spawn failure naming {}, got {other:?}",
            program.display()
        ),
    }
}

/// A deadline no coarse box request comes near; the tests that need a loss
/// set their own.
const GENEROUS: Duration = Duration::from_secs(300);

/// A coarse element size for the 0.5 × 0.25 × 0.125 test box.
const COARSE_H: f64 = 0.0625;

fn never() -> bool {
    false
}

/// A worker of the binary `REIFY_MESH_WORKER` names, which must be built
/// with `fault-injection`.
fn fault_injection_worker() -> WorkerProcess {
    let program = common::worker_program();
    let worker = WorkerProcess::spawn(&program).unwrap_or_else(|error| {
        panic!("the worker at {} did not start: {error}", program.display())
    });
    assert!(
        worker.fault_injection(),
        "the worker at REIFY_MESH_WORKER ({}) was built without fault-injection; the gate's \
         prebuild enables it",
        program.display()
    );
    worker
}

fn probe(worker: &mut WorkerProcess) -> ProbeReport {
    worker
        .probe(GENEROUS)
        .unwrap_or_else(|error| panic!("the probe failed: {error:?}"))
}

#[test]
fn the_handshake_reports_the_protocol_and_the_gmsh_version() {
    // Spawning succeeds only when the worker answered Ready in this
    // client's PROTOCOL_VERSION.
    let worker = fault_injection_worker();
    assert!(!worker.gmsh_version().is_empty());
    assert!(worker.id() > 0);
}

#[test]
fn a_worker_answers_the_same_request_identically_twice() {
    let mut worker = fault_injection_worker();
    let request = common::box_request(COARSE_H);
    let encoded = |report: MeshReport| {
        bincode::serialize(&MeshReportWire::try_from(report).expect("no boundary attribution"))
            .expect("a report encodes")
    };
    let first = worker
        .mesh(&request, GENEROUS, &never)
        .expect("the box meshes");
    assert!(first.estimated_tets > 0);
    assert!(
        first
            .volume
            .tet_indices()
            .is_some_and(|indices| !indices.is_empty())
    );
    let second = worker
        .mesh(&request, GENEROUS, &never)
        .expect("the box meshes again");
    assert!(
        encoded(first) == encoded(second),
        "one worker answered the same request differently"
    );
}

#[test]
fn a_probe_after_each_request_finds_the_options_and_model_as_before() {
    let mut worker = fault_injection_worker();
    let before = probe(&mut worker);
    assert!(
        !before.options.is_empty(),
        "the probe reads the options a request writes"
    );
    assert_eq!(
        before.entities_by_dim, [0; 4],
        "the model is empty between requests"
    );
    assert_eq!(before.nodes, 0, "the model holds no nodes between requests");

    worker
        .mesh(&common::box_request(COARSE_H), GENEROUS, &never)
        .expect("the box meshes");
    assert_eq!(probe(&mut worker), before, "after a meshed request");

    let mut over_budget = common::box_request(COARSE_H);
    over_budget.budget = 1;
    assert!(matches!(
        worker.mesh(&over_budget, GENEROUS, &never),
        Err(MeshError::BudgetExceeded { .. })
    ));
    assert_eq!(probe(&mut worker), before, "after a refused request");
}

#[test]
fn an_injected_geometry_fault_answers_geometry() {
    let mut worker = fault_injection_worker();
    let before = probe(&mut worker);
    let mut faulty = common::box_request(COARSE_H);
    faulty.fault = Some(Fault::Geometry);
    match worker.mesh(&faulty, GENEROUS, &never) {
        Err(MeshError::Geometry { .. }) => {}
        other => panic!("expected a Geometry refusal, got {other:?}"),
    }
    worker
        .mesh(&common::box_request(COARSE_H), GENEROUS, &never)
        .expect("the same worker meshes the fault-free request");
    assert_eq!(probe(&mut worker), before);
}

#[test]
fn a_body_over_the_budget_answers_budget_exceeded_through_the_worker() {
    let mut worker = fault_injection_worker();
    let mut request = common::box_request(COARSE_H);
    request.budget = 1;
    match worker.mesh(&request, GENEROUS, &never) {
        Err(MeshError::BudgetExceeded {
            budget: 1,
            estimated,
        }) => assert!(estimated > 1),
        other => panic!("expected BudgetExceeded over a budget of 1, got {other:?}"),
    }
}

/// Whether a process `pid` exists (reaped processes do not).
fn exists(pid: u32) -> bool {
    let pid = libc::pid_t::try_from(pid).expect("a pid fits pid_t");
    // SAFETY: signal 0 checks for the process without signalling it.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    let error = std::io::Error::last_os_error();
    assert_eq!(
        error.raw_os_error(),
        Some(libc::ESRCH),
        "kill({pid}, 0): {error}"
    );
    false
}

#[test]
fn dropping_a_worker_ends_and_reaps_it() {
    let worker = fault_injection_worker();
    let pid = worker.id();
    assert!(exists(pid));
    drop(worker);
    assert!(!exists(pid), "the dropped worker {pid} was not reaped");
}
