//! The client: finds the worker binary, starts workers tied to this
//! process's life, and asks them to mesh (PRD `docs/prds/fea-on-the-core.md`
//! 5.2, the meshing plan's C9).
//!
//! [`WorkerProcess`] is one worker: its request and reply pipes, and the
//! write end of its life pipe, which only this process holds. When this
//! process ends by any route the life pipe reads end-of-file and the worker
//! ends itself, so no worker outlives reify (PRD §6 invariant 3).
//! [`WorkerMeshService`] is a pool of up to N of them.

use std::ffi::{CString, OsStr};
use std::io::{self, Read};
use std::num::NonZeroUsize;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::protocol::{
    self, FrameError, HandshakeAnswer, Hello, LIFE_PIPE_FD, PROTOCOL_VERSION, ProbeReport, Reply,
    Request, VersionedReply,
};
use crate::wire::MeshRequestWire;
use crate::{CancelPoint, MeshError, MeshReport, MeshRequest, StartError, WorkerLoss};

/// The environment variable naming the worker binary, which wins over the
/// binary beside the running one.
pub const WORKER_ENV: &str = "REIFY_MESH_WORKER";

/// The worker binary's file name, looked for beside the running binary.
pub const WORKER_BINARY_NAME: &str = "reify-mesh-worker";

/// How long a started worker has to answer its handshake, which initialises
/// gmsh. Separate from a request's deadline.
pub const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(60);

/// How often a wait for a reply wakes to ask whether it was cancelled.
pub const CANCEL_POLL: Duration = Duration::from_millis(50);

/// How long a dropped worker has to end on its closed life pipe before it is
/// killed.
const DROP_GRACE: Duration = Duration::from_secs(5);

/// The worker binary: the one `variable` names when it is set and not empty,
/// else the one beside `current_exe`. Either must be an executable regular
/// file; a named worker that is not is reported, never replaced by the
/// sibling.
// G-allow: the engine's worker discovery; its caller, the program-owned pool, lands in δ₃ #12320
pub fn discover_worker(
    variable: Option<&OsStr>,
    current_exe: &Path,
) -> Result<PathBuf, StartError> {
    let candidate = match variable {
        Some(named) if !named.is_empty() => PathBuf::from(named),
        _ => match current_exe.parent() {
            Some(dir) => dir.join(WORKER_BINARY_NAME),
            None => return Err(StartError::NotFound { tried: Vec::new() }),
        },
    };
    if is_executable_file(&candidate) {
        Ok(candidate)
    } else {
        Err(StartError::NotFound {
            tried: vec![candidate],
        })
    }
}

/// [`discover_worker`] over this process's `REIFY_MESH_WORKER` and its own
/// binary.
// G-allow: the engine's worker discovery; its caller, the program-owned pool, lands in δ₃ #12320
pub fn discover_worker_from_env() -> Result<PathBuf, StartError> {
    let variable = std::env::var_os(WORKER_ENV);
    let current_exe = std::env::current_exe().map_err(|error| StartError::NotFound {
        tried: vec![PathBuf::from(format!("<the running binary: {error}>"))],
    })?;
    discover_worker(variable.as_deref(), &current_exe)
}

/// A regular file (symlinks followed) that `access(2)` lets this process
/// execute.
fn is_executable_file(path: &Path) -> bool {
    if !std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return false;
    }
    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `c_path` is a valid NUL-terminated string that outlives the call.
    unsafe { libc::access(c_path.as_ptr(), libc::X_OK) == 0 }
}

/// A pipe whose two ends are close-on-exec, so no child inherits either
/// unless it is placed for that child alone.
fn cloexec_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: `fds` is a valid two-element array for pipe2 to fill.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pipe2 succeeded, so both descriptors are open and owned by no
    // one else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// Places `read_end` on [`LIFE_PIPE_FD`] in the child, open across exec. Run
