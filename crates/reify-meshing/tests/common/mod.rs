//! Helpers shared by reify-meshing's worker tests. Each test binary that
//! includes this module uses some of them, not all.

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use reify_ir::ElementOrderTag;
use reify_meshing::{MeshRequest, SizePolicy, WorkerConfig};
use reify_test_support::mesh_fixtures::tessellated_box_body;

/// The worker binary the tests spawn, from `REIFY_MESH_WORKER`.
#[allow(dead_code)] // used by some, but not all, test binaries that include this module
pub fn worker_program() -> PathBuf {
    match std::env::var_os(reify_meshing::client::WORKER_ENV) {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => panic!(
            "REIFY_MESH_WORKER is unset: the verify gate sets it; in a lane run \
             `cargo build -p reify-mesh-worker --features fault-injection` and export \
             REIFY_MESH_WORKER=<repo>/target/debug/reify-mesh-worker"
        ),
    }
}

/// A request to mesh a 0.5 × 0.25 × 0.125 box at element size `h`, P1, with
/// a budget no box of that size at a coarse `h` reaches.
#[allow(dead_code)] // used by some, but not all, test binaries that include this module
pub fn box_request(h: f64) -> MeshRequest {
    MeshRequest {
        body: Arc::new(tessellated_box_body(0.5, 0.25, 0.125)),
        size: SizePolicy::User { h },
        order: ElementOrderTag::P1,
        budget: 1_000_000,
        fault: None,
    }
}

/// A pool of up to `workers` of `program`, each request bounded by `deadline`.
#[allow(dead_code)] // used by some, but not all, test binaries that include this module
pub fn config(program: PathBuf, workers: usize, deadline: Duration) -> WorkerConfig {
    WorkerConfig {
        program,
        workers: NonZeroUsize::new(workers).expect("at least one worker"),
        deadline,
    }
}
