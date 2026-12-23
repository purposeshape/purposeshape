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
    use std::sync::mpsc;
    use std::task::Poll;
    use std::time::Duration;

    use serde_json::{Value, json};

    use crate::lsp_method::LspMethod;

    /// A current-thread tokio runtime whose only blocking thread is occupied
    /// until [`SaturatedBlockingPool::release`] (or drop).
    ///
    /// Inside [`SaturatedBlockingPool::block_on`], every `spawn_blocking`
    /// queues instead of running, so a future that completes there before
    /// `release` provably never waited on the blocking pool.
    pub struct SaturatedBlockingPool {
        runtime: tokio::runtime::Runtime,
        release: Cell<Option<mpsc::Sender<()>>>,
    }

    impl SaturatedBlockingPool {
        /// Build the runtime and return once its single blocking thread is
        /// running the occupying task.
        pub fn new() -> Self {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .max_blocking_threads(1)
                .build()
                .expect("build the saturated-pool runtime");
            let (release, released) = mpsc::channel::<()>();
            let (occupied, is_occupied) = mpsc::channel::<()>();
            runtime.spawn_blocking(move || {
                occupied.send(()).expect("the fixture awaits occupation");
                let _ = released.recv();
            });
            is_occupied
                .recv()
                .expect("the occupying blocking task started");
            Self {
                runtime,
                release: Cell::new(Some(release)),
            }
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

    /// A first poll of a fresh `spawn_blocking` is Pending even on an idle
    /// pool, so work queued behind [`SaturatedBlockingPool`] is only told
    /// apart from work an idle pool is about to run by polling again after
    /// this long.
    pub const IDLE_POOL_WOULD_HAVE_RUN_IT_BY: Duration = Duration::from_millis(500);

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

    /// No clock: the probe runs on the occupier's thread, which sat inside the
    /// occupying task until release, so the probe cannot have started before
    /// release. Had the pool a second thread, tokio would have handed the
    /// probe that thread at spawn time and the ids would differ.
    #[test]
    fn saturated_blocking_pool_runs_no_blocking_work_until_released() {
        let pool = SaturatedBlockingPool::new();
        pool.block_on(async {
            let mut probe = tokio::task::spawn_blocking(|| std::thread::current().id());
            assert!(poll_once(&mut probe).await.is_pending());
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
