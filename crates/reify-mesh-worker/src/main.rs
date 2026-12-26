//! The gmsh meshing worker: a separate process that meshes one request at a
//! time for the engine, so a crash or hang inside gmsh costs a worker, never
//! reify (PRD `docs/prds/fea-on-the-core.md` 5.2, the meshing plan's C9).
//!
//! It refuses to run without its life pipe on
//! [`protocol::LIFE_PIPE_FD`], and ends itself with
//! [`protocol::LIFE_PIPE_EXIT_CODE`] when that pipe reads end-of-file, which
//! is when its client drops it or the client's process ends by any route.
//! That is its one way out: the end of the request stream only parks it.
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
    LIFE_PIPE_EXIT_CODE, LIFE_PIPE_FD, NO_LIFE_PIPE_EXIT_CODE, PROTOCOL_VERSION, Reply, Request,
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
    if !life_pipe_is_open() {
        eprintln!(
            "reify-mesh-worker: descriptor {LIFE_PIPE_FD}, the life pipe, is not open; a \
             worker nothing would end refuses to serve (start it through reify)"
        );
        std::process::exit(NO_LIFE_PIPE_EXIT_CODE);
    }
    watch_the_life_pipe();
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

/// Whether [`LIFE_PIPE_FD`] is an open descriptor.
fn life_pipe_is_open() -> bool {
    // SAFETY: F_GETFD only reads the descriptor's flags.
    unsafe { libc::fcntl(LIFE_PIPE_FD, libc::F_GETFD) != -1 }
}

/// Starts the thread that ends the process, with no destructors and no gmsh
/// teardown, when the life pipe reads end-of-file or fails: whatever the
/// main thread is doing, a long generate or a parked hang included.
fn watch_the_life_pipe() {
    std::thread::spawn(|| {
        let mut byte = [0_u8; 1];
        loop {
            // SAFETY: reads into a one-byte buffer this thread owns.
            let read = unsafe { libc::read(LIFE_PIPE_FD, byte.as_mut_ptr().cast(), 1) };
            let interrupted =
                read == -1 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted;
            if read <= 0 && !interrupted {
                // SAFETY: _exit ends the process at once; nothing after it runs.
                unsafe { libc::_exit(LIFE_PIPE_EXIT_CODE) };
            }
        }
    });
}

/// Waits for the life pipe to end the process: the client has stopped
/// talking to this worker, and its end is the client's to signal.
fn park_until_the_life_pipe_ends() -> ! {
    loop {
        std::thread::park();
    }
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

/// The handshake, then one reply per request, until gmsh becomes
/// unavailable or a request cannot be read. When the client stops talking
/// (the request stream ends, or a reply cannot be written) the worker parks
/// until its life pipe ends it.
fn serve(requests: &mut impl Read, replies: &mut impl Write) -> Exit {
    if let Err(error) = protocol::read_frame::<Hello>(requests) {
        return request_failed(error);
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
    if protocol::write_frame(replies, &reply).is_err() {
        park_until_the_life_pipe_ends();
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
            Err(error) => return request_failed(error),
        };
        match reply {
            Ok(reply) => {
                if protocol::write_frame(replies, &reply).is_err() {
                    park_until_the_life_pipe_ends();
                }
            }
            Err(exit) => return exit,
        }
    }
}

/// A request could not be read. The stream's end, clean or inside a frame,
/// is the client going quiet, so the worker parks; anything else is a
/// broken protocol, and the worker exits.
fn request_failed(error: FrameError) -> Exit {
    match error {
        FrameError::EndOfStream | FrameError::Truncated { .. } => park_until_the_life_pipe_ends(),
        other => Exit {
            code: protocol::BAD_FRAME_EXIT_CODE,
            reason: format!("a request could not be read: {other}"),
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

    /// Each kernel refusal the worker answers, with the answer it must give.
    fn kernel_refusals_and_answers() -> [(GmshMeshError, MeshError); 5] {
        [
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
        ]
    }

    #[test]
    fn every_kernel_refusal_converts_variant_for_variant() {
        for (kernel, answered) in kernel_refusals_and_answers() {
            assert_eq!(answer_for(kernel), Ok(answered));
        }
        let unavailable = GmshMeshError::LibraryUnavailable {
            reason: "finalized".to_string(),
        };
        assert_eq!(
            answer_for(unavailable.clone()),
            Err(Exit {
                code: GMSH_UNAVAILABLE_EXIT_CODE,
                reason: unavailable.to_string(),
            })
        );
    }

    /// The engine inherits the worker's stderr, so a person reads the exit
    /// reason: it must say why gmsh is unavailable. `LibraryUnavailable` has
    /// no `MeshError` counterpart, so the `Display` parity test does not
    /// reach it; this names the cause without pinning the wording around it.
    #[test]
    fn the_unavailable_exit_reason_names_its_cause() {
        let cause = "finalized";
        let unavailable = GmshMeshError::LibraryUnavailable {
            reason: cause.to_string(),
        };
        let exit = answer_for(unavailable)
            .expect_err("gmsh becoming unavailable is an exit, not an answer");
        assert!(
            exit.reason.contains(cause),
            "the exit reason {:?} should name its cause {cause:?}",
            exit.reason
        );
    }

    /// The two enums' `Display` wording must stay in step, the worker naming
    /// gmsh as "the mesher".
    #[test]
    fn each_answered_refusal_reads_as_the_kernels_with_gmsh_named_the_mesher() {
        for (kernel, _) in kernel_refusals_and_answers() {
            let kernel_text = kernel.to_string();
            let expected = match kernel_text.strip_prefix("gmsh ") {
                Some(rest) => format!("the mesher {rest}"),
                None => kernel_text.clone(),
            };
            let answered = answer_for(kernel).expect("a mesh refusal is answered, not an exit");
            assert_eq!(
                answered.to_string(),
                expected,
                "the worker's answer to the kernel refusal {kernel_text:?}"
            );
        }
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
