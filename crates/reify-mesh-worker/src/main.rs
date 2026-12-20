//! The gmsh meshing worker: a separate process that meshes one request at a
//! time for the engine, so a crash or hang inside gmsh costs a worker, never
//! reify (PRD `docs/prds/fea-on-the-core.md` 5.2, the meshing plan's C9).
//!
//! It speaks [`reify_meshing::protocol`] on stdin and stdout: a handshake,
//! then one reply per request. Its stdout is moved to a private descriptor
//! first, so anything else that prints to stdout (gmsh, a dependency) lands
//! on stderr and cannot corrupt a frame. Built with `fault-injection` (the
//! verify gate's prebuild), it honours the fault a request carries and
//! answers probes; a shipped worker ignores faults.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::FromRawFd;

use reify_kernel_gmsh::register::GMSH_KERNEL_VERSION;
use reify_kernel_gmsh::{GmshMeshError, SizeSpec, init, run_mesh_topological};
use reify_meshing::protocol::{
    self, FrameError, GMSH_UNAVAILABLE_EXIT_CODE, HandshakeAnswer, HandshakeReply, Hello,
    LIFE_PIPE_FD, PROTOCOL_VERSION, Reply, Request,
};
use reify_meshing::wire::{MeshErrorWire, MeshReportWire};
use reify_meshing::{MeshError, MeshReport, MeshRequest, SizePolicy};

/// Why the worker ends, and with which exit code.
#[derive(Debug, PartialEq)]
struct Exit {
    code: i32,
    reason: String,
}

fn main() {
    let mut replies = match protocol_stream() {
        Ok(replies) => replies,
        Err(error) => {
            eprintln!("reify-mesh-worker: cannot move the protocol off stdout: {error}");
            std::process::exit(protocol::BAD_FRAME_EXIT_CODE);
        }
    };
    let exit = serve(&mut io::stdin().lock(), &mut replies);
    eprintln!("reify-mesh-worker: {}", exit.reason);
    std::process::exit(exit.code);
}

/// Moves the reply stream off descriptor 1 onto a private close-on-exec
/// descriptor above [`LIFE_PIPE_FD`], and points descriptor 1 at stderr.
fn protocol_stream() -> io::Result<File> {
    // SAFETY: fcntl and dup2 act on this process's own descriptor table; the
    // duplicate is owned by the returned File alone.
    unsafe {
        let replies = libc::fcntl(libc::STDOUT_FILENO, libc::F_DUPFD_CLOEXEC, LIFE_PIPE_FD + 1);
        if replies == -1 {
            return Err(io::Error::last_os_error());
        }
        if libc::dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO) == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_fd(replies))
    }
}

/// The handshake, then one reply per request, until the request stream ends
/// or gmsh becomes unavailable.
fn serve(requests: &mut impl Read, replies: &mut impl Write) -> Exit {
    match protocol::read_frame::<Hello>(requests) {
        Ok(_) => {}
        Err(error) => return stream_failed(error),
    }
    let handshake = match initialise_gmsh() {
        Ok(()) => HandshakeAnswer::Ready {
            gmsh_version: GMSH_KERNEL_VERSION.to_string(),
            fault_injection: cfg!(feature = "fault-injection"),
        },
        Err(reason) => HandshakeAnswer::Unavailable { reason },
    };
    let unavailable = match &handshake {
        HandshakeAnswer::Unavailable { reason } => Some(reason.clone()),
        HandshakeAnswer::Ready { .. } => None,
    };
    let reply = HandshakeReply {
        protocol_version: PROTOCOL_VERSION,
        answer: handshake,
    };
    if let Err(error) = protocol::write_frame(replies, &reply) {
        return stream_failed(error);
    }
    if let Some(reason) = unavailable {
        return Exit {
            code: GMSH_UNAVAILABLE_EXIT_CODE,
            reason: format!("gmsh could not be initialised: {reason}"),
        };
    }
    loop {
        let reply = match protocol::read_frame::<Request>(requests) {
            Ok(request) => answer(request),
            Err(error) => return stream_failed(error),
        };
        match reply {
            Ok(reply) => {
                if let Err(error) = protocol::write_frame(replies, &reply) {
                    return stream_failed(error);
                }
            }
            Err(exit) => return exit,
        }
    }
}

