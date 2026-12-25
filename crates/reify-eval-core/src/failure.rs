//! The two sorts of failure (contract 9). A `Failure` is an outcome: it
//! follows from the inputs. An `OutsideFailure` does not, so it is never an
//! outcome and nothing stores it.

use std::any::Any;

use crate::description::Description;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::hash::Encoder;
use crate::kind_id::KindId;
use crate::reference::Ref;
use crate::step::Step;

/// A failure that follows from the inputs. None names a path (contract
/// 5.4), so equal failures at two places have one content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// A read asked for one type and the value read is of another.
    WrongType {
        expected: &'static str,
        found: &'static str,
    },
    /// A body made a second request before the first was answered (O2).
    TwoRequestsAtOnce,
    /// A reader's answer: what it read at `at` failed. The chain to the
    /// cause is the recorded reads (contract 9).
    BlockedBy { at: Ref },
    /// A failure a body states in its kind's own terms, by a code the kind
    /// defines and the core never interprets.
    OfKind { kind: KindId, code: &'static str },
    /// A failure a body states in its kind's own terms, by a code as
    /// `OfKind` does, with a description of a type the kind chooses.
    Described {
        kind: KindId,
        code: &'static str,
        description: Description,
    },
    /// The node is on a ring of waits, each node on it needing the next
    /// one's answer (contract 7.7). It names and counts no place, so every
    /// node on the ring, wherever the ring was entered, has this one value.
    /// A node on the ring is answered in the snapshot's index only, and
    /// nothing is filed in the store for it; a reader off the ring that
    /// answers this failure as its own is filed like any other result.
    Cycle,
    /// The path's node is more steps below its root than the snapshot's
    /// depth setting, `limit`, allows (contract 7.6). It names no path, so
    /// the first path too deep on a chain and every path below it have this
    /// one value. A path is given it in the snapshot's index only, and
    /// nothing is filed in the store for it.
    TooDeep { limit: u64 },
    /// The node declares more children than the snapshot's children
    /// setting, `limit`, allows (contract 7.6): the steps its run declared
    /// and the steps its value declares, a step declared both ways once. It
    /// names no path. The node is given it in the snapshot's index only,
    /// while the store keeps the value as its body produced it, so another
    /// snapshot's setting may accept the value. A child its value declares
    /// answers it too; a child its run declared was answered first, and
    /// keeps that answer.
    TooManyChildren { limit: u64 },
    /// A run declared two different declarations at `step` below its own
    /// place (contract 7.1). It names no path.
    ConflictingChild { step: Step },
    /// A run opened a view whose substitution supposes an outcome at `at`,
    /// which names no node's place of its own: nothing, an input, a
    /// constant, or a place an earlier item names. Anything a view may
    /// substitute must have exactly one path (contract 6).
    NotSupposable { at: Ref },
    /// A body that opened a view made a read outside it, of a ref or a
    /// child (O9): from then on it reads only through its views. It names
    /// no path.
    ReadOutsideView,
    /// The kind's `function`, which it supplies beside its body (contract
    /// 2.2), panicked with `message` on a result already stored, at the
    /// path that needed what the function gives (contract 9; Leo's ruling
    /// of 2026-12-20, esc-12076-3). It names no path. Like `TooDeep`, a
    /// path is given it in the snapshot's index only, and nothing is filed
    /// in the store for that path; a reader that answers it as its own, as
    /// blocked by it, is filed like any other result.
    FunctionPanicked {
        function: BesideBody,
        message: String,
    },
}

impl Failure {
    /// Whether this is a failure the core gives a path in a snapshot's
    /// index only, never filing it in the store for that path: a fact about
    /// the path in that snapshot, a cycle (7.7), a limit (7.6) or a panic
    /// beside the body on a result already stored (contract 9). This is
    /// the one home of that set.
    pub(crate) fn is_given_in_index_only(&self) -> bool {
        matches!(
            self,
            Failure::Cycle
                | Failure::TooDeep { .. }
                | Failure::TooManyChildren { .. }
                | Failure::FunctionPanicked { .. }
        )
    }