/// between fork and exec, so it calls async-signal-safe functions only.
fn place_life_pipe(read_end: i32) -> io::Result<()> {
    // SAFETY: dup2 and fcntl are async-signal-safe and touch only the
    // child's descriptor table.
    let placed = unsafe {
        if read_end == LIFE_PIPE_FD {
            // dup2 onto itself would keep close-on-exec; clear it instead.
            libc::fcntl(read_end, libc::F_SETFD, 0)
        } else {
            // dup2's new descriptor is not close-on-exec.
            libc::dup2(read_end, LIFE_PIPE_FD)
        }
    };
    if placed == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// How a worker was lost while a reply was awaited.
enum Lost {
    /// The reply pipe ended, or the request pipe refused a write: the worker
    /// is gone, and its exit status says why.
    EndOfStream,
    /// No whole reply within this deadline.
    Deadline(Duration),
    Cancelled,
    /// The reply could not be read as a frame.
    Garbled(String),
}

/// The worker's exit status as a loss.
fn loss_of(status: ExitStatus) -> WorkerLoss {
    match (status.signal(), status.code()) {
        (Some(signal), _) => WorkerLoss::Signalled { signal },
        (None, Some(code)) => WorkerLoss::Exited { code },
        (None, None) => WorkerLoss::EndUnknown {
            reason: format!("its status {status} carries neither a code nor a signal"),
        },
    }
}

/// Waits up to `timeout` (at least a millisecond) for `fd` to be readable or
/// hung up. `false` on a timeout or an interrupted wait.
fn poll_readable(fd: &impl AsRawFd, timeout: Duration) -> io::Result<bool> {
    let mut pollfd = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let millis = i32::try_from(timeout.as_millis())
        .unwrap_or(i32::MAX)
        .max(1);
    // SAFETY: `pollfd` is one valid pollfd for the duration of the call.
    match unsafe { libc::poll(&mut pollfd, 1, millis) } {
        -1 => {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                Ok(false)
            } else {
                Err(error)
            }
        }
        ready => Ok(ready > 0),
    }
}

/// Waits up to `grace` on a pidfd for `child` to end, without reaping it.
/// `false` if it runs on, or if its end cannot be awaited.
fn awaits_exit(child: &Child, grace: Duration) -> bool {
    let Ok(pid) = libc::pid_t::try_from(child.id()) else {
        return false;
    };
    // SAFETY: pidfd_open takes a pid and flags and returns a new descriptor
    // or -1. `child` is not reaped yet, so `pid` is still its own.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    let Ok(fd) = i32::try_from(fd) else {
        return false;
    };
    if fd < 0 {
        return false;
    }
    // SAFETY: pidfd_open succeeded, so `fd` is open and owned by no one else.
    let pidfd = unsafe { OwnedFd::from_raw_fd(fd) };
    let started = Instant::now();
    loop {
        let remaining = grace.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return false;
        }
        // A pidfd is readable once its process has ended. A timeout ends the
        // loop above; an interrupted wait goes round again.
        match poll_readable(&pidfd, remaining) {
            Ok(true) => return true,
            Ok(false) => {}
            Err(_) => return false,
        }
    }
}

/// One worker process.
pub struct WorkerProcess {
    program: PathBuf,
    child: Child,
    requests: Option<ChildStdin>,
    replies: ChildStdout,
    /// The write end of the worker's life pipe; only this process holds it.
    life: Option<OwnedFd>,
    gmsh_version: String,
    fault_injection: bool,
    /// Set once the worker is lost; every later call answers it.
    lost: Option<WorkerLoss>,
}