/// The request stream ended, or a frame could not be read or written.
fn stream_failed(error: FrameError) -> Exit {
    match error {
        FrameError::EndOfStream => Exit {
            code: 0,
            reason: "the request stream ended".to_string(),
        },
        other => Exit {
            code: protocol::BAD_FRAME_EXIT_CODE,
            reason: format!("the protocol stream failed: {other}"),
        },
    }
}

/// Initialises gmsh under its lock, so a worker whose gmsh cannot start
/// says so at the handshake.
fn initialise_gmsh() -> Result<(), String> {
    let _guard = init::lock().map_err(|error| error.to_string())?;
    init::try_ensure_initialized().map_err(|error| error.to_string())
}

/// The reply to one request, or the exit it calls for.
fn answer(request: Request) -> Result<Reply, Exit> {
    match request {
        Request::Mesh { request } => mesh(MeshRequest::from(request)),
        Request::Probe => probe(),
    }
}

/// Meshes `request`, or injects its fault instead.
fn mesh(request: MeshRequest) -> Result<Reply, Exit> {
    if let Some(reply) = request.fault.and_then(faults::inject) {
        return Ok(reply);
    }
    let MeshRequest {
        body,
        size,
        order,
        budget,
        fault: _,
    } = request;
    match run_mesh_topological(&body, size_spec(size), order, budget) {
        Ok((volume, identity, diagnostics)) => {
            let report = MeshReport {
                volume,
                identity,
                h: diagnostics.h,
                estimated_tets: diagnostics.estimated_tets,
            };
            let report = MeshReportWire::try_from(report)
                .expect("run_mesh_topological returns no boundary attribution");
            Ok(Reply::Meshed(report))
        }
        Err(error) => answer_for(error).map(refused),
    }
}

fn refused(error: MeshError) -> Reply {
    Reply::Refused(MeshErrorWire::try_from(error).expect("a kernel refusal is never WorkerLost"))
}

/// A kernel refusal as the worker's answer, variant for variant; gmsh
/// becoming unavailable is an exit instead, so the client starts a fresh
/// worker.
fn answer_for(error: GmshMeshError) -> Result<MeshError, Exit> {
    Ok(match error {
        GmshMeshError::Geometry { stage, message } => MeshError::Geometry { stage, message },
        GmshMeshError::TopologyInvalid(error) => MeshError::TopologyInvalid(error),
        GmshMeshError::EmptyResult { stage } => MeshError::EmptyResult { stage },
        GmshMeshError::BudgetExceeded { estimated, budget } => {
            MeshError::BudgetExceeded { estimated, budget }
        }
        GmshMeshError::InvalidSize { h } => MeshError::InvalidSize { h },
        GmshMeshError::LibraryUnavailable { .. } => {
            return Err(Exit {
                code: GMSH_UNAVAILABLE_EXIT_CODE,
                reason: error.to_string(),
            });
        }
    })
}

/// The kernel's size for a request's policy.
fn size_spec(size: SizePolicy) -> SizeSpec {
    match size {
        SizePolicy::User { h } => SizeSpec::Uniform { h },
        SizePolicy::Default => SizeSpec::FromFeatures,
    }
}

/// gmsh's options and model as they stand, or that this worker does not
/// probe.
fn probe() -> Result<Reply, Exit> {
    faults::probe().map_err(|reason| Exit {
        code: GMSH_UNAVAILABLE_EXIT_CODE,
        reason: format!("gmsh could not be probed: {reason}"),
    })
}

/// What only a `fault-injection` worker does.
#[cfg(feature = "fault-injection")]
mod faults {
    use reify_ir::MeshStage;
    use reify_kernel_gmsh::option_scope::{
        GMSH_SIZE_OPTION_DEFAULTS, SEQUENCE_OPTION_RESTING_VALUES,
    };
    use reify_kernel_gmsh::{ffi, init};
    use reify_meshing::Fault;
    use reify_meshing::protocol::{ProbeReport, Reply};
    use reify_meshing::wire::{MeshErrorWire, MeshStageWire};

