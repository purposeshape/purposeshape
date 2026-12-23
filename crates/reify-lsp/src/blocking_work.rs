//! Where the language server runs the blocking work of every query handler:
//! parsing, compiling and reading imported files.
//!
//! The embedder chooses the placement. The stdio server keeps
//! [`BlockingWorkPlacement::BlockingPool`], so that work never occupies an
//! async worker it shares with other requests. An embedder that already runs
//! [`InProcessLsp::handle_request`](crate::bridge::InProcessLsp::handle_request)
//! on a thread it chose, such as the GUI's large-stack LSP lane, picks
//! [`BlockingWorkPlacement::CallingThread`] so the work runs on that thread too.
//!
//! Both placements share one failure contract: a panic in the work is logged
//! once and resolves `None`; it never unwinds the awaiting request.

use crate::lsp_method::LspMethod;

/// Where [`ReifyLanguageServer`](crate::server::ReifyLanguageServer) runs its
/// handlers' blocking work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlockingWorkPlacement {
    /// Hand the work to tokio's blocking thread pool.
    #[default]
    BlockingPool,
    /// Run the work inline on the thread polling the handler.
    CallingThread,
}

impl BlockingWorkPlacement {
    /// Run `work` per this placement. `None` means the work panicked; the
    /// panic is logged under `method`.
    pub(crate) async fn run<T: Send + 'static>(
        self,
        method: LspMethod,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        let outcome = match self {
            Self::BlockingPool => tokio::task::spawn_blocking(work)
                .await
                .map_err(|join_error| join_error.to_string()),
            Self::CallingThread => std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .map_err(|payload| reify_core::panic_payload_to_string(payload.as_ref())),
        };
        outcome
            .inspect_err(|reason| tracing::error!("{method} blocking work failed: {reason}"))
            .ok()
    }
}