impl WorkerProcess {
    /// Starts `program` with its life pipe on [`LIFE_PIPE_FD`] and completes
    /// the handshake: the worker is ready to serve when this returns.
    pub fn spawn(program: &Path) -> Result<Self, StartError> {
        let spawn_error = |error: io::Error| StartError::Spawn {
            program: program.to_path_buf(),
            reason: error.to_string(),
        };
        let (life_read, life_write) = cloexec_pipe().map_err(spawn_error)?;
        let read_end = life_read.as_raw_fd();
        let mut command = Command::new(program);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        // SAFETY: the closure calls async-signal-safe functions only.
        unsafe {
            command.pre_exec(move || place_life_pipe(read_end));
        }
        let mut child = command.spawn().map_err(spawn_error)?;
        // The child holds its own read end now; this process keeps only the
        // write end.
        drop(life_read);
        let requests = child.stdin.take().expect("stdin was piped");
        let replies = child.stdout.take().expect("stdout was piped");
        let mut worker = Self {
            program: program.to_path_buf(),
            child,
            requests: Some(requests),
            replies,
            life: Some(life_write),
            gmsh_version: String::new(),
            fault_injection: false,
            lost: None,
        };
        worker.handshake()?;
        Ok(worker)
    }

    fn handshake(&mut self) -> Result<(), StartError> {
        let program = self.program.clone();
        let failed = |loss: WorkerLoss| StartError::Handshake {
            program: program.clone(),
            loss: Box::new(loss),
        };
        let hello = Hello {
            protocol_version: PROTOCOL_VERSION,
        };
        let payload = self
            .exchange(&hello, HANDSHAKE_DEADLINE, &|| false)
            .map_err(&failed)?;
        let reply = match protocol::decode_handshake_reply(&payload) {
            Ok(VersionedReply::Current(reply)) => reply,
            Ok(VersionedReply::Other { protocol_version }) => {
                return Err(StartError::ProtocolMismatch {
                    ours: PROTOCOL_VERSION,
                    theirs: protocol_version,
                });
            }
            Err(error) => return Err(failed(self.lose(garbled(error)))),
        };
        match reply.answer {
            HandshakeAnswer::Ready {
                gmsh_version,
                fault_injection,
            } => {
                self.gmsh_version = gmsh_version;
                self.fault_injection = fault_injection;
                Ok(())
            }
            HandshakeAnswer::Unavailable { reason } => Err(StartError::GmshUnavailable { reason }),
        }
    }

    /// The worker's process id.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// The program this worker runs.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The gmsh version the worker reported at its handshake.
    pub fn gmsh_version(&self) -> &str {
        &self.gmsh_version
    }

    /// Whether the worker honours a request's fault and answers probes.
    pub fn fault_injection(&self) -> bool {
        self.fault_injection
    }

    /// Whether the worker was lost; a lost worker is reaped and answers its
    /// loss to every request.
    fn is_lost(&self) -> bool {
        self.lost.is_some()
    }