    pub(crate) fn encode(&self, encoder: &mut Encoder) {
        match self {
            Failure::WrongType { expected, found } => {
                encoder.tag("failure.wrong_type").text(expected).text(found);
            }
            Failure::TwoRequestsAtOnce => {
                encoder.tag("failure.two_requests_at_once");
            }
            Failure::BlockedBy { at } => {
                encoder.tag("failure.blocked_by");
                at.encode(encoder);
            }
            Failure::OfKind { kind, code } => {
                encoder.tag("failure.of_kind").text(kind.0).text(code);
            }
            Failure::Described {
                kind,
                code,
                description,
            } => {
                encoder.tag("failure.described").text(kind.0).text(code);
                description.encode(encoder);
            }
            Failure::Cycle => {
                encoder.tag("failure.cycle");
            }
            Failure::TooDeep { limit } => {
                encoder.tag("failure.too_deep").number(*limit);
            }
            Failure::TooManyChildren { limit } => {
                encoder.tag("failure.too_many_children").number(*limit);
            }
            Failure::ConflictingChild { step } => {
                encoder.tag("failure.conflicting_child");
                step.encode(encoder);
            }
            Failure::NotSupposable { at } => {
                encoder.tag("failure.not_supposable");
                at.encode(encoder);
            }
            Failure::ReadOutsideView => {
                encoder.tag("failure.read_outside_view");
            }
            Failure::FunctionPanicked { function, message } => {
                encoder
                    .tag("failure.function_panicked")
                    .text(function.name())
                    .text(message);
            }
        }
    }
}

/// A failure outside the inputs: a fault of the core's setup or of a kind's
/// own work, reported to the host and stored nowhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutsideFailure {
    /// A declaration names a kind the core was not built with.
    UnknownKind {
        kind: &'static str,
    },
    /// A body was suspended waiting on something other than the core.
    WaitedOutsideCore,
    BodyPanicked {
        message: String,
    },
    /// The kind's `function`, which it supplies beside its body (contract
    /// 2.2), panicked with `message` on a value a run had just produced:
    /// the run ends, nothing is filed for it, and each path that needed it
    /// is pending with this (contract 9). On a result already stored the
    /// panic is `Failure::FunctionPanicked` instead.
    FunctionPanicked {
        function: BesideBody,
        message: String,
    },
    /// A body asked for a section on a resource nobody added.
    NoResource {
        resource: &'static str,
    },
    /// The section a body waited on panicked; its resource is dead from
    /// then on.
    SectionPanicked {
        resource: &'static str,
        message: String,
    },
    /// A body asked for a section on a dead resource; `death` says what
    /// killed it.
    ResourceDead {
        resource: &'static str,
        death: ResourceDeath,
    },
    /// A kind's own work ran out of memory in `resource`.
    OutOfMemory {
        resource: &'static str,
    },
}

/// A function a kind supplies beside its body (contract 2.2), as a panic
/// in it is reported (`OutsideFailure::FunctionPanicked`,
/// `Failure::FunctionPanicked`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BesideBody {
    Content,
    Declares,
    Steps,
    Size,
}

impl BesideBody {
    /// The function's name, as the kind's interface spells it.
    pub fn name(self) -> &'static str {
        match self {
            BesideBody::Content => "content",
            BesideBody::Declares => "declares",
            BesideBody::Steps => "steps",
            BesideBody::Size => "size",
        }
    }
}

/// A panic the core caught in a function a kind supplies beside its body:
/// which function, and the panic's message. A site that caught it turns it
/// into an `OutsideFailure` where the function ran on a value a run has
/// just produced, and into a `Failure` where it ran on a result already
/// stored (contract 9; Leo's ruling of 2026-12-20, esc-12076-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Panicked {
    pub function: BesideBody,
    pub message: String,
}

impl From<Panicked> for OutsideFailure {
    fn from(panicked: Panicked) -> Self {
        let Panicked { function, message } = panicked;
        OutsideFailure::FunctionPanicked { function, message }
    }
}

impl From<Panicked> for Failure {
    fn from(panicked: Panicked) -> Self {
        let Panicked { function, message } = panicked;
        Failure::FunctionPanicked { function, message }
    }
}

/// What killed a resource: the work on its thread that panicked, with the
/// panic's message. A dead resource is never touched again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceDeath {
    /// Making it panicked, so it never existed.
    MakePanicked { message: String },
    /// A section on it panicked.
    SectionPanicked { message: String },
    /// Giving back a thing held in it panicked.
    ReleasePanicked { message: String },
}

/// The text a panic was raised with.
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        String::from("the panic's payload was not text")
    }
}

impl Fingerprinted for ResourceDeath {
    fn describe(&self, canon: &mut Canon) -> Described {
        let (how, message) = match self {
            ResourceDeath::MakePanicked { message } => ("make panicked", message),
            ResourceDeath::SectionPanicked { message } => ("section panicked", message),
            ResourceDeath::ReleasePanicked { message } => ("release panicked", message),
        };
        canon.tag(how).text(message);
        Ok(())
    }
}
