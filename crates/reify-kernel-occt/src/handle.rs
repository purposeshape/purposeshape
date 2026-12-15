//! Dedicated-thread actor handle for the OCCT geometry kernel.
//!
//! OCCT uses process-global state (memory allocators, shape naming tables,
//! Standard_Failure exception state, STEP writer state), making concurrent
//! access undefined behaviour. `OcctKernelHandle` wraps communication with
//! a dedicated `std::thread` that owns the real `OcctKernel`, using
//! `tokio::sync::mpsc` / `oneshot` channels for request–reply messaging.
//! Every request is one boxed closure over the `OcctKernel`, run through
//! `call` (sync) or `call_async`; those two and the `job` builder they share
//! are the only places a channel send happens.
//!
//! Actor death is modelled: the handle and its kernel thread share one
//! [`ActorState`], and a request the thread did not answer fails with the
//! [`ChannelDied`] that `chan_died` builds from that state, naming the op and
//! the recorded cause.
//!
//! The kernel thread is a plain `std::thread` (not a tokio task) because OCCT
//! operations are blocking CPU-bound FFI calls that would starve the async
//! runtime.
//!
//! `OcctKernelHandle` is naturally `Send + Sync` (channel senders are) and
//! implements `GeometryKernel`, so it can be used anywhere a boxed kernel
//! is expected.

use crate::{
    BooleanOpHistoryRecords, LocalFeatureOpHistoryRecords, LoftOpHistoryRecords, OcctKernel,
    SweepOpHistoryRecords,
};
use reify_core::panic_payload_to_string;
use reify_ir::{AttributeHistory, ExportError, ExportFormat, ExportOptions, ExportWarning, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, KernelFault, Mesh, OpControl, OpaqueState, QueryError, TessError, TessellatedBody, Value, WarmStartable, debug_assert_query_many_invariant};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{mpsc, oneshot};

/// The lifecycle of an [`OcctKernelHandle`]'s kernel thread.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ActorState {
    /// The kernel thread serves requests.
    #[default]
    Running,
    /// A request panicked. The kernel thread refuses every later request and
    /// exits, because its `OcctKernel` may be half-updated; a fresh handle is
    /// the recovery.
    Panicked { payload: String },
    /// The handle closed the request channel.
    Shutdown,
}

impl ActorState {
    fn panicked(payload: &(dyn std::any::Any + Send)) -> Self {
        ActorState::Panicked {
            payload: panic_payload_to_string(payload),
        }
    }
}

/// The [`ActorState`] shared by a handle and its kernel thread.
#[derive(Debug, Default)]
struct ActorCell(Mutex<ActorState>);

impl ActorCell {
    fn lock(&self) -> MutexGuard<'_, ActorState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read(&self) -> ActorState {
        self.lock().clone()
    }

    fn is_running(&self) -> bool {
        *self.lock() == ActorState::Running
    }

    /// Leave `Running` for `next`. A state already left keeps its first cause.
    fn stop(&self, next: ActorState) {
        let mut state = self.lock();
        if *state == ActorState::Running {
            *state = next;
        }
    }
}

/// A request the kernel thread did not answer, naming the op and the actor
/// state recorded for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelDied {
    op: &'static str,
    state: ActorState,
}

impl ChannelDied {
    /// Why the request went unanswered, from the recorded actor state.
    fn cause(&self) -> String {
        match &self.state {
            ActorState::Panicked { payload } => {
                format!("refused, the OCCT kernel thread panicked: {payload}")
            }
            ActorState::Shutdown => "refused, the OCCT kernel thread was shut down".to_owned(),
            ActorState::Running => {
                "unanswered, the OCCT kernel thread stopped without recording a cause".to_owned()
            }
        }
    }
}

impl std::fmt::Display for ChannelDied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.op, self.cause())
    }
}

impl std::error::Error for ChannelDied {}

/// An unanswered request is a kernel failure of its op, with the recorded
/// cause as user text.
impl From<ChannelDied> for KernelFault {
    fn from(died: ChannelDied) -> Self {
        KernelFault::KernelFailure {
            op: died.op.to_owned(),
            detail: died.cause(),
        }
    }
}

impl From<ChannelDied> for GeometryError {
    fn from(died: ChannelDied) -> Self {
        KernelFault::from(died).into()
    }
}

impl From<ChannelDied> for QueryError {
    fn from(died: ChannelDied) -> Self {
        KernelFault::from(died).into()
    }
}

impl From<ChannelDied> for ExportError {
    fn from(died: ChannelDied) -> Self {
        KernelFault::from(died).into()
    }
}

impl From<ChannelDied> for TessError {
    fn from(died: ChannelDied) -> Self {
        KernelFault::from(died).into()
    }
}

/// One request to the kernel thread: a closure it runs against its `OcctKernel`.
type Job = Box<dyn FnOnce(&mut OcctKernel) + Send>;

/// Box `f` as a [`Job`] that replies exactly once on a fresh oneshot, and
/// return the job with the receiving end of that oneshot. The reply is `f`'s
/// result, or `None` when `f` panicked, after `cell` has recorded the panic.
fn job<R: Send + 'static>(
    cell: &Arc<ActorCell>,
    f: impl FnOnce(&mut OcctKernel) -> R + Send + 'static,
) -> (Job, oneshot::Receiver<Option<R>>) {
    let (reply, answer) = oneshot::channel();
    let cell = Arc::clone(cell);
    let request: Job = Box::new(move |kernel| {
        // Sound: after a panic the kernel is never served again, only dropped.
        let result = match catch_unwind(AssertUnwindSafe(|| f(kernel))) {
            Ok(result) => Some(result),
            Err(payload) => {
                cell.stop(ActorState::panicked(&*payload));
                None
            }
        };
        let _ = reply.send(result);
    });
    (request, answer)
}

/// Serve requests against a fresh `OcctKernel` until the channel closes or a
/// request panics.
fn serve(rx: &mut mpsc::Receiver<Job>, state: &ActorCell) {
    let mut kernel = OcctKernel::new();
    while let Some(request) = rx.blocking_recv() {
        request(&mut kernel);
        if !state.is_running() {
            break;
        }
    }
}

/// Join the kernel thread, recording a panic that escaped it.
fn reap(thread: std::thread::JoinHandle<()>, state: &ActorCell) {
    if let Err(payload) = thread.join() {
        state.stop(ActorState::panicked(&*payload));
    }
}

