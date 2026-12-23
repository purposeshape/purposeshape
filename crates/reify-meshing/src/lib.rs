//! The meshing service's shared vocabulary: what a mesh request carries, how
//! its size is chosen, and what a refused request explains.
//!
//! A spine crate: both the engine and the gmsh worker depend on it, and it
//! depends on neither, so the kernel's own error (`GmshMeshError` in
//! `reify-kernel-gmsh`) converts into [`MeshError`] variant for variant in the
//! worker. Each type, field and variant is added by the leaf that first
//! produces it (the meshing plan's C3 rule). The wire forms ([`wire`]) mirror
//! these types for the protocol, which reify-ir's types are not serialised
//! for. Contract:
//! `docs/prds/fea-on-the-core.md` §6 and `docs/prds/v0_6/meshing-service.md`
//! §5 C3.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use reify_ir::{
    ElementOrderTag, IdentityBuildError, MeshIdentity, MeshStage, TessellatedBody, VolumeMesh,
};

pub mod client;
pub mod protocol;
pub mod wire;

pub use client::{WorkerConfig, WorkerMeshService, WorkerProcess};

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
    /// A fault the worker injects in place of meshing, honoured only by a
    /// worker built with `fault-injection`. Carried in the request, not in
    /// the worker's environment, so a respawned worker is healthy (PRD 5.7).
    pub fault: Option<Fault>,
}

/// A fault a `fault-injection` worker injects in place of meshing; a shipped
/// worker ignores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fault {
    /// The worker dies of SIGSEGV, as a crash inside gmsh would.
    Segv,
    /// The worker never answers.
    Hang,
    /// The worker refuses the body as gmsh would refuse a bad one.
    Geometry,
}

/// What a worker answers for a request it meshed.
#[derive(Debug, Clone)]
pub struct MeshReport {
    /// The volume mesh; its `boundary` attribution is always `None`, since
    /// [`Self::identity`] carries the body's identity.
    pub volume: VolumeMesh,
    /// Which body ordinal each boundary node lies on.
    pub identity: MeshIdentity,
    /// The element size the mesher was given.
    pub h: f64,
    /// The tetrahedron count the element budget was checked against.
    pub estimated_tets: u64,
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
    /// The worker was lost before it answered: Q20's passing fault, never
    /// stored. Only the client says this; no worker answers it.
    WorkerLost { why: WorkerLoss },
    /// The request was cancelled `at` a point where it held no worker, or
    /// had sent its worker nothing, so no worker was ended. Never stored, and
    /// only the client says it. A request cancelled once sent is
    /// `WorkerLost { why: WorkerLoss::Cancelled }` instead: that cancel ends
    /// its worker.
    Cancelled { at: CancelPoint },
}

/// Where a request was cancelled without ending a worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelPoint {
    /// Before it looked for a worker.
    BeforeLease,
    /// While it waited for a worker to come free.
    AwaitingWorker,
    /// On its worker, before the request was sent to it; the worker serves
    /// on.
    BeforeSend,
}

impl fmt::Display for CancelPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BeforeLease => "before it took a worker",
            Self::AwaitingWorker => "while it waited for a worker",
            Self::BeforeSend => "before it was sent to its worker",
        })
    }
}

/// How a worker was lost before it answered a request.
#[derive(Debug, Clone, PartialEq)]
pub enum WorkerLoss {
    /// The worker exited with `code` without answering.
    Exited { code: i32 },
    /// The worker was killed by `signal`.
    Signalled { signal: i32 },
    /// The worker did not answer within the deadline `after`, and was killed.
    Deadline { after: Duration },
    /// The request was cancelled after it was sent, which killed its worker.
    /// A cancel that ends no worker is [`MeshError::Cancelled`].
    Cancelled,
    /// No worker could be started to answer it.
    Unstarted(StartError),
    /// The worker's answer could not be read as a reply.
    Garbled { reason: String },
    /// The worker ended, but how it ended could not be learned: it could not
    /// be reaped, or its status carried neither a code nor a signal.
    EndUnknown { reason: String },
}

