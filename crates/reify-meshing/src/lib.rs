//! The meshing service's shared vocabulary: what a mesh request carries, how
//! its size is chosen, and what a refused request explains.
//!
//! A spine crate: both the engine and the gmsh worker depend on it, and it
//! depends on neither, so the kernel's own error (`GmshMeshError` in
//! `reify-kernel-gmsh`) converts into [`MeshError`] variant for variant in the
//! worker. Each type, field and variant is added by the leaf that first
//! produces it (the meshing plan's C3 rule): the client's lost-worker failure
//! and the reply type arrive with the protocol. Contract:
//! `docs/prds/fea-on-the-core.md` §6 and `docs/prds/v0_6/meshing-service.md`
//! §5 C3.

use std::fmt;
use std::sync::Arc;

use reify_ir::{ElementOrderTag, IdentityBuildError, MeshStage, TessellatedBody};

pub mod wire;

/// The version of the topological meshing sequence's output
/// (`reify_kernel_gmsh::run_mesh_topological`). Raised whenever that output
/// changes for the same request, so a stored mesh made by an older sequence
/// is not reused (C11). Distinct from the worker protocol's version.
pub const MESH_PIPELINE_VERSION: u32 = 1;

/// How a request's element size is chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SizePolicy {
    /// The user's `mesh_size`, which always wins.
    User { h: f64 },
    /// Today's automatic size from the body's features
    /// (`reify_kernel_gmsh::auto_size::auto_mesh_size_from_features`),
    /// resolved where the kernel is reachable, in the worker.
    Default,
}

/// One self-contained request to mesh a body.
#[derive(Debug, Clone)]
pub struct MeshRequest {
    pub body: Arc<TessellatedBody>,
    pub size: SizePolicy,
    pub order: ElementOrderTag,
    /// The host's element budget: a request estimated to make more
    /// tetrahedra than this is refused before the volume is generated.
    pub budget: u64,
}

/// What a refused mesh request explains.
#[derive(Debug, Clone, PartialEq)]
pub enum MeshError {
    /// The mesher refused the body at `stage`, with its own message.
    Geometry { stage: MeshStage, message: String },
    /// The body's identity could not be carried through the mesher.
    TopologyInvalid(IdentityBuildError),
    /// The mesher reported success at `stage` but produced nothing.
    EmptyResult { stage: MeshStage },
    /// The estimated tetrahedron count exceeds the host's budget.
    BudgetExceeded { estimated: u64, budget: u64 },
    /// The element size is not a finite positive length.
    InvalidSize { h: f64 },
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Geometry { stage, message } => {
                write!(f, "the mesher refused the body at {stage}: {message}")
            }
            Self::TopologyInvalid(error) => {
                write!(f, "the body's identity did not survive meshing: {error}")
            }
            Self::EmptyResult { stage } => {
                write!(f, "the mesher produced nothing at {stage}")
            }
            Self::BudgetExceeded { estimated, budget } => write!(
                f,
                "the mesh would hold an estimated {estimated} tetrahedra, over the budget \
                 of {budget}"
            ),
            Self::InvalidSize { h } => {
                write!(f, "the element size {h} is not a finite positive length")
            }
        }
    }
}

impl std::error::Error for MeshError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts that `shown` names every value, each as it formats on its own.
    fn assert_names(shown: &dyn std::fmt::Display, values: &[&dyn std::fmt::Display]) {
        let text = shown.to_string();
        for value in values {
            let value = value.to_string();
            assert!(text.contains(&value), "{text:?} does not name {value}");
        }
    }

    fn lost(why: WorkerLoss) -> MeshError {
        MeshError::WorkerLost { why }
    }

    #[test]
    fn each_mesh_error_names_its_values() {
        assert_names(
            &MeshError::BudgetExceeded {
                estimated: 123_457,
                budget: 98_765,
            },
            &[&123_457, &98_765],
        );
        assert_names(&MeshError::InvalidSize { h: -0.375 }, &[&-0.375]);
        assert_names(
            &MeshError::Geometry {
                stage: MeshStage::Classify,
                message: "PLC error: segments intersect".to_string(),
            },
            &[&MeshStage::Classify, &"PLC error: segments intersect"],
        );
        assert_names(
            &MeshError::TopologyInvalid(IdentityBuildError::CurveJoinsNoEdge {
                faces: vec![41, 43],
            }),
            &[&41, &43],
        );
        assert_names(
            &MeshError::EmptyResult {
                stage: MeshStage::Volume,
            },
            &[&MeshStage::Volume],
        );

        // A lost worker names every value of its loss.
        assert_names(&lost(WorkerLoss::Exited { code: 77 }), &[&77]);
        assert_names(&lost(WorkerLoss::Signalled { signal: 11 }), &[&11]);
        let after = std::time::Duration::from_millis(1_250);
        assert_names(
            &lost(WorkerLoss::Deadline { after }),
            &[&format!("{after:?}")],
        );
        assert_names(&lost(WorkerLoss::Cancelled), &[&"cancelled"]);
        assert_names(
            &lost(WorkerLoss::Garbled {
                reason: "a frame of 9 bytes ended after 4".to_string(),
            }),
            &[&"a frame of 9 bytes ended after 4"],
        );

        let first = std::path::PathBuf::from("/opt/first/reify-mesh-worker");
        let second = std::path::PathBuf::from("/opt/second/reify-mesh-worker");
        assert_names(
            &lost(WorkerLoss::Unstarted(StartError::NotFound {
                tried: vec![first.clone(), second.clone()],
            })),
            &[&first.display(), &second.display()],
        );
        assert_names(
            &lost(WorkerLoss::Unstarted(StartError::Spawn {
                program: first.clone(),
                reason: "permission denied".to_string(),
            })),
            &[&first.display(), &"permission denied"],
        );
        assert_names(
            &lost(WorkerLoss::Unstarted(StartError::Handshake {
                program: second.clone(),
                loss: Box::new(WorkerLoss::Exited { code: 66 }),
            })),
            &[&second.display(), &66],
        );
        assert_names(
            &lost(WorkerLoss::Unstarted(StartError::ProtocolMismatch {
                ours: 41,
                theirs: 43,
            })),
            &[&41, &43],
        );
        assert_names(
            &lost(WorkerLoss::Unstarted(StartError::GmshUnavailable {
                reason: "gmsh::initialize failed".to_string(),
            })),
            &[&"gmsh::initialize failed"],
        );
    }

    #[test]
    fn a_mesh_error_is_a_std_error() {
        let error: Box<dyn std::error::Error> = Box::new(MeshError::InvalidSize { h: 0.0 });
        assert!(!error.to_string().is_empty());
    }
}