/// Thread-safe handle to an OCCT kernel running on a dedicated thread.
///
/// All geometry operations are serialized through a channel to the kernel
/// thread. The handle is `Send + Sync` and implements `GeometryKernel`.
///
/// # Async safety
///
/// The sync methods (`execute`, `query`, `export`, `tessellate`) use
/// `blocking_send`/`blocking_recv` and **panic if called from an async
/// context**. Use the `_async` variants (`execute_async`, `query_async`,
/// `export_async`, `tessellate_async`) from async code.
///
/// The `WarmStartable` trait methods (`warm_state`, `with_warm_state`) are
/// the trait no-op, answered on the calling thread without touching the
/// channel, so they are safe from both sync and async contexts.
///
/// # Drop behaviour
///
/// When dropped inside an async context, the handle detaches the kernel
/// thread (it exits naturally when its channel closes) but does **not**
/// join it — avoiding blocking a tokio worker thread. For deterministic
/// cleanup from async code, call [`shutdown()`](Self::shutdown) instead.
/// When dropped outside an async context, the thread is joined normally.
pub struct OcctKernelHandle {
    tx: mpsc::Sender<Job>,
    thread: Option<std::thread::JoinHandle<()>>,
    state: Arc<ActorCell>,
}

impl OcctKernelHandle {
    /// Spawn a new OCCT kernel on a dedicated OS thread and return a handle.
    pub fn spawn() -> Self {
        let (tx, mut rx) = mpsc::channel::<Job>(32);
        let state = Arc::<ActorCell>::default();
        let cell = Arc::clone(&state);

        let thread = std::thread::spawn(move || {
            match catch_unwind(AssertUnwindSafe(|| serve(&mut rx, &cell))) {
                Ok(()) => cell.stop(ActorState::Shutdown),
                Err(payload) => cell.stop(ActorState::panicked(&*payload)),
            }
            // Only now may a caller find the channel dead: the cell says why.
            drop(rx);
        });

        Self {
            tx,
            thread: Some(thread),
            state,
        }
    }

    /// The kernel thread's recorded state: why a refused request was refused.
    // G-allow: the recorded actor-death cause; first production reader is the kernel thread's crash reporting (#7385), tests read it until then
    pub fn actor_state(&self) -> ActorState {
        self.state.read()
    }

    /// The refusal of `op`, carrying the recorded actor state.
    fn chan_died(&self, op: &'static str) -> ChannelDied {
        ChannelDied {
            op,
            state: self.state.read(),
        }
    }

    /// Run `f` against the kernel on its thread and wait for its result.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context; use
    /// [`call_async`](Self::call_async) there.
    pub(crate) fn call<R: Send + 'static>(
        &self,
        op: &'static str,
        f: impl FnOnce(&mut OcctKernel) -> R + Send + 'static,
    ) -> Result<R, ChannelDied> {
        let (request, answer) = job(&self.state, f);
        self.tx
            .blocking_send(request)
            .map_err(|_| self.chan_died(op))?;
        answer
            .blocking_recv()
            .ok()
            .flatten()
            .ok_or_else(|| self.chan_died(op))
    }

    /// Run `f` against the kernel on its thread and await its result.
    ///
    /// Safe to call from within a tokio async execution context.
    pub(crate) async fn call_async<R: Send + 'static>(
        &self,
        op: &'static str,
        f: impl FnOnce(&mut OcctKernel) -> R + Send + 'static,
    ) -> Result<R, ChannelDied> {
        let (request, answer) = job(&self.state, f);
        self.tx
            .send(request)
            .await
            .map_err(|_| self.chan_died(op))?;
        answer
            .await
            .ok()
            .flatten()
            .ok_or_else(|| self.chan_died(op))
    }

    /// Explicitly shut down the kernel thread from an async context.
    ///
    /// Drops the channel sender (closing the channel so the kernel thread exits
    /// naturally) then joins the kernel thread via `spawn_blocking` to avoid
    /// blocking the async worker.
    ///
    /// This gives async callers a deterministic cleanup path — the kernel
    /// thread has fully exited (and OCCT resources are freed) by the time
    /// this future resolves.
    pub async fn shutdown(mut self) {
        if let Some(thread) = self.close_channel() {
            let state = Arc::clone(&self.state);
            // Join on a blocking thread to avoid blocking the async worker.
            // A JoinError here would be reap's own; reap inspects the kernel
            // thread's join result itself.
            let _ = tokio::task::spawn_blocking(move || reap(thread, &state)).await;
        }
        // self.thread is now None, so Drop has nothing left to join.
    }

    /// Close the request channel by replacing the sender with a closed dummy,
    /// so the kernel thread's serve loop ends, and take its join handle.
    fn close_channel(&mut self) -> Option<std::thread::JoinHandle<()>> {
        let (closed, _) = mpsc::channel::<Job>(1);
        drop(std::mem::replace(&mut self.tx, closed));
        self.thread.take()
    }

    /// Close the request channel and join the kernel thread.
    fn close(&mut self) {
        if let Some(thread) = self.close_channel() {
            reap(thread, &self.state);
        }
    }
}

/// Test fixtures over the actor's own lifecycle, compiled only with the
/// `test-fixtures` cargo feature.
#[cfg(feature = "test-fixtures")]
impl OcctKernelHandle {
    /// Panic on the kernel thread with `payload`, inside a request. The
    /// payload is resumed, not raised, so no panic hook prints a banner.
    pub fn panic_on_kernel_thread_for_test(
        &self,
        payload: Box<dyn std::any::Any + Send>,
    ) -> Result<(), GeometryError> {
        let op = "panic_on_kernel_thread_for_test";
        Ok(self.call::<()>(op, move |_| std::panic::resume_unwind(payload))?)
    }

    /// The close path a sync drop runs, keeping the handle so a later request
    /// can observe it.
    pub fn shut_down_for_test(&mut self) {
        self.close()
    }
}

