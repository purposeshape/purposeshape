//! What the store's results cost it, in estimated bytes (contract 5.5,
//! 7.6, as ruled, esc-10573-3). A value costs what its kind states, and
//! the state a run kept beside a result what its kind stated keeping it,
//! each once per allocation however many stored results share it. A
//! failure or an absent outcome costs the bytes the store holds for it,
//! each time it is stored: the outcome as stored and the text the failure
//! owns. The store's lookup steps and records cost nothing.

use std::collections::BTreeMap;
use std::mem::{size_of, size_of_val};
use std::sync::Arc;

use crate::failure::Failure;
use crate::outcome::{Erased, Outcome};
use crate::previous::KeptState;
use crate::reference::Ref;
use crate::step::{Step, StepKey};

/// What one stored result holds that costs the store: the allocations it
/// may share with others, each with its bytes, and the bytes it holds of
/// its own.
pub(crate) struct Cost {
    shared: Vec<Shared>,
    own: u64,
}

/// An allocation a stored result holds, by its address, which no other
/// allocation has while a stored result holds it, and its bytes.
#[derive(Clone, Copy)]
struct Shared {
    allocation: usize,
    bytes: u64,
}

impl Cost {
    /// The cost of a result whose outcome is `outcome`, whose kind states
    /// its value costs `value_bytes`, with `kept` kept beside it.
    pub fn of(outcome: &Outcome<Erased>, value_bytes: u64, kept: Option<&KeptState>) -> Self {
        let mut shared = Vec::new();
        let own = match outcome {
            Outcome::Value(value) => {
                shared.push(Shared {
                    allocation: allocation(value),
                    bytes: value_bytes,
                });
                0
            }
            Outcome::Failure(failure) => settled_bytes() + failure_text(failure),
            Outcome::Absent => settled_bytes(),
        };
        if let Some(kept) = kept {
            shared.push(Shared {
                allocation: kept.allocation(),
                bytes: kept.bytes,
            });
        }
        Self { shared, own }
    }
}

/// The address of `value`'s allocation.
fn allocation(value: &Arc<Erased>) -> usize {
    Arc::as_ptr(value).cast::<()>().addr()
}

/// The bytes an outcome takes as the store holds it.
fn settled_bytes() -> u64 {
    as_bytes(size_of::<Outcome<Erased>>())
}

/// The text `failure` owns beyond the outcome that holds it.
fn failure_text(failure: &Failure) -> u64 {
    match failure {
        Failure::BlockedBy { at } | Failure::NotSupposable { at } => ref_text(at),
        Failure::ConflictingChild { step } => step_text(step),
        Failure::FunctionPanicked { message, .. } => as_bytes(message.len()),
        Failure::WrongType { .. }
        | Failure::TwoRequestsAtOnce
        | Failure::OfKind { .. }
        | Failure::Described { .. }
        | Failure::Cycle
        | Failure::TooDeep { .. }
        | Failure::TooManyChildren { .. }
        | Failure::ReadOutsideView => 0,
    }
}

fn ref_text(at: &Ref) -> u64 {
    let steps: u64 = at.steps().iter().map(step_text).sum();
    as_bytes(at.binding_name().len() + size_of_val(at.steps())) + steps
}

fn step_text(step: &Step) -> u64 {
    match step.key() {
        StepKey::Name(name) => as_bytes(name.len()),
        StepKey::Index(_) => 0,
        StepKey::Chain(links) => as_bytes(size_of_val(&**links)),
    }
}

fn as_bytes(bytes: usize) -> u64 {
    u64::try_from(bytes).expect("a count of bytes fits a u64")
}

/// What the store's results cost, summed, with each allocation they hold
/// counted once.
#[derive(Default)]
pub(crate) struct Charge {
    /// Each allocation stored results hold: how many hold it, and its
    /// bytes, as the first to hold it stated them.
    held: BTreeMap<usize, Held>,
    total: u64,
}

#[derive(Clone, Copy)]
struct Held {
    holders: usize,
    bytes: u64,
}

impl Charge {
    /// What the results charged cost, summed.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The bytes charged for `value`'s allocation, as the first stored
    /// result to hold it stated them; none where no stored result holds it.
    pub fn value_bytes(&self, value: &Arc<Erased>) -> Option<u64> {
        self.held.get(&allocation(value)).map(|held| held.bytes)
    }

    /// Charges a stored result of `cost`: its own bytes, and each
    /// allocation no stored result held before.
    pub fn add(&mut self, cost: &Cost) {
        self.total += cost.own;
        for shared in &cost.shared {
            let held = self.held.entry(shared.allocation).or_insert(Held {
                holders: 0,
                bytes: shared.bytes,
            });
            if held.holders == 0 {
                self.total += held.bytes;
            }
            held.holders += 1;
        }
    }

    /// Stops charging a stored result of `cost`, and returns what that
    /// freed: its own bytes, and each allocation no stored result holds
    /// any more.
    pub fn remove(&mut self, cost: &Cost) -> u64 {
        let mut freed = cost.own;
        for shared in &cost.shared {
            let held = self
                .held
                .get_mut(&shared.allocation)
                .expect("a stored result's allocation is charged");
            held.holders -= 1;
            if held.holders == 0 {
                freed += held.bytes;
                self.held.remove(&shared.allocation);
            }
        }
        self.total -= freed;
        freed
    }

    /// What removing stored results one after another would free, worked
    /// out before any is removed.
    pub fn freeing(&self) -> Freeing<'_> {
        Freeing {
            charge: self,
            removed: BTreeMap::new(),
        }
    }
}

/// Removals worked out against a charge that is left as it is: how many
/// holders of each allocation they took.
pub(crate) struct Freeing<'a> {
    charge: &'a Charge,
    removed: BTreeMap<usize, usize>,
}

impl Freeing<'_> {
    /// What removing a stored result of `cost`, after those removed so
    /// far, would free.
    pub fn remove(&mut self, cost: &Cost) -> u64 {
        let mut freed = cost.own;
        for shared in &cost.shared {
            let held = self.charge.held[&shared.allocation];
            let removed = self.removed.entry(shared.allocation).or_default();
            *removed += 1;
            if *removed == held.holders {
                freed += held.bytes;
            }
        }
        freed
    }
}
