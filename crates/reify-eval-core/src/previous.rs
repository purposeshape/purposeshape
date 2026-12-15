//! What was there last time (contract 5.7): the last final result at a
//! node's path and the state kept beside it, as a body is given them, and
//! the pointer the core keeps to find them, which keeps neither alive.

use std::any::Any;
use std::sync::{Arc, Weak};

use crate::outcome::{Erased, Outcome, Value};

/// The last final result at a body's path, typed as a read types one, and
/// the state kept beside it (contract 2.3, 5.7).
#[derive(Debug)]
pub struct Previous<T: ?Sized, S: ?Sized> {
    pub outcome: Outcome<T>,
    pub state: Option<Arc<S>>,
}

/// State a run kept beside its result with `cx.keep`: immutable, not part
/// of the result's content, with the bytes its kind stated it costs the
/// store (contract 7.6, as ruled, esc-10573-3).
#[derive(Clone)]
pub(crate) struct KeptState {
    pub state: Arc<dyn Any + Send + Sync>,
    pub bytes: u64,
}

impl KeptState {
    /// The address of the state's allocation, which no other allocation
    /// has while the state is held.
    pub fn allocation(&self) -> usize {
        Arc::as_ptr(&self.state).cast::<()>().addr()
    }
}

/// What a run is given from last time: the outcome of the last final
/// answer at its path, and the state kept beside that answer.
#[derive(Clone)]
pub(crate) struct Given {
    pub outcome: Outcome<Erased>,
    pub state: Option<KeptState>,
}

impl Given {
    /// What it gives a body that names `T` and `S`: a value of another type
    /// than `T` is a failure naming both, as a read gives one, and a state
    /// of another type than `S` is none.
    pub fn typed<T: Value, S: Any + Send + Sync>(&self) -> Previous<T, S> {
        let state = self
            .state
            .as_ref()
            .and_then(|kept| kept.state.clone().downcast().ok());
        Previous {
            outcome: self.outcome.clone().downcast(),
            state,
        }
    }
}

/// The pointer to the last final answer at a path: it keeps neither the
/// value nor the state kept beside it alive (contract 5.7). A failure or
/// an absent outcome owns no resource, and is held as it is.
pub(crate) struct Pointer {
    outcome: WeakOutcome,
    state: Option<(Weak<dyn Any + Send + Sync>, u64)>,
}

enum WeakOutcome {
    Value(Weak<Erased>),
    Settled(Outcome<Erased>),
}

impl Pointer {
    /// A pointer to the answer `outcome`, with `state` kept beside it.
    pub fn to(outcome: &Outcome<Erased>, state: Option<&KeptState>) -> Self {
        let outcome = match outcome {
            Outcome::Value(value) => WeakOutcome::Value(Arc::downgrade(value)),
            settled => WeakOutcome::Settled(settled.clone()),
        };
        Pointer {
            outcome,
            state: state.map(|kept| (Arc::downgrade(&kept.state), kept.bytes)),
        }
    }

    /// What a run is given from the answer it points to: none if its value
    /// is gone ("if the result was trimmed, previous gives nothing"), and
    /// no state if the state is gone.
    pub fn given(&self) -> Option<Given> {
        let outcome = match &self.outcome {
            WeakOutcome::Value(value) => Outcome::Value(value.upgrade()?),
            WeakOutcome::Settled(settled) => settled.clone(),
        };
        let state = self.state.as_ref().and_then(|(state, bytes)| {
            let state = state.upgrade()?;
            Some(KeptState {
                state,
                bytes: *bytes,
            })
        });
        Some(Given { outcome, state })
    }
}

/// Whether `produced` is the value `given` gave a run, returned again
/// (contract 5.6, 5.7): the same allocation, compared by its data address
/// alone, never by its vtable. A run holds what it was given until it
/// finishes, so a value it made itself cannot share that address. A
/// failure or an absent outcome is never one: its content is its own
/// either way.
pub(crate) fn returned_again(produced: &Outcome<Erased>, given: &Outcome<Erased>) -> bool {
    match (produced, given) {
        (Outcome::Value(produced), Outcome::Value(given)) => {
            std::ptr::addr_eq(Arc::as_ptr(produced), Arc::as_ptr(given))
        }
        _ => false,
    }
}