/// Run `f` where tokio's blocking primitives are allowed and return its value:
/// inline when no tokio runtime is current, otherwise on a scoped helper
/// `std::thread`, because those primitives panic on an async worker. A panic
/// in `f` propagates to the caller on either path.
fn off_async_worker<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    if tokio::runtime::Handle::try_current().is_err() {
        return f();
    }
    std::thread::scope(|scope| {
        scope
            .spawn(f)
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

impl Drop for OcctKernelHandle {
    fn drop(&mut self) {
        // Detect whether we're inside an async execution context.
        if tokio::runtime::Handle::try_current().is_ok() {
            // Inside async context: do NOT call thread.join() — it would
            // block the tokio worker thread. The kernel thread will exit
            // naturally when its recv loop sees the closed channel.
            // OCCT resources are freed when the thread exits (just
            // asynchronously). For deterministic cleanup, use shutdown().
            //
            // FORWARD-LOOKING HAZARD (task 5212, harmless today): skipping
            // thread.join() here is safe ONLY because the OcctKernelHandle
            // session is never dropped-and-rebuilt inside the tokio runtime
            // today. If an 'open file' / session-swap flow is ever wired to
            // recreate this handle inside the async runtime, the old kernel
            // thread could still be draining while a new one spawns — two
            // OS threads mutating OCCT's process-global state concurrently
            // (UB). Such a flow must route teardown through shutdown()
            // (which joins via spawn_blocking) rather than relying on Drop.
            drop(self.close_channel());
        } else {
            // Outside async context: safe to block on join for
            // deterministic cleanup.
            self.close();
        }
    }
}

/// `OcctKernel::export` into a byte buffer, so the bytes can cross the channel.
fn export_bytes(
    kernel: &mut OcctKernel,
    handle: GeometryHandleId,
    format: ExportFormat,
) -> Result<Vec<u8>, ExportError> {
    let mut buf = Vec::new();
    kernel.export(handle, format, &mut buf).map(|()| buf)
}

impl OcctKernelHandle {
    /// Execute a geometry operation on the kernel thread.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context. Use
    /// [`execute_async`](Self::execute_async) instead.
    pub fn execute(&self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        let op = op.clone();
        self.call("execute", move |kernel| kernel.execute(&op))?
    }

    /// Export a geometry handle to the given format, writing bytes to `writer`.
    ///
    /// The kernel thread serializes to a `Vec<u8>` internally, then sends the
    /// bytes back through the channel. The handle writes them to the caller's
    /// writer. This avoids sending the `!Send` `&mut dyn Write` across threads.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context. Use
    /// [`export_async`](Self::export_async) instead.
    pub fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        let bytes = self.call("export", move |kernel| export_bytes(kernel, handle, format))??;
        writer.write_all(&bytes)?;
        Ok(())
    }

    /// Export a geometry handle honoring [`ExportOptions`] (the STEP schema),
    /// writing bytes to `writer` and returning any non-fatal export warnings.
    ///
    /// The schema selection (and any AP242→AP214 fallback) happens on the
    /// kernel thread alongside the FFI. The kernel serializes to a `Vec<u8>`
    /// internally and replies with `(bytes, warnings)`; the handle writes the
    /// bytes to the caller's writer and returns the warnings.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        let options = *options;
        let (bytes, warnings) = self.call("export_with_options", move |kernel| {
            let mut buf = Vec::new();
            kernel
                .export_with_options(handle, format, &options, &mut buf)
                .map(|warnings| (buf, warnings))
        })??;
        writer.write_all(&bytes)?;
        Ok(warnings)
    }

    /// Run a query against a geometry handle on the kernel thread.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context. Use
    /// [`query_async`](Self::query_async) instead.
    pub fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        let query = query.clone();
        self.call("query", move |kernel| kernel.query(&query))?
    }

    /// Task 4744 (mesh-morph β): project `(px, py, pz)` onto the closest location
    /// of the B-rep sub-shape `handle`, routed across the actor channel to the
    /// inherent `OcctKernel::closest_point_on_shape`. The `GeometryKernel` trait
    /// override (below) forwards `[f64; 3]` here so the morph boundary-node
    /// projector reaches OCCT's `BRepExtrema_DistShapeShape` through
    /// `&dyn GeometryKernel`.
    pub fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        px: f64,
        py: f64,
        pz: f64,
    ) -> Result<[f64; 3], QueryError> {
        self.call("closest_point_on_shape", move |kernel| {
            kernel.closest_point_on_shape(handle, px, py, pz)
        })?
    }

    /// Task 4744 (mesh-morph β): read the exact position of the B-rep vertex
    /// `handle`, routed across the actor channel to the inherent
    /// `OcctKernel::vertex_point` (`BRep_Tool::Pnt` direct). The `vertex_position`
    /// projector capability surfaced through `&dyn GeometryKernel`.
    pub fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        self.call("vertex_point", move |kernel| kernel.vertex_point(handle))?
    }

    /// Run a batch of queries in a single channel round-trip and return
    /// the results in order.
    ///
    /// The kernel thread fail-fast collects per-query results (stopping at
    /// the first `QueryError`) and replies with a `Result<Vec<Value>,
    /// QueryError>`. This collapses the actor-channel send/recv to a
    /// single round-trip, eliminating the N+1 latency that per-element
    /// `query` incurs in tight selector loops.
    ///
    /// As a hot-path optimization, an empty `queries` slice is
    /// short-circuited locally: the channel send/recv is skipped and
    /// `Ok(Vec::new())` is returned immediately. This matters because
    /// selectors built on `extract_edges` / `extract_faces` may produce
    /// an empty handle list for shapes with no sub-shapes of the
    /// requested kind, and forcing those calls through the actor channel
    /// for a guaranteed-empty reply is pure overhead.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        // Empty-batch fast path: skip the actor channel round-trip
        // entirely. The kernel-thread closure would itself produce
        // `Ok(Vec::new())`, so the result is identical.
        if queries.is_empty() {
            return Ok(Vec::new());
        }
        let batch = queries.to_vec();
        // Fail-fast collect: Result<Vec<_>, _>'s FromIterator short-circuits
        // on the first Err, so no FFI call is issued after a query fails.
        let values: Vec<Value> = self.call("query_many", move |kernel| {
            batch
                .iter()
                .map(|q| kernel.query(q))
                .collect::<Result<Vec<Value>, QueryError>>()
        })??;
        debug_assert_query_many_invariant(queries, &values);
        Ok(values)
    }

    /// Tessellate a geometry handle into a mesh on the kernel thread.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context. Use
    /// [`tessellate_async`](Self::tessellate_async) instead.
    pub fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        self.call("tessellate", move |kernel| {
            kernel.tessellate(handle, tolerance)
        })?
    }

    /// Tessellate a geometry handle with its topology side channel on the
    /// kernel thread.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        self.call("tessellate_with_topology", move |kernel| {
            kernel.tessellate_with_topology(handle, tolerance)
        })?
    }

    /// Compute the sampled max facet-chord deviation of `mesh` from the exact
    /// BRep of `handle`, in SI metres.
    ///
    /// Mirrors [`OcctKernel::measure_mesh_deviation`] across the channel:
    /// clones the mesh vertices/indices (normals are not needed by the
    /// metric), blocks on the result, and maps `Ok(d)` → `Some(d)`. Returns
    /// `None` on channel failure or kernel error (honest absence, B3).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn measure_mesh_deviation(
        &self,
        handle: GeometryHandleId,
        mesh: &Mesh,
    ) -> Option<f64> {
        let mesh = Mesh {
            vertices: mesh.vertices.clone(),
            indices: mesh.indices.clone(),
            normals: None,
        };
        self.call("measure_mesh_deviation", move |kernel| {
            kernel.measure_mesh_deviation(handle, &mesh)
        })
        .ok()? // channel failure → None
        .ok() // kernel error (InvalidHandle, FFI error) → None
    }

    /// Assemble N placed product solids into a single `TopoDS_Compound` handle
    /// for multi-body STEP export (T7 `make_compound`).
    ///
    /// Blocks until the kernel thread has built the compound. Source handles
    /// remain valid after the call.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn make_compound(
        &self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        let handles = handles.to_vec();
        self.call("make_compound", move |kernel| {
            kernel.make_compound(&handles)
        })?
    }

    /// Split `op.target` with a cutting plane via `BRepAlgoAPI_Splitter`,
    /// returning the result solid handles. Blocks until the kernel thread has
    /// split the target.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn execute_split(
        &self,
        op: &GeometryOp,
    ) -> Result<Vec<GeometryHandleId>, GeometryError> {
        let op = op.clone();
        self.call("execute_split", move |kernel| kernel.execute_split(&op))?
    }

    /// Extract the unique edges of a shape, storing each as a new handle on
    /// the kernel thread, and return the resulting list of handle ids.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context. Use
    /// [`extract_edges_async`](Self::extract_edges_async) instead.
    pub fn extract_edges(
        &self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.call("extract_edges", move |kernel| kernel.extract_edges(handle))?
    }

    /// Extract the unique faces of a shape, storing each as a new handle on
    /// the kernel thread, and return the resulting list of handle ids.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context. Use
    /// [`extract_faces_async`](Self::extract_faces_async) instead.
    pub fn extract_faces(
        &self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.call("extract_faces", move |kernel| kernel.extract_faces(handle))?
    }

    /// Extract the unique vertices of a shape, storing each as a new handle on
    /// the kernel thread, and return the resulting list of handle ids.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context. Use
    /// [`extract_vertices_async`](Self::extract_vertices_async) instead.
    pub fn extract_vertices(
        &self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.call("extract_vertices", move |kernel| {
            kernel.extract_vertices(handle)
        })?
    }

    /// Execute `op` on the kernel thread, returning the result handle and
    /// any kernel-emitted [`AttributeHistory`] for the op.
    ///
    /// Forwards to `OcctKernel::execute_with_history`, the single
    /// op-to-history lowering: a history op returns its op-specific
    /// `AttributeHistory` variant, and every other op returns
    /// `AttributeHistory::None`, functionally identical to
    /// [`OcctKernelHandle::execute`].
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 5a / #2573, step-8).
    pub fn execute_with_history(
        &self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        let op = op.clone();
        self.call("execute_with_history", move |kernel| {
            kernel.execute_with_history(&op)
        })?
    }

    /// [`OcctKernelHandle::execute_with_history`] under `control`, on the
    /// kernel thread: forwards to `OcctKernel::execute_with_history_controlled`.
    ///
    /// `control` is cloned onto the kernel thread, so its clones keep sharing
    /// the cancel latch and progress cell: a cancel from any thread reaches
    /// the running Build, and progress the kernel thread publishes is read on
    /// the caller's.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn execute_with_history_controlled(
        &self,
        op: &GeometryOp,
        control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        let op = op.clone();
        let control = control.clone();
        self.call("execute_with_history_controlled", move |kernel| {
            kernel.execute_with_history_controlled(&op, &control)
        })?
    }

    /// Reset the kernel thread's `OcctKernel`: evict every resident native
    /// shape and clear the derived caches while keeping `next_id` monotonic
    /// (see `OcctKernel::reset`), bounding OCCT native memory across GUI
    /// whole-file reloads.
    ///
    /// Routed over the actor channel because `OcctKernel` is `!Send` and lives
    /// on the dedicated OS thread. Blocks until the kernel thread confirms;
    /// safe from both sync and async contexts (via `off_async_worker`). A dead
    /// kernel thread is a silent no-op — there is nothing left to reset. Takes
    /// `&self` because the actor channel sender only needs a shared borrow; the
    /// `GeometryKernel::reset` override takes `&mut self` and delegates here.
    pub fn reset(&self) {
        off_async_worker(|| {
            let _ = self.call("reset", |kernel| kernel.reset());
        });
    }

    /// Free one shape; the contract is [`GeometryKernel::release`].
    ///
    /// Routed over the actor channel so the shape is freed on the kernel's own
    /// thread. Blocks until the kernel confirms; safe from both sync and async
    /// contexts (via `off_async_worker`). Unlike [`Self::reset`], a dead kernel
    /// thread is an error: the caller must learn the shape was not released.
    pub fn release(&self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        off_async_worker(|| self.call("release", move |kernel| kernel.release(handle)))?
    }

    // --- Async companion methods ---
    //
    // Safe to call from within a tokio async execution context (unlike the
    // sync methods which use blocking_send/blocking_recv and will panic).

    /// Execute a geometry operation on the kernel thread (async version).
    ///
    /// Safe to call from within a tokio async execution context.
    pub async fn execute_async(&self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        let op = op.clone();
        self.call_async("execute_async", move |kernel| kernel.execute(&op))
            .await?
    }

    /// Run a query against a geometry handle on the kernel thread (async version).
    ///
    /// Safe to call from within a tokio async execution context.
    pub async fn query_async(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        let query = query.clone();
        self.call_async("query_async", move |kernel| kernel.query(&query))
            .await?
    }

    /// Export a geometry handle to the given format (async version).
    ///
    /// Returns the exported bytes directly instead of taking `&mut dyn Write`,
    /// because writer references cannot be held across await points and would
    /// make the future `!Send`.
    ///
    /// Safe to call from within a tokio async execution context.
    pub async fn export_async(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
    ) -> Result<Vec<u8>, ExportError> {
        self.call_async("export_async", move |kernel| {
            export_bytes(kernel, handle, format)
        })
        .await?
    }

    /// Tessellate a geometry handle into a mesh (async version).
    ///
    /// Safe to call from within a tokio async execution context.
    pub async fn tessellate_async(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<Mesh, TessError> {
        self.call_async("tessellate_async", move |kernel| {
            kernel.tessellate(handle, tolerance)
        })
        .await?
    }

    /// Extract the unique edges of a shape (async version).
    ///
    /// Safe to call from within a tokio async execution context.
    pub async fn extract_edges_async(
        &self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.call_async("extract_edges_async", move |kernel| {
            kernel.extract_edges(handle)
        })
        .await?
    }

    /// Extract the unique faces of a shape (async version).
    ///
    /// Safe to call from within a tokio async execution context.
    pub async fn extract_faces_async(
        &self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.call_async("extract_faces_async", move |kernel| {
            kernel.extract_faces(handle)
        })
        .await?
    }

    /// Extract the unique vertices of a shape (async version).
    ///
    /// Safe to call from within a tokio async execution context.
    pub async fn extract_vertices_async(
        &self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        self.call_async("extract_vertices_async", move |kernel| {
            kernel.extract_vertices(handle)
        })
        .await?
    }
}