    /// Asks the worker to mesh `request`, waiting up to `deadline` for its
    /// reply. `cancelled` is asked once before the request is sent, and a
    /// request cancelled then answers `Cancelled { at: BeforeSend }` and
    /// leaves the worker serving; it is then asked at least every
    /// [`CANCEL_POLL`] while the reply is awaited. A worker that dies, runs
    /// past the deadline, is cancelled in flight (`WorkerLost { why:
    /// Cancelled }`) or answers garbage is killed, reaped and answered as
    /// [`MeshError::WorkerLost`], as is every later request to it.
    pub fn mesh(
        &mut self,
        request: &MeshRequest,
        deadline: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<MeshReport, MeshError> {
        let frame = Request::Mesh {
            request: MeshRequestWire::from(request),
        };
        let lost = |why| MeshError::WorkerLost { why };
        if let Some(loss) = &self.lost {
            return Err(lost(loss.clone()));
        }
        // Nothing is sent yet, so the worker is still in step with its
        // stream and keeps serving.
        if cancelled() {
            return Err(MeshError::Cancelled {
                at: CancelPoint::BeforeSend,
            });
        }
        match self.ask(&frame, deadline, cancelled).map_err(lost)? {
            Reply::Meshed(report) => Ok(MeshReport::from(report)),
            Reply::Refused(error) => Err(MeshError::from(error)),
            other => Err(lost(self.answered_out_of_turn("a mesh request", &other))),
        }
    }

    /// Asks the worker for gmsh's options and model as they stand, waiting
    /// up to `deadline`.
    pub fn probe(&mut self, deadline: Duration) -> Result<ProbeReport, ProbeError> {
        match self
            .ask(&Request::Probe, deadline, &|| false)
            .map_err(ProbeError::Lost)?
        {
            Reply::Probed(report) => Ok(report),
            Reply::ProbeNotBuilt => Err(ProbeError::NotBuilt),
            other => Err(ProbeError::Lost(
                self.answered_out_of_turn("a probe", &other),
            )),
        }
    }

    /// Sends `request` and reads its reply.
    fn ask(
        &mut self,
        request: &Request,
        deadline: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, WorkerLoss> {
        let payload = self.exchange(request, deadline, cancelled)?;
        protocol::decode_payload(&payload).map_err(|error| self.lose(garbled(error)))
    }

    /// Loses a worker whose reply does not answer what was asked.
    fn answered_out_of_turn(&mut self, asked: &str, reply: &Reply) -> WorkerLoss {
        let answered = match reply {
            Reply::Meshed(_) => "a mesh",
            Reply::Refused(_) => "a refusal",
            Reply::Probed(_) => "a probe report",
            Reply::ProbeNotBuilt => "that it does not probe",
        };
        self.lose(garbled(format!("{asked} was answered with {answered}")))
    }

    /// Sends one frame and waits up to `deadline` for one reply frame's
    /// payload; `cancelled` is asked only while the reply is awaited, and a
    /// frame cancelled then loses its worker as [`WorkerLoss::Cancelled`], as
    /// does any other outcome but a reply. (A caller that may cancel before
    /// sending asks first, as [`Self::mesh`] does.)
    fn exchange<T: serde::Serialize>(
        &mut self,
        frame: &T,
        deadline: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, WorkerLoss> {
        if let Some(loss) = &self.lost {
            return Err(loss.clone());
        }
        // The write itself is not polled: a worker reads each request whole
        // before it works on it, so the write waits only on a reading worker.
        let started = Instant::now();
        let sent = match self.requests.as_mut() {
            Some(requests) => protocol::write_frame(requests, frame),
            None => Err(FrameError::EndOfStream),
        };
        if sent.is_err() {
            return Err(self.lose(Lost::EndOfStream));
        }
        self.wait_for_reply(started, deadline, cancelled)
            .map_err(|lost| self.lose(lost))
    }

    /// Reads exactly one frame from the reply pipe, waking at least every
    /// [`CANCEL_POLL`] to ask `cancelled`, until `deadline` has passed since
    /// `started`. The deadline bounds the whole frame, not only its first
    /// byte.
    fn wait_for_reply(
        &mut self,
        started: Instant,
        deadline: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, Lost> {
        const PREFIX: usize = 4;
        let mut frame: Vec<u8> = Vec::new();
        let mut expected = PREFIX;
        let mut have_len = false;
        loop {
            if frame.len() == expected {
                if have_len {
                    return Ok(frame.split_off(PREFIX));
                }
                let prefix: [u8; PREFIX] = frame[..].try_into().expect("a whole prefix");
                expected = PREFIX + protocol::payload_len(prefix).map_err(garbled)?;
                have_len = true;
                continue;
            }
            let remaining = deadline.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(Lost::Deadline(deadline));
            }
            let readable = poll_readable(&self.replies, remaining.min(CANCEL_POLL))
                .map_err(|error| garbled(format!("waiting for the reply failed: {error}")))?;
            if cancelled() {
                return Err(Lost::Cancelled);
            }
            if readable {
                self.read_into(&mut frame, expected)?;
            }
        }
    }

    /// Reads what is ready of the frame into `frame`, up to `expected` bytes
    /// in all. Called only when the reply pipe is readable, so it does not
    /// block.
    fn read_into(&mut self, frame: &mut Vec<u8>, expected: usize) -> Result<(), Lost> {
        let mut chunk = vec![0; (expected - frame.len()).min(1 << 16)];
        match self.replies.read(&mut chunk) {
            Ok(0) => Err(Lost::EndOfStream),
            Ok(read) => {
                frame.extend_from_slice(&chunk[..read]);
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(()),
            Err(error) => Err(garbled(format!("reading the reply failed: {error}"))),
        }
    }

    /// Ends the worker, reaps it, and records the loss every later call
    /// answers.
    fn lose(&mut self, lost: Lost) -> WorkerLoss {
        // Killed in every case, so a worker that closed its reply pipe but
        // lives on cannot block the wait. A worker that already ended keeps
        // its own status.
        let _ = self.child.kill();
        let status = self.child.wait();
        let loss = match lost {
            Lost::Deadline(after) => WorkerLoss::Deadline { after },
            Lost::Cancelled => WorkerLoss::Cancelled,
            Lost::Garbled(reason) => WorkerLoss::Garbled { reason },
            Lost::EndOfStream => match status {
                Ok(status) => loss_of(status),
                Err(error) => WorkerLoss::EndUnknown {
                    reason: format!("the worker could not be reaped: {error}"),
                },
            },
        };
        self.close_pipes();
        self.lost = Some(loss.clone());
        loss
    }

    /// Closes the request pipe and the life pipe, on whose end-of-file the
    /// worker ends itself.
    fn close_pipes(&mut self) {
        self.requests = None;
        self.life = None;
    }
}

fn garbled(reason: impl ToString) -> Lost {
    Lost::Garbled(reason.to_string())
}

impl Drop for WorkerProcess {
    /// Closes the request pipe and the life pipe, on which the worker ends
    /// itself, and reaps it; a worker still running after [`DROP_GRACE`], or
    /// whose end cannot be awaited, is killed. The worker is reaped before
    /// this returns.
    fn drop(&mut self) {
        if self.lost.is_some() {
            return;
        }
        self.close_pipes();
        if !awaits_exit(&self.child, DROP_GRACE) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// Why a probe got no report.
#[derive(Debug, Clone, PartialEq)]
pub enum ProbeError {
    /// The worker was built without `fault-injection` and does not probe.
    NotBuilt,
    /// The worker was lost.
    Lost(WorkerLoss),
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotBuilt => f.write_str("the worker was built without fault-injection"),
            Self::Lost(loss) => write!(f, "the worker was lost: {loss}"),
        }
    }
}

impl std::error::Error for ProbeError {}

/// A pool of workers running one program.
#[derive(Debug, Clone)]
pub struct WorkerConfig {
    /// The worker binary (see [`discover_worker`]).
    pub program: PathBuf,
    /// At most this many workers run at once.
    pub workers: NonZeroUsize,
    /// How long a request may wait for its reply before its worker is
    /// killed.
    pub deadline: Duration,
}

/// The meshing service over a pool of worker processes: up to
/// [`WorkerConfig::workers`] of them, started as requests need them, one
/// request in flight on each. A lost worker is discarded and the next request
/// starts a fresh one (the meshing plan's C9). Dropping the service drops
/// every worker, each reaped before the drop returns.
pub struct WorkerMeshService {
    config: WorkerConfig,
    gmsh_version: String,
    fault_injection: bool,
    pool: Mutex<Pool>,
    /// Signalled whenever a worker or a slot is given back.
    freed: Condvar,
}

/// The workers not serving a request, and how many workers are alive,
/// serving or idle; never more than [`WorkerConfig::workers`].
struct Pool {
    idle: Vec<WorkerProcess>,
    live: usize,
}

impl WorkerMeshService {
    /// Starts the first worker, so a program that cannot start or a gmsh
    /// that cannot initialise is reported here, and records the gmsh version
    /// it reports.
    pub fn start(config: WorkerConfig) -> Result<Self, StartError> {
        let first = WorkerProcess::spawn(&config.program)?;
        Ok(Self {
            gmsh_version: first.gmsh_version().to_string(),
            fault_injection: first.fault_injection(),
            pool: Mutex::new(Pool {
                idle: vec![first],
                live: 1,
            }),
            freed: Condvar::new(),
            config,
        })
    }

    /// The gmsh version every worker of this service reports.
    pub fn gmsh_version(&self) -> &str {
        &self.gmsh_version
    }

    /// Whether this service's workers honour a request's fault.
    pub fn fault_injection(&self) -> bool {
        self.fault_injection
    }

    /// The pool's configuration.
    pub fn config(&self) -> &WorkerConfig {
        &self.config
    }

    /// Meshes `request` on an idle worker, a fresh one if fewer than N are
    /// alive, or the first to come free. `cancelled` is asked before the
    /// request takes a worker and at least every [`CANCEL_POLL`] while it
    /// waits for one; a request cancelled then answers
    /// `Cancelled { at: BeforeLease }` or `Cancelled { at: AwaitingWorker }`
    /// and ends no worker. On its worker it is asked as
    /// [`WorkerProcess::mesh`] asks it, under the config's deadline. A lost worker answers [`MeshError::WorkerLost`] and is
    /// discarded; a worker that cannot be started answers
    /// `WorkerLost { why: Unstarted(..) }`.
    pub fn mesh(
        &self,
        request: &MeshRequest,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<MeshReport, MeshError> {
        if cancelled() {
            return Err(MeshError::Cancelled {
                at: CancelPoint::BeforeLease,
            });
        }
        let mut lease = self.lease(cancelled)?;
        lease
            .worker()
            .mesh(request, self.config.deadline, cancelled)
    }

    fn lock_pool(&self) -> MutexGuard<'_, Pool> {
        self.pool.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An idle worker, else a fresh one in a free slot, else the first
    /// worker given back, waking at least every [`CANCEL_POLL`] while it
    /// waits to ask `cancelled`: a request cancelled while it waits answers
    /// `Cancelled { at: AwaitingWorker }`, and a worker that cannot be started
    /// `WorkerLost { why: Unstarted(..) }`.
    fn lease(&self, cancelled: &dyn Fn() -> bool) -> Result<Lease<'_>, MeshError> {
        let mut pool = self.lock_pool();
        loop {
            debug_assert!(pool.live <= self.config.workers.get());
            if let Some(worker) = pool.idle.pop() {
                return Ok(Lease::of(self, worker));
            }
            if pool.live < self.config.workers.get() {
                pool.live += 1;
                drop(pool);
                return match self.start_worker() {
                    Ok(worker) => Ok(Lease::of(self, worker)),
                    Err(error) => {
                        self.give_back(None);
                        Err(MeshError::WorkerLost {
                            why: WorkerLoss::Unstarted(error),
                        })
                    }
                };
            }
            let (waited, _) = self
                .freed
                .wait_timeout(pool, CANCEL_POLL)
                .unwrap_or_else(PoisonError::into_inner);
            // Asked without the pool's lock, which `cancelled` must not hold
            // up.
            drop(waited);
            if cancelled() {
                // The wake-up may have been for a worker given back; pass it
                // on to the next waiter.
                self.freed.notify_one();
                return Err(MeshError::Cancelled {
                    at: CancelPoint::AwaitingWorker,
                });
            }
            pool = self.lock_pool();
        }
    }

    /// A fresh worker, refused unless it reports the gmsh version the first
    /// did, so [`Self::gmsh_version`] stays true of every worker. (A worker
    /// speaking another protocol is refused by its handshake.)
    fn start_worker(&self) -> Result<WorkerProcess, StartError> {
        let worker = WorkerProcess::spawn(&self.config.program)?;
        if worker.gmsh_version() != self.gmsh_version {
            return Err(StartError::GmshVersionMismatch {
                program: self.config.program.clone(),
                first: self.gmsh_version.clone(),
                theirs: worker.gmsh_version().to_string(),
            });
        }
        Ok(worker)
    }

    /// Returns a worker to the idle list, or, for `None`, frees its slot.
    fn give_back(&self, worker: Option<WorkerProcess>) {
        let mut pool = self.lock_pool();
        match worker {
            Some(worker) => pool.idle.push(worker),
            None => pool.live -= 1,
        }
        drop(pool);
        self.freed.notify_one();
    }
}

impl Drop for WorkerMeshService {
    /// Closes every worker's pipes before any is reaped, so the workers end
    /// together; each is then reaped as the pool drops.
    fn drop(&mut self) {
        let pool = self.pool.get_mut().unwrap_or_else(PoisonError::into_inner);
        for worker in &mut pool.idle {
            worker.close_pipes();
        }
    }
}

/// One worker taken from the pool for one request. Dropping it gives the
/// worker back, or, when the worker was lost or the request panicked,
/// discards it and frees its slot.
struct Lease<'a> {
    service: &'a WorkerMeshService,
    worker: Option<WorkerProcess>,
}

impl<'a> Lease<'a> {
    fn of(service: &'a WorkerMeshService, worker: WorkerProcess) -> Self {
        Self {
            service,
            worker: Some(worker),
        }
    }

    fn worker(&mut self) -> &mut WorkerProcess {
        self.worker
            .as_mut()
            .expect("a lease holds its worker until dropped")
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        let worker = self.worker.take();
        let serving = worker.filter(|worker| !worker.is_lost() && !std::thread::panicking());
        self.service.give_back(serving);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::StartError;

    fn tempdir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("reify-meshing-discovery-")
            .tempdir()
            .expect("a temporary directory")
    }

    fn file(dir: &Path, name: &str, mode: u32) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").expect("write a fixture");
        std::fs::set_permissions(&path, Permissions::from_mode(mode)).expect("chmod a fixture");
        path
    }

    #[test]
    fn the_variable_names_the_worker_when_set() {
        let dir = tempdir();
        let named = file(dir.path(), "named-worker", 0o755);
        file(dir.path(), WORKER_BINARY_NAME, 0o755);
        let current_exe = dir.path().join("running-binary");
        assert_eq!(
            discover_worker(Some(named.as_os_str()), &current_exe),
            Ok(named)
        );
    }

    #[test]
    fn the_sibling_of_the_running_binary_is_the_fallback() {
        let dir = tempdir();
        let sibling = file(dir.path(), WORKER_BINARY_NAME, 0o755);
        let current_exe = dir.path().join("running-binary");
        for variable in [None, Some(OsStr::new(""))] {
            assert_eq!(
                discover_worker(variable, &current_exe),
                Ok(sibling.clone()),
                "with the variable {variable:?}"
            );
        }
    }

    #[test]
    fn no_worker_lists_every_path_tried() {
        let dir = tempdir();
        let current_exe = dir.path().join("running-binary");
        let sibling = dir.path().join(WORKER_BINARY_NAME);
        assert_eq!(
            discover_worker(None, &current_exe),
            Err(StartError::NotFound {
                tried: vec![sibling.clone()]
            })
        );

        // A file no one may execute is not a worker.
        let plain = file(dir.path(), "plain", 0o644);
        assert_eq!(
            discover_worker(Some(plain.as_os_str()), &current_exe),
            Err(StartError::NotFound { tried: vec![plain] })
        );

        // A worker the variable names but that is missing is reported, not
        // replaced by the sibling.
        file(dir.path(), WORKER_BINARY_NAME, 0o755);
        let missing = dir.path().join("missing-worker");
        assert_eq!(
            discover_worker(Some(missing.as_os_str()), &current_exe),
            Err(StartError::NotFound {
                tried: vec![missing]
            })
        );
    }

    #[test]
    fn a_child_that_ends_is_awaited_unreaped_and_one_that_runs_on_is_not() {
        let mut ended = Command::new("sh")
            .args(["-c", "exit 7"])
            .spawn()
            .expect("spawn sh");
        assert!(awaits_exit(&ended, Duration::from_secs(60)));
        // Not reaped by the wait: the reaping wait still finds its status.
        assert_eq!(ended.wait().expect("reap sh").code(), Some(7));

        let mut running = Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("spawn sleep");
        assert!(!awaits_exit(&running, Duration::from_millis(10)));
        running.kill().expect("kill sleep");
        running.wait().expect("reap sleep");
    }
}
