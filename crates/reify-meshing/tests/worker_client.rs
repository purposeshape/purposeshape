//! The client against a real worker process: spawn, handshake, requests,
//! losses and the pool. Every test but the spawn failure needs the worker
//! binary named by `REIFY_MESH_WORKER`, built with `fault-injection` (the
//! verify gate builds and names it; see `common::worker_program`).

mod common;

use std::time::Duration;

use reify_meshing::{StartError, WorkerMeshService, WorkerProcess};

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