impl OcctKernelHandle {
    /// Fuse `left` and `right` via `BRepAlgoAPI_Fuse` and return the
    /// fused-result handle id alongside the per-parent face/edge history
    /// records (Modified / Generated / Deleted) emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::boolean_fuse_with_history`] across the
    /// kernel-thread channel, including how that method classifies the
    /// result handle's `BRepKind` (not a fixed `Solid`: a multi-body or
    /// empty result is `Compound`).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 2590, step-14).
    pub fn boolean_fuse_with_history(
        &self,
        left: GeometryHandleId,
        right: GeometryHandleId,
    ) -> Result<(GeometryHandleId, BooleanOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("boolean_fuse_with_history", move |kernel| {
            kernel.boolean_fuse_with_history(left, right)
        })??;
        Ok((handle.id, records))
    }

    /// Cut `left` by `right` via `BRepAlgoAPI_Cut` (left − right) and return
    /// the cut-result handle id alongside the per-parent face/edge history
    /// records (Modified / Generated / Deleted) emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::boolean_cut_with_history`] across the
    /// kernel-thread channel, including how that method classifies the
    /// result handle's `BRepKind` (not a fixed `Solid`: a multi-body or
    /// empty result is `Compound`).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 2656, step-2).
    pub fn boolean_cut_with_history(
        &self,
        left: GeometryHandleId,
        right: GeometryHandleId,
    ) -> Result<(GeometryHandleId, BooleanOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("boolean_cut_with_history", move |kernel| {
            kernel.boolean_cut_with_history(left, right)
        })??;
        Ok((handle.id, records))
    }