impl fmt::Display for WorkerLoss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exited { code } => write!(f, "the worker exited with code {code}"),
            Self::Signalled { signal } => write!(f, "the worker was killed by signal {signal}"),
            Self::Deadline { after } => {
                write!(
                    f,
                    "the worker did not answer within {after:?} and was killed"
                )
            }
            Self::Cancelled => {
                f.write_str("the request was cancelled after it was sent, which killed its worker")
            }
            Self::Unstarted(error) => write!(f, "no worker could be started: {error}"),
            Self::Garbled { reason } => write!(f, "the worker's reply was unreadable: {reason}"),
            Self::EndUnknown { reason } => {
                write!(
                    f,
                    "the worker ended, and how could not be learned: {reason}"
                )
            }
        }
    }
}

/// Why a worker could not be started.
#[derive(Debug, Clone, PartialEq)]
pub enum StartError {
    /// No worker binary was found at any of the paths `tried`.
    NotFound { tried: Vec<PathBuf> },
    /// The operating system would not start `program`.
    Spawn { program: PathBuf, reason: String },
    /// `program` started but was lost before it finished the handshake.
    Handshake {
        program: PathBuf,
        loss: Box<WorkerLoss>,
    },
    /// The worker speaks protocol `theirs`; this client speaks `ours`.
    ProtocolMismatch { ours: u32, theirs: u32 },
    /// The worker started but could not initialise gmsh.
    GmshUnavailable { reason: String },
    /// `program` finished its handshake reporting gmsh `theirs`, and the
    /// service's first worker reported gmsh `first` (PRD L7: the gmsh version
    /// comes from the handshake, and one service answers under one version).
    GmshVersionMismatch {
        program: PathBuf,
        first: String,
        theirs: String,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { tried } => {
                write!(
                    f,
                    "no mesh worker was found (set {} to name one); tried",
                    client::WORKER_ENV
                )?;
                for path in tried {
                    write!(f, " {}", path.display())?;
                }
                Ok(())
            }
            Self::Spawn { program, reason } => {
                write!(
                    f,
                    "the mesh worker {} would not start: {reason}",
                    program.display()
                )
            }
            Self::Handshake { program, loss } => write!(
                f,
                "the mesh worker {} did not finish its handshake: {loss}",
                program.display()
            ),
            Self::ProtocolMismatch { ours, theirs } => write!(
                f,
                "the mesh worker speaks protocol {theirs}, and this client protocol {ours}"
            ),
            Self::GmshUnavailable { reason } => {
                write!(f, "the mesh worker could not initialise gmsh: {reason}")
            }
            Self::GmshVersionMismatch {
                program,
                first,
                theirs,
            } => write!(
                f,
                "the mesh worker {} reports gmsh {theirs}, and this service's first worker \
                 reported gmsh {first}",
                program.display()
            ),
        }
    }
}

impl std::error::Error for StartError {}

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
            Self::WorkerLost { why } => write!(f, "the mesh worker was lost: {why}"),
            Self::Cancelled { at } => {
                write!(f, "the request was cancelled {at}, and no worker was ended")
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
        assert_names(&lost(WorkerLoss::Cancelled), &[&"cancelled", &"killed"]);
        // A cancel that ends no worker names where it was cancelled, and
        // claims no lost or killed worker.
        for at in [
            CancelPoint::BeforeLease,
            CancelPoint::AwaitingWorker,
            CancelPoint::BeforeSend,
        ] {
            let cancelled = MeshError::Cancelled { at };
            assert_names(&cancelled, &[&"cancelled", &at, &"no worker was ended"]);
            let text = cancelled.to_string();
            assert!(
                !text.contains("lost") && !text.contains("killed"),
                "{text:?} claims a worker was lost"
            );
        }
        assert_names(
            &lost(WorkerLoss::Garbled {
                reason: "a frame of 9 bytes ended after 4".to_string(),
            }),
            &[&"a frame of 9 bytes ended after 4"],
        );
        assert_names(
            &lost(WorkerLoss::EndUnknown {
                reason: "waitpid: ECHILD".to_string(),
            }),
            &[&"waitpid: ECHILD"],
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
        assert_names(
            &lost(WorkerLoss::Unstarted(StartError::GmshVersionMismatch {
                program: second.clone(),
                first: "4.15.2".to_string(),
                theirs: "4.13.1".to_string(),
            })),
            &[&second.display(), &"4.15.2", &"4.13.1"],
        );
    }

    #[test]
    fn a_mesh_error_is_a_std_error() {
        let error: Box<dyn std::error::Error> = Box::new(MeshError::InvalidSize { h: 0.0 });
        assert!(!error.to_string().is_empty());
    }
}