    /// Injects `fault` in place of meshing: the reply to send, or none when
    /// the worker dies or hangs instead.
    pub(crate) fn inject(fault: Fault) -> Option<Reply> {
        match fault {
            Fault::Segv => {
                // SAFETY: restores the default action (std installs a
                // handler for stack overflows) and raises the signal, which
                // ends the process.
                unsafe {
                    libc::signal(libc::SIGSEGV, libc::SIG_DFL);
                    libc::raise(libc::SIGSEGV);
                }
                unreachable!("SIGSEGV with its default action ends the process")
            }
            Fault::Hang => loop {
                std::thread::park();
            },
            Fault::Geometry => Some(Reply::Refused(MeshErrorWire::Geometry {
                stage: MeshStageWire::from(MeshStage::Volume),
                message: "injected fault: Geometry".to_string(),
            })),
        }
    }

    /// Reads, under gmsh's lock, each option a request writes and the size
    /// of the model.
    pub(crate) fn probe() -> Result<Reply, String> {
        let _guard = init::lock().map_err(|error| error.to_string())?;
        let options = GMSH_SIZE_OPTION_DEFAULTS
            .into_iter()
            .chain(SEQUENCE_OPTION_RESTING_VALUES)
            .map(|(option, _)| {
                ffi::option_get_number(option)
                    .map(|value| (option.to_string(), value))
                    .map_err(|error| format!("{option}: {error}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut entities_by_dim = [0; 4];
        for (dim, count) in (0_i32..).zip(entities_by_dim.iter_mut()) {
            *count = ffi::get_entity_tags(dim)
                .map_err(|error| error.to_string())?
                .len();
        }
        let (nodes, _) = ffi::get_nodes_all().map_err(|error| error.to_string())?;
        Ok(Reply::Probed(ProbeReport {
            options,
            entities_by_dim,
            nodes: nodes.len(),
        }))
    }
}

/// A shipped worker ignores faults and does not probe.
#[cfg(not(feature = "fault-injection"))]
mod faults {
    use reify_meshing::Fault;
    use reify_meshing::protocol::Reply;

    pub(crate) fn inject(_fault: Fault) -> Option<Reply> {
        None
    }

    pub(crate) fn probe() -> Result<Reply, String> {
        Ok(Reply::ProbeNotBuilt)
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::{IdentityBuildError, MeshStage};
    use reify_kernel_gmsh::{GmshMeshError, SizeSpec};
    use reify_meshing::protocol::GMSH_UNAVAILABLE_EXIT_CODE;
    use reify_meshing::{MeshError, SizePolicy};

    use super::*;

    #[test]
    fn every_kernel_refusal_converts_variant_for_variant() {
        let cases = [
            (
                GmshMeshError::Geometry {
                    stage: MeshStage::Classify,
                    message: "segments intersect".to_string(),
                },
                MeshError::Geometry {
                    stage: MeshStage::Classify,
                    message: "segments intersect".to_string(),
                },
            ),
            (
                GmshMeshError::TopologyInvalid(IdentityBuildError::CurveJoinsNoEdge {
                    faces: vec![3, 5],
                }),
                MeshError::TopologyInvalid(IdentityBuildError::CurveJoinsNoEdge {
                    faces: vec![3, 5],
                }),
            ),
            (
                GmshMeshError::EmptyResult {
                    stage: MeshStage::Volume,
                },
                MeshError::EmptyResult {
                    stage: MeshStage::Volume,
                },
            ),
            (
                GmshMeshError::BudgetExceeded {
                    estimated: 70_001,
                    budget: 7,
                },
                MeshError::BudgetExceeded {
                    estimated: 70_001,
                    budget: 7,
                },
            ),
            (
                GmshMeshError::InvalidSize { h: -0.5 },
                MeshError::InvalidSize { h: -0.5 },
            ),
        ];
        for (kernel, answered) in cases {
            assert_eq!(answer_for(kernel), Ok(answered));
        }
        assert_eq!(
            answer_for(GmshMeshError::LibraryUnavailable {
                reason: "finalized".to_string(),
            }),
            Err(Exit {
                code: GMSH_UNAVAILABLE_EXIT_CODE,
                reason: "gmsh is unavailable in this process: finalized".to_string(),
            })
        );
    }

    #[test]
    fn the_size_policy_maps_to_the_kernel_size_spec() {
        assert_eq!(
            size_spec(SizePolicy::User { h: 0.125 }),
            SizeSpec::Uniform { h: 0.125 }
        );
        assert_eq!(size_spec(SizePolicy::Default), SizeSpec::FromFeatures);
    }
}