    /// Compute the intersection of `left` and `right` via `BRepAlgoAPI_Common`
    /// (A ∩ B) and return the result handle id alongside the per-parent face/edge
    /// history records (Modified / Generated / Deleted) emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::boolean_common_with_history`] across the
    /// kernel-thread channel, including how that method classifies the
    /// result handle's `BRepKind` (not a fixed `Solid`: a multi-body or
    /// empty result is `Compound`).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 2656, step-4).
    pub fn boolean_common_with_history(
        &self,
        left: GeometryHandleId,
        right: GeometryHandleId,
    ) -> Result<(GeometryHandleId, BooleanOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("boolean_common_with_history", move |kernel| {
            kernel.boolean_common_with_history(left, right)
        })??;
        Ok((handle.id, records))
    }

    /// Apply `BRepFilletAPI_MakeFillet` to every edge of `shape` with the
    /// given `radius`, returning the modified-result handle id alongside the
    /// per-parent face/edge history records (Modified / Generated / Deleted)
    /// emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::fillet_with_history`] across the kernel-thread
    /// channel.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 2655, step-2).
    pub fn fillet_with_history(
        &self,
        shape: GeometryHandleId,
        radius: f64,
    ) -> Result<(GeometryHandleId, LocalFeatureOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("fillet_with_history", move |kernel| {
            kernel.fillet_with_history(shape, radius)
        })??;
        Ok((handle.id, records))
    }

    /// Apply `BRepFilletAPI_MakeFillet` to ONLY the selected `edges` of `shape`
    /// (a curated subset) with the given `radius`, returning the
    /// modified-result handle id alongside the per-parent face/edge history
    /// records (Modified / Generated / Deleted) emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::fillet_edges_with_history`] across the
    /// kernel-thread channel. An empty `edges` slice is rejected — the
    /// all-edges path is [`Self::fillet_with_history`].
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Curated edge-selection seam (task 3205).
    pub fn fillet_edges_with_history(
        &self,
        shape: GeometryHandleId,
        radius: f64,
        edges: &[GeometryHandleId],
    ) -> Result<(GeometryHandleId, LocalFeatureOpHistoryRecords), GeometryError> {
        let edges = edges.to_vec();
        let (handle, records) = self.call("fillet_edges_with_history", move |kernel| {
            kernel.fillet_edges_with_history(shape, radius, &edges)
        })??;
        Ok((handle.id, records))
    }

    /// Apply `BRepFilletAPI_MakeChamfer` to every edge of `shape` with the
    /// given `distance`, returning the modified-result handle id alongside the
    /// per-parent face/edge history records (Modified / Generated / Deleted)
    /// emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::chamfer_with_history`] across the kernel-thread
    /// channel.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 2655, step-6).
    pub fn chamfer_with_history(
        &self,
        shape: GeometryHandleId,
        distance: f64,
    ) -> Result<(GeometryHandleId, LocalFeatureOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("chamfer_with_history", move |kernel| {
            kernel.chamfer_with_history(shape, distance)
        })??;
        Ok((handle.id, records))
    }

    /// Apply `BRepFilletAPI_MakeChamfer` to ONLY the selected `edges` of `shape`
    /// (a curated subset) with the given `distance`, returning the
    /// modified-result handle id alongside the per-parent face/edge history
    /// records (Modified / Generated / Deleted) emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::chamfer_edges_with_history`] across the
    /// kernel-thread channel. An empty `edges` slice is rejected — the
    /// all-edges path is [`Self::chamfer_with_history`].
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Curated edge-selection seam (task 4185).
    pub fn chamfer_edges_with_history(
        &self,
        shape: GeometryHandleId,
        distance: f64,
        edges: &[GeometryHandleId],
    ) -> Result<(GeometryHandleId, LocalFeatureOpHistoryRecords), GeometryError> {
        let edges = edges.to_vec();
        let (handle, records) = self.call("chamfer_edges_with_history", move |kernel| {
            kernel.chamfer_edges_with_history(shape, distance, &edges)
        })??;
        Ok((handle.id, records))
    }

