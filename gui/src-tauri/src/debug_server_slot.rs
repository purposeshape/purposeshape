//! The process's one reify-debug server (task 9730): at most one is live at a
//! time, started by `REIFY_DEBUG=1` at launch or by selecting Debug mode at
//! runtime, both through [`DebugServerSlot::ensure_live`]. A server whose serve
//! reported its end ([`ServeEnded::report`]) can be started again.

use std::sync::{Arc, Mutex};

use crate::debug_protocol::debug_endpoint_url;
use crate::debug_server::BoundDebugListener;

type Serve = Box<dyn Fn(BoundDebugListener, ServeEnded) + Send + Sync>;

/// Holds whether the debug server is live and how to start it. `serve` is
/// handed each listener this slot binds, with the [`ServeEnded`] it reports
/// once that server stops. The slot binds only while no server is live, so a
/// process never runs two debug servers at once.
pub struct DebugServerSlot {
    live_port: Arc<Mutex<Option<u16>>>,
    serve: Serve,
}

/// A served listener's one-shot report that its server has stopped serving,
/// whether it failed or returned. Reporting marks the slot not live, so a later
/// [`DebugServerSlot::ensure_live`] starts a new server. Dropping it unreported
/// reports nothing: the slot stays live.
pub struct ServeEnded {
    live_port: Arc<Mutex<Option<u16>>>,
    port: u16,
}

impl ServeEnded {
    /// Mark the slot not live. The slot still holds this server's port: the
    /// slot binds a new server only while not live, and only this report,
    /// which consumes itself, takes this server's port out.
    pub fn report(self) {
        let mut live_port = self.live_port.lock().unwrap_or_else(|e| e.into_inner());
        debug_assert_eq!(
            *live_port,
            Some(self.port),
            "a debug server reported its end while the slot did not hold its port"
        );
        *live_port = None;
    }
}

impl DebugServerSlot {
    pub fn new(serve: impl Fn(BoundDebugListener, ServeEnded) + Send + Sync + 'static) -> Self {
        Self {
            live_port: Arc::new(Mutex::new(None)),
            serve: Box::new(serve),
        }
    }

    /// The live port, binding `127.0.0.1:port` and serving on it first if no
    /// server is live. Once live, `port` is ignored, and the slot stays live
    /// until that server's serve reports its end. A failed bind leaves the slot
    /// not live, so a later call can still start it.
    pub fn ensure_live(&self, port: u16) -> Result<u16, String> {
        let (listener, bound) = {
            let mut live_port = self.live_port.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(live) = *live_port {
                return Ok(live);
            }
            let listener = BoundDebugListener::bind(port)?;
            let bound = listener.port();
            *live_port = Some(bound);
            (listener, bound)
        };
        // Serve outside the lock: a serve that reports its end at once takes it
        // again. A concurrent call already sees this port live and binds nothing.
        let ended = ServeEnded {
            live_port: Arc::clone(&self.live_port),
            port: bound,
        };
        (self.serve)(listener, ended);
        Ok(bound)
    }

    /// `Some` while this process holds the listener and its serve has not
    /// reported ending.
    pub fn live_port(&self) -> Option<u16> {
        *self.live_port.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn endpoint_url(&self) -> Option<String> {
        self.live_port().map(debug_endpoint_url)
    }
}