/// Test fixtures that tell the two placements apart without reaching into
/// the server: a runtime whose blocking pool cannot run anything, and the
/// method set split by [`LspMethod::runs_blocking_work`] — requests for the
/// methods whose handlers run blocking work, and the methods whose handlers
/// run inline.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use std::cell::Cell;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::task::Poll;
    use std::thread::ThreadId;

    use serde_json::{Value, json};

    use crate::lsp_method::LspMethod;

    /// A current-thread tokio runtime whose only blocking thread is occupied
    /// until [`SaturatedBlockingPool::release`] (or drop).
    ///
    /// Inside [`SaturatedBlockingPool::block_on`], every `spawn_blocking`
    /// queues instead of running, so a future that completes there before
    /// `release` provably never waited on the blocking pool. Saturation holds
    /// by construction (`max_blocking_threads(1)` plus an occupier that blocks
    /// until release) and is self-tested with no clock, by the blocking-thread
    /// spawn count ([`SaturatedBlockingPool::blocking_threads_spawned`]) and by
    /// thread identity ([`SaturatedBlockingPool::occupier_thread`]).
    pub struct SaturatedBlockingPool {
        runtime: tokio::runtime::Runtime,
        release: Cell<Option<mpsc::Sender<()>>>,
        occupier: ThreadId,
        blocking_threads_spawned: Arc<AtomicUsize>,
    }

    impl SaturatedBlockingPool {
        /// Build the runtime and return once its single blocking thread is
        /// running the occupying task.
        pub fn new() -> Self {
            let blocking_threads_spawned = Arc::new(AtomicUsize::new(0));
            let spawned = Arc::clone(&blocking_threads_spawned);
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .max_blocking_threads(1)
                // tokio names each blocking thread as it spawns it, inside
                // `spawn_blocking`, so this counts spawns synchronously.
                .thread_name_fn(move || {
                    spawned.fetch_add(1, Ordering::SeqCst);
                    "saturated-blocking-pool".to_string()
                })
                .build()
                .expect("build the saturated-pool runtime");
            let (release, released) = mpsc::channel::<()>();
            let (occupied, is_occupied) = mpsc::channel::<ThreadId>();
            runtime.spawn_blocking(move || {
                occupied
                    .send(std::thread::current().id())
                    .expect("the fixture awaits occupation");
                let _ = released.recv();
            });
            let occupier = is_occupied
                .recv()
                .expect("the occupying blocking task started");
            Self {
                runtime,
                release: Cell::new(Some(release)),
                occupier,
                blocking_threads_spawned,
            }
        }

        /// How many blocking threads the runtime has spawned. The occupier
        /// is the first, so a value above 1 after queuing work means the
        /// queued work got a thread of its own instead of waiting for release.
        /// Read synchronously: tokio spawns the thread inside `spawn_blocking`.
        pub fn blocking_threads_spawned(&self) -> usize {
            self.blocking_threads_spawned.load(Ordering::SeqCst)
        }

        /// The blocking thread the fixture occupies, the pool's only one, so
        /// work that ran on it after release provably waited for release.
        pub fn occupier_thread(&self) -> ThreadId {
            self.occupier
        }

        /// Drive `future` to completion on the saturated runtime.
        pub fn block_on<F: Future>(&self, future: F) -> F::Output {
            self.runtime.block_on(future)
        }

        /// Free the pool's blocking thread. Idempotent, and callable from
        /// inside a future driven by [`SaturatedBlockingPool::block_on`].
        pub fn release(&self) {
            self.release.take();
        }
    }

    impl Default for SaturatedBlockingPool {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Drop for SaturatedBlockingPool {
        /// Release before the runtime drops, so a failing test never hangs
        /// in runtime shutdown waiting for the occupying task.
        fn drop(&mut self) {
            self.release();
        }
    }

    /// Poll `future` exactly once.
    pub async fn poll_once<F: Future + Unpin>(future: &mut F) -> Poll<F::Output> {
        std::future::poll_fn(|cx| Poll::Ready(Pin::new(&mut *future).poll(cx))).await
    }

    /// A request for each method whose handler runs blocking work (per
    /// [`LspMethod::runs_blocking_work`]), for the document at `uri`, each at a
    /// position that resolves when that document holds
    /// `reify_test_support::bracket_source()`, so a panic swallowed into
    /// `None` shows as a null answer.
    pub fn blocking_work_requests(uri: &str) -> Vec<(LspMethod, Value)> {
        LspMethod::ALL
            .into_iter()
            .filter(|method| method.runs_blocking_work())
            .map(|method| {
                let params = query_params(method, uri).unwrap_or_else(|| {
                    panic!("{method} runs blocking work but query_params gives it no request")
                });
                (method, params)
            })
            .collect()
    }

    /// The methods whose handlers run no blocking work (per
    /// [`LspMethod::runs_blocking_work`]), in declaration order.
    pub fn inline_work_methods() -> Vec<LspMethod> {
        LspMethod::ALL
            .into_iter()
            .filter(|method| !method.runs_blocking_work())
            .collect()
    }

    fn query_params(method: LspMethod, uri: &str) -> Option<Value> {
        let at = |line: u32, character: u32| {
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character }
            })
        };
        match method {
            LspMethod::Definition => Some(at(9, 15)),
            LspMethod::PrepareRename
            | LspMethod::Hover
            | LspMethod::Completion
            | LspMethod::DocumentHighlight => Some(at(7, 17)),
            LspMethod::Rename => {
                let mut rename = at(7, 17);
                rename["newName"] = json!("girth");
                Some(rename)
            }
            LspMethod::References => {
                let mut references = at(1, 10);
                references["context"] = json!({ "includeDeclaration": true });
                Some(references)
            }
            LspMethod::DocumentSymbol => Some(json!({ "textDocument": { "uri": uri } })),
            LspMethod::Initialize
            | LspMethod::Initialized
            | LspMethod::DidOpen
            | LspMethod::DidChange
            | LspMethod::DidClose
            | LspMethod::Shutdown => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::BlockingWorkPlacement;
    use super::test_support::{SaturatedBlockingPool, blocking_work_requests, poll_once};
    use crate::lsp_method::LspMethod;

    #[test]
    fn every_blocking_work_request_addresses_the_given_document() {
        const URI: &str = "file:///addressed.ri";
        let requests = blocking_work_requests(URI);
        assert!(
            !requests.is_empty(),
            "non-vacuity: some method must run blocking work"
        );
        for (method, params) in requests {
            assert_eq!(params["textDocument"]["uri"], URI, "{method}");
        }
    }

    #[tokio::test]
    async fn calling_thread_runs_the_work_on_the_polling_thread() {
        let caller = std::thread::current().id();
        let ran_on = BlockingWorkPlacement::CallingThread
            .run(LspMethod::Definition, || std::thread::current().id())
            .await;
        assert_eq!(ran_on, Some(caller));
    }

    #[tokio::test]
    async fn blocking_pool_runs_the_work_off_the_polling_thread() {
        let caller = std::thread::current().id();
        let ran_on = BlockingWorkPlacement::BlockingPool
            .run(LspMethod::Definition, || std::thread::current().id())
            .await
            .expect("the probe work does not panic");
        assert_ne!(ran_on, caller);
    }

    #[tokio::test]
    async fn a_panicking_work_resolves_none_under_every_placement() {
        for placement in [
            BlockingWorkPlacement::BlockingPool,
            BlockingWorkPlacement::CallingThread,
        ] {
            let outcome = placement
                .run(LspMethod::Definition, || -> u32 {
                    panic!("simulated panic in blocking work (expected by this test)")
                })
                .await;
            assert_eq!(outcome, None, "placement {placement:?}");
        }
    }

    /// No clock. Queuing the probe spawned no second blocking thread, so the
    /// probe waited behind the occupier; and it then ran on the occupier's
    /// thread, which sat inside the occupying task until release, so it
    /// cannot have started before release. The spawn count is the half that
    /// catches a pool with a spare thread every time: tokio queues a blocking
    /// task in one shared FIFO, so a spare thread and the released occupier
    /// race for the probe and the ids alone differ only when the spare wins.
    #[test]
    fn saturated_blocking_pool_runs_no_blocking_work_until_released() {
        let pool = SaturatedBlockingPool::new();
        pool.block_on(async {
            let mut probe = tokio::task::spawn_blocking(|| std::thread::current().id());
            assert!(poll_once(&mut probe).await.is_pending());
            assert_eq!(
                pool.blocking_threads_spawned(),
                1,
                "queuing the probe spawned a second blocking thread, so the fixture did \
                 not hold the pool's only thread"
            );
            pool.release();
            assert_eq!(
                probe.await.unwrap(),
                pool.occupier_thread(),
                "the probe ran on a second blocking thread, so the fixture did not hold \
                 the pool's only thread"
            );
        });
    }
}