    /// Apply `BRepFilletAPI_MakeChamfer` with ASYMMETRIC setbacks (`d1`/`d2`) to
    /// a curated subset of `edges` of `shape`, returning the modified-result
    /// handle id alongside the per-parent face/edge history records
    /// (Modified / Generated / Deleted) emitted by the algorithm.
    ///
    /// Mirrors [`OcctKernel::chamfer_asymmetric_edges_with_history`] across the
    /// kernel-thread channel.
    /// An empty `edges` slice means ALL edges (back-compat); both `d1` and `d2`
    /// must be finite positive.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Curated edge-selection seam (task 4185, β).
    pub fn chamfer_asymmetric_edges_with_history(
        &self,
        shape: GeometryHandleId,
        d1: f64,
        d2: f64,
        edges: &[GeometryHandleId],
    ) -> Result<(GeometryHandleId, LocalFeatureOpHistoryRecords), GeometryError> {
        let edges = edges.to_vec();
        let (handle, records) = self
            .call("chamfer_asymmetric_edges_with_history", move |kernel| {
                kernel.chamfer_asymmetric_edges_with_history(shape, d1, d2, &edges)
            })??;
        Ok((handle.id, records))
    }

    /// Extrude `profile` by `distance` (SI metres) via
    /// `OcctKernel::extrude_with_history` on the kernel thread, returning
    /// `(handle_id, SweepOpHistoryRecords)` in the call shape of
    /// [`boolean_fuse_with_history`](Self::boolean_fuse_with_history).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 5a / #2573, step-8).
    pub fn extrude_with_history(
        &self,
        profile: GeometryHandleId,
        distance: f64,
    ) -> Result<(GeometryHandleId, SweepOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("extrude_with_history", move |kernel| {
            kernel.extrude_with_history(profile, distance)
        })??;
        Ok((handle.id, records))
    }

    /// Revolve `profile` via `OcctKernel::revolve_with_history` on the kernel
    /// thread, returning `(handle_id, SweepOpHistoryRecords)`.
    ///
    /// `axis_origin` and `axis_dir` are 3-element arrays in metres /
    /// (dimensionless direction); `angle_rad` is the revolve angle in
    /// radians. Validation thresholds match
    /// [`OcctKernel::revolve_with_history`] (axis must be finite +
    /// magnitude > RUST_AXIS_MAG_SQ_MIN; angle must be finite + magnitude >
    /// RUST_ANGLE_ABS_MIN).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 5a / #2573, step-10).
    pub fn revolve_with_history(
        &self,
        profile: GeometryHandleId,
        axis_origin: [f64; 3],
        axis_dir: [f64; 3],
        angle_rad: f64,
    ) -> Result<(GeometryHandleId, SweepOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("revolve_with_history", move |kernel| {
            kernel.revolve_with_history(profile, axis_origin, axis_dir, angle_rad)
        })??;
        Ok((handle.id, records))
    }

    /// Sweep `profile` along `path` via `OcctKernel::sweep_with_history` on
    /// the kernel thread, returning `(handle_id, SweepOpHistoryRecords)`.
    ///
    /// Sweep is single-parent — the profile is the operand whose
    /// sub-shapes propagate to the result; the path is the spine along
    /// which the profile is swept. `parent_index` in every record is
    /// `0`. `start_cap_face_indices` carries the FirstShape() face
    /// index (profile-as-placed); `end_cap_face_indices` carries the
    /// LastShape() face index (profile at the spine end).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 5b / #2619, step-4).
    pub fn sweep_with_history(
        &self,
        profile: GeometryHandleId,
        path: GeometryHandleId,
    ) -> Result<(GeometryHandleId, SweepOpHistoryRecords), GeometryError> {
        let (handle, records) = self.call("sweep_with_history", move |kernel| {
            kernel.sweep_with_history(profile, path)
        })??;
        Ok((handle.id, records))
    }

    /// Loft through `profiles` via `OcctKernel::loft_with_history` on the
    /// kernel thread, returning `(handle_id, LoftOpHistoryRecords)`.
    ///
    /// Loft is **multi-parent** — each profile section indexed `0..N-1`
    /// is a distinct parent, and the `parent_index` field in every
    /// `face_generated` record denotes the section index. The result
    /// `LoftOpHistoryRecords` carries per-section
    /// `BRepOffsetAPI_ThruSections::GeneratedFace(edge)` correspondences
    /// alongside the FirstShape/LastShape cap-face indices (populated
    /// under the hard-coded `is_solid=true` semantics).
    ///
    /// # Errors
    ///
    /// `GeometryError::OperationFailed("Loft requires at least 2 profiles")`
    /// when `profiles.len() < 2`. Mirrors the `GeometryOp::Loft` arm of
    /// `OcctKernel::execute` and the C++ `make_loft_with_history`
    /// validation.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    ///
    /// Part of v0.2 persistent-naming-v2 (task 5b / #2619, step-6).
    pub fn loft_with_history(
        &self,
        profiles: &[GeometryHandleId],
    ) -> Result<(GeometryHandleId, LoftOpHistoryRecords), GeometryError> {
        let profiles = profiles.to_vec();
        let (handle, records) = self.call("loft_with_history", move |kernel| {
            kernel.loft_with_history(&profiles)
        })??;
        Ok((handle.id, records))
    }
}

/// Test fixtures, compiled only with the `test-fixtures` cargo feature; each
/// mirrors one `OcctKernel::*_for_test` helper in `fixtures.rs` across the channel.
#[cfg(feature = "test-fixtures")]
impl OcctKernelHandle {
    /// Test-fixture: build a `width × height` rect_face profile on the
    /// kernel thread and return its handle id (registered with
    /// `BRepKind::Face`). Only compiled when the `test-fixtures` cargo
    /// feature is enabled — mirrors the `OcctKernel::store_*_for_test`
    /// pattern in `lib.rs`.
    ///
    /// Used by `extrude_with_history_integration` /
    /// `revolve_with_history_integration` tests (and the future task-5a
    /// e2e variants) to construct planar profiles without a source-level
    /// face constructor.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn make_rect_profile_for_test(
        &self,
        width: f64,
        height: f64,
    ) -> Result<GeometryHandleId, GeometryError> {
        Ok(self.call("make_rect_profile_for_test", move |kernel| {
            kernel.store_rect_face_for_test(width, height)
        })?)
    }

    /// Test-fixture: build a `width × height` rect_face profile in the
    /// **XZ plane** centered at `(cx, cy, cz)` on the kernel thread, and
    /// return its handle id (registered with `BRepKind::Face`). Variant of
    /// `make_rect_profile_for_test` purpose-built for the
    /// `revolve_with_history` integration test: the rect is placed in a
    /// plane containing the Z-axis (XZ plane), so revolving about Z
    /// produces a non-degenerate solid. `width` becomes the radial
    /// dimension; `height` becomes the axial dimension. The `(cx, cy, cz)`
    /// translation lets the caller offset the profile clear of the
    /// rotation axis (an on-axis rect would produce a degenerate revolved
    /// solid).
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn make_rect_profile_at_for_test(
        &self,
        width: f64,
        height: f64,
        cx: f64,
        cy: f64,
        cz: f64,
    ) -> Result<GeometryHandleId, GeometryError> {
        Ok(self.call("make_rect_profile_at_for_test", move |kernel| {
            kernel.store_rect_face_at_for_test(width, height, cx, cy, cz)
        })?)
    }

    /// Test-fixture: build a triangular face profile in the plane Y=cy
    /// with vertices (x1, cy, z1), (x2, cy, z2), (x3, cy, z3) on the
    /// kernel thread, and return its handle id (registered with
    /// `BRepKind::Face`). Used by the revolve history regression test
    /// (task 2636, step-3) to exercise a non-rectangular profile.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    #[allow(clippy::too_many_arguments)] // 3 vertex coords + cy is intrinsic to triangle-profile geometry; struct wrapping adds noise.
    pub fn make_triangle_profile_at_for_test(
        &self,
        x1: f64,
        z1: f64,
        x2: f64,
        z2: f64,
        x3: f64,
        z3: f64,
        cy: f64,
    ) -> Result<GeometryHandleId, GeometryError> {
        Ok(
            self.call("make_triangle_profile_at_for_test", move |kernel| {
                kernel.store_triangle_face_at_for_test(x1, z1, x2, z2, x3, z3, cy)
            })?,
        )
    }

    /// Test-fixture: return the outward unit normal `[nx, ny, nz]` for the
    /// face identified by `face`, routed through the actor channel to the
    /// dedicated kernel thread.
    ///
    /// Mirrors [`OcctKernel::face_outward_unit_normal_for_test`] and is
    /// intended for integration tests that previously hand-parsed the
    /// `{"x":.., "y":.., "z":..}` JSON returned by
    /// `GeometryQuery::FaceNormal`. Replacing that ad-hoc serde_json parse
    /// with this typed helper decouples tests from the wire encoding.
    ///
    /// # Errors
    ///
    /// Propagates `QueryError::InvalidHandle` or `QueryError::Kernel`
    /// from the underlying kernel call, and [`ChannelDied`] (converted to a
    /// `QueryError`) if the kernel thread has exited.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    pub fn face_outward_unit_normal_for_test(
        &self,
        face: GeometryHandleId,
    ) -> Result<[f64; 3], QueryError> {
        self.call("face_outward_unit_normal_for_test", move |kernel| {
            kernel.face_outward_unit_normal_for_test(face)
        })?
    }

    /// Mirrors [`OcctKernel::tolerance_and_pcurve_census_for_test`] on the
    /// dedicated kernel thread.
    ///
    /// # Errors
    ///
    /// Propagates the kernel call's `QueryError`, and [`ChannelDied`]
    /// (converted to a `QueryError`) if the kernel thread has exited.
    ///
    /// # Panics
    ///
    /// Panics if called from within a tokio async execution context.
    #[doc(hidden)]
    pub fn tolerance_and_pcurve_census_for_test(
        &self,
        handle: GeometryHandleId,
    ) -> Result<crate::ToleranceAndPcurveCensus, QueryError> {
        self.call("tolerance_and_pcurve_census_for_test", move |kernel| {
            kernel.tolerance_and_pcurve_census_for_test(handle)
        })?
    }
}

/// The kernel thread's `OcctKernel` is stateless across warm starts, so the
/// handle answers directly with no channel round-trip.
impl WarmStartable for OcctKernelHandle {
    fn warm_state(&self) -> Option<OpaqueState> {
        None
    }

    fn with_warm_state(&mut self, _state: OpaqueState) {}
}

impl GeometryKernel for OcctKernelHandle {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        // Delegate to inherent method (which only needs &self).
        OcctKernelHandle::execute(self, op)
    }

    /// Override the trait no-op default: `OcctKernel` owns a growing table of
    /// native B-rep shapes that must be freed on whole-file reload. Delegates
    /// to the channel-routed inherent `OcctKernelHandle::reset` (which only
    /// needs `&self`).
    fn reset(&mut self) {
        OcctKernelHandle::reset(self)
    }

    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        <Self as reify_ir::ShapeRelease>::release(self, handle)
    }

    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        OcctKernelHandle::query(self, query)
    }

    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        <Self as reify_ir::BatchQuery>::query_many(self, queries)
    }

    fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        point: [f64; 3],
    ) -> Result<[f64; 3], QueryError> {
        <Self as reify_ir::BRepProbe>::closest_point_on_shape(self, handle, point)
    }

    fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        <Self as reify_ir::BRepProbe>::vertex_point(self, handle)
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        OcctKernelHandle::export(self, handle, format, writer)
    }

    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        <Self as reify_ir::OptionedExport>::export_with_options(self, handle, format, options, writer)
    }

    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        OcctKernelHandle::tessellate(self, handle, tolerance)
    }

    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        <Self as reify_ir::TopologyTessellation>::tessellate_with_topology(self, handle, tolerance)
    }

    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        <Self as reify_ir::MultiBody>::make_compound(self, handles)
    }

    fn execute_split(
        &mut self,
        op: &GeometryOp,
    ) -> Result<Vec<GeometryHandleId>, GeometryError> {
        <Self as reify_ir::MultiBody>::execute_split(self, op)
    }

    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        <Self as reify_ir::TopologyExtraction>::extract_edges(self, handle)
    }

    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        <Self as reify_ir::TopologyExtraction>::extract_faces(self, handle)
    }

    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        <Self as reify_ir::TopologyExtraction>::extract_vertices(self, handle)
    }

    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        <Self as reify_ir::OpHistory>::execute_with_history(self, op)
    }

    fn execute_with_history_controlled(
        &mut self,
        op: &GeometryOp,
        control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        <Self as reify_ir::OpHistory>::execute_with_history_controlled(self, op, control)
    }

    fn measure_mesh_deviation(
        &self,
        handle: GeometryHandleId,
        mesh: &Mesh,
    ) -> Option<f64> {
        <Self as reify_ir::BRepProbe>::measure_mesh_deviation(self, handle, mesh)
    }

    fn topology_extraction(&mut self) -> Option<&mut dyn reify_ir::TopologyExtraction> {
        Some(self)
    }

    fn multi_body(&mut self) -> Option<&mut dyn reify_ir::MultiBody> {
        Some(self)
    }

    fn op_history(&mut self) -> Option<&mut dyn reify_ir::OpHistory> {
        Some(self)
    }

    fn shape_release(&mut self) -> Option<&mut dyn reify_ir::ShapeRelease> {
        Some(self)
    }

    fn brep_probe(&self) -> Option<&dyn reify_ir::BRepProbe> {
        Some(self)
    }

    fn batch_query(&self) -> Option<&dyn reify_ir::BatchQuery> {
        Some(self)
    }

    fn optioned_export(&self) -> Option<&dyn reify_ir::OptionedExport> {
        Some(self)
    }

    fn topology_tessellation(&self) -> Option<&dyn reify_ir::TopologyTessellation> {
        Some(self)
    }

    reify_ir::no_kernel_capabilities!(
        mesh_ingest,
        voxelization,
        voxel_surfacing,
        volume_meshing,
        attribute_hook,
    );
}

impl reify_ir::TopologyExtraction for OcctKernelHandle {
    /// Channel-routed; delegates to the inherent `extract_edges` (which only
    /// needs `&self`).
    fn extract_edges(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        OcctKernelHandle::extract_edges(self, handle)
    }

    /// Channel-routed; delegates to the inherent `extract_faces` (which only
    /// needs `&self`).
    fn extract_faces(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        OcctKernelHandle::extract_faces(self, handle)
    }

    /// Channel-routed; delegates to the inherent `extract_vertices` (which
    /// only needs `&self`).
    fn extract_vertices(
        &mut self,
        handle: GeometryHandleId,
    ) -> Result<Vec<GeometryHandleId>, QueryError> {
        OcctKernelHandle::extract_vertices(self, handle)
    }
}

impl reify_ir::MultiBody for OcctKernelHandle {
    /// Channel-routed; delegates to the inherent `execute_split` (which only
    /// needs `&self`).
    fn execute_split(
        &mut self,
        op: &GeometryOp,
    ) -> Result<Vec<GeometryHandleId>, GeometryError> {
        OcctKernelHandle::execute_split(self, op)
    }

    /// Channel-routed (T7 `make_compound`); delegates to the inherent
    /// `make_compound`.
    fn make_compound(
        &mut self,
        handles: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        OcctKernelHandle::make_compound(self, handles)
    }
}

impl reify_ir::OpHistory for OcctKernelHandle {
    /// Channel-routed; surfaces the kernel-emitted [`AttributeHistory`] from
    /// `OcctKernel::execute_with_history` by delegating to the inherent
    /// `execute_with_history` (which only needs `&self`).
    fn execute_with_history(
        &mut self,
        op: &GeometryOp,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        OcctKernelHandle::execute_with_history(self, op)
    }

    /// Channel-routed; delegates to the inherent
    /// `execute_with_history_controlled`.
    fn execute_with_history_controlled(
        &mut self,
        op: &GeometryOp,
        control: &OpControl,
    ) -> Result<(GeometryHandle, AttributeHistory), GeometryError> {
        OcctKernelHandle::execute_with_history_controlled(self, op, control)
    }
}

impl reify_ir::BRepProbe for OcctKernelHandle {
    /// Task 4744 (mesh-morph β): the channel-routed vertex-position read;
    /// delegates to the inherent `OcctKernelHandle::vertex_point`
    /// (`BRep_Tool::Pnt` direct).
    fn vertex_point(&self, handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
        OcctKernelHandle::vertex_point(self, handle)
    }

    /// Channel-routed; delegates to the inherent
    /// [`measure_mesh_deviation`](OcctKernelHandle::measure_mesh_deviation)
    /// (which only needs `&self`).
    ///
    /// Returns `Some(metres)` on success; `None` on channel failure or invalid
    /// handle (honest absence, B3 — the same answer a kernel without
    /// `BRepProbe` gives).
    fn measure_mesh_deviation(
        &self,
        handle: GeometryHandleId,
        mesh: &Mesh,
    ) -> Option<f64> {
        OcctKernelHandle::measure_mesh_deviation(self, handle, mesh)
    }

    /// Task 4744 (mesh-morph β): the channel-routed projection. Forwards
    /// `[f64; 3]` to the inherent
    /// `OcctKernelHandle::closest_point_on_shape(handle, px, py, pz)` (which
    /// routes to OCCT's BRepExtrema). This is the cycle-free projection seam:
    /// `reify-mesh-morph` reaches it through `&dyn GeometryKernel` without
    /// naming `OcctKernel`.
    fn closest_point_on_shape(
        &self,
        handle: GeometryHandleId,
        point: [f64; 3],
    ) -> Result<[f64; 3], QueryError> {
        OcctKernelHandle::closest_point_on_shape(self, handle, point[0], point[1], point[2])
    }
}

impl reify_ir::BatchQuery for OcctKernelHandle {
    /// Channel-routed batch; delegates to the inherent `query_many` (which
    /// only needs `&self`).
    fn query_many(&self, queries: &[GeometryQuery]) -> Result<Vec<Value>, QueryError> {
        OcctKernelHandle::query_many(self, queries)
    }
}

impl reify_ir::OptionedExport for OcctKernelHandle {
    /// Channel-routed, so OCCT actually selects the STEP schema; delegates to
    /// the inherent `export_with_options` (which only needs `&self`).
    fn export_with_options(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        options: &ExportOptions,
        writer: &mut dyn std::io::Write,
    ) -> Result<Vec<ExportWarning>, ExportError> {
        OcctKernelHandle::export_with_options(self, handle, format, options, writer)
    }
}

impl reify_ir::TopologyTessellation for OcctKernelHandle {
    fn tessellate_with_topology(
        &self,
        handle: GeometryHandleId,
        tolerance: f64,
    ) -> Result<TessellatedBody, GeometryError> {
        OcctKernelHandle::tessellate_with_topology(self, handle, tolerance)
    }
}

impl reify_ir::ShapeRelease for OcctKernelHandle {
    /// Delegates to the channel-routed inherent `OcctKernelHandle::release`.
    fn release(&mut self, handle: GeometryHandleId) -> Result<(), GeometryError> {
        OcctKernelHandle::release(self, handle)
    }
}
