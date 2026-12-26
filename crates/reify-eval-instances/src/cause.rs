//! Why a result is undefined (PRD 5.4): its root cause, and the class of
//! that cause. A cause's refs are the core refs the node read, relative to
//! its own bindings, so a cause holds no path and is equal at every place.
//!
//! The constructors are the one home of the class rule (design D13 item
//! 12): a root's parameter with no value and a literal `undef` are
//! partial; an operation that had no value, and a parameter with no value
//! below a root, are other; a read of undefined things is partial when
//! every one of them is, so one "other" makes it other. A parameter of an
//! instance made by an expression whose argument had no value is of the
//! class its maker read that argument as (PRD 5.4, "A cause across a
//! constructor call"), and so is a read of such a parameter back out of the
//! value the reading's cell made (D10(h)). An unknown the solve decided no
//! value for takes its reason's class (leaf η #11843: other, but where its
//! presence is undetermined, the class of its guard's cause); one a trial
//! assigns nothing is other.
//!
//! The reason a solve decided nothing for is held here behind
//! [`UndecidedReason`], which `solve_reason::Reason` implements: this module
//! names no solve type, for the modules a reason is built from read causes,
//! and naming one would close a module cycle (INV-ARCH-1). The reason is
//! read back as its own type by `Cause::undecided_reason`, written in
//! `solve_reason.rs` beside that type.

use std::any::Any;
use std::fmt::Debug;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use reify_eval_core::{Hash128, Ref};

/// The class of an undefined result's cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    /// Every root cause is a root's parameter with no value or a literal
    /// `undef`: the design is partial.
    Partial,
    Other,
}

impl Class {
    /// The class of `classes` taken together: partial when every one is,
    /// so one other makes it other; none where there is none.
    pub(crate) fn of_all(classes: impl IntoIterator<Item = Class>) -> Option<Class> {
        let mut classes = classes.into_iter().peekable();
        classes.peek()?;
        Some(if classes.all(|class| class == Class::Partial) {
            Class::Partial
        } else {
            Class::Other
        })
    }
}

/// The root cause a node knows from its own declaration, or the refs it
/// read that were undefined or not there, each relative to that node's
/// bindings. A walk under a trial shows a verdict's own cause, one hop,
/// only as the opaque `trial_walk::VerdictCause` (PRD solve-on-the-core
/// 5.1), so its refs do not cross the crate's face (decision D2).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Cause {
    NoValueGiven,
    LiteralUndef,
    OperationHadNoValue,
    /// The argument an instance was made with had no value.
    ArgumentHadNoValue,
    /// The solve decided no value for the unknown, for the reason held.
    Undecided(UndecidedCause),
    /// The trial being read assigns the unknown nothing: it is of another
    /// part of its solve's group (PRD 5.5 step 4).
    NotAssignedInTrial,
    Read(Vec<Ref>),
}

/// What a cause knows of the reason a solve decided no value for an
/// unknown: its content, by which the cause is equal and hashed, and its
/// class.
pub(crate) trait UndecidedReason: Any + Debug + Send + Sync {
    fn content(&self) -> Hash128;
    fn class(&self) -> Class;
}

/// The reason a solve decided no value for an unknown, as its cell's cause
/// holds it: equal and hashed by the reason's content, since a reason holds
/// values that are neither `Eq` nor `Hash`. The content is taken once, when
/// the cause is made, so comparing and hashing a cause never walks the
/// reason's verdicts and best points again.
#[derive(Debug, Clone)]
pub(crate) struct UndecidedCause {
    content: Hash128,
    reason: Arc<dyn UndecidedReason>,
}

impl UndecidedCause {
    /// The reason held, for `solve_reason` to read back as its own type.
    pub(crate) fn reason(&self) -> &dyn UndecidedReason {
        self.reason.as_ref()
    }
}

impl PartialEq for UndecidedCause {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content
    }
}

impl Eq for UndecidedCause {}

impl Hash for UndecidedCause {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.content.hash(state);
    }
}

/// An undefined result's cause and class.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Undefined {
    cause: Cause,
    class: Class,
}

impl Undefined {
    /// No value was given: partial at a root, other below one.
    pub(crate) fn no_value_given(at_root: bool) -> Self {
        Self {
            cause: Cause::NoValueGiven,
            class: if at_root {
                Class::Partial
            } else {
                Class::Other
            },
        }
    }

    /// The source is the literal `undef`.
    pub(crate) fn literal() -> Self {
        Self {
            cause: Cause::LiteralUndef,
            class: Class::Partial,
        }
    }

    /// An operation had no value.
    pub(crate) fn operation() -> Self {
        Self {
            cause: Cause::OperationHadNoValue,
            class: Class::Other,
        }
    }

    /// The argument the parameter's instance was made with had no value,
    /// which its maker read as of `class`; or, read back out of a value the
    /// reading's cell made, the arguments it was made with had none, of
    /// `class` taken together.
    pub(crate) fn argument(class: Class) -> Self {
        Self {
            cause: Cause::ArgumentHadNoValue,
            class,
        }
    }

    /// The solve decided no value for the unknown, for `reason` (leaf η
    /// #11843): of the reason's class (D13 item 12), carrying the reason.
    pub(crate) fn undecided(reason: &(impl UndecidedReason + Clone)) -> Self {
        Self {
            class: reason.class(),
            cause: Cause::Undecided(UndecidedCause {
                content: reason.content(),
                reason: Arc::new(reason.clone()),
            }),
        }
    }

    /// The trial being read assigns the unknown nothing (PRD 5.1, 5.5 step
    /// 4): other, so the flag for a partial design never excuses a verdict
    /// that reads it.
    pub(crate) fn not_assigned_in_trial() -> Self {
        Self {
            cause: Cause::NotAssignedInTrial,
            class: Class::Other,
        }
    }

    /// The refs of `reads` were undefined, each of its class; none where
    /// nothing read was.
    pub(crate) fn read(reads: Vec<(Ref, Class)>) -> Option<Self> {
        let class = Class::of_all(reads.iter().map(|(_, class)| *class))?;
        Some(Self {
            cause: Cause::Read(reads.into_iter().map(|(at, _)| at).collect()),
            class,
        })
    }

    pub(crate) fn cause(&self) -> &Cause {
        &self.cause
    }

    pub(crate) fn class(&self) -> Class {
        self.class
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::Ref;

    use super::{Cause, Class, Undefined};

    #[test]
    fn a_read_is_partial_only_when_every_undefined_read_is() {
        let partial = (Ref::binding("a"), Class::Partial);
        let other = (Ref::binding("b"), Class::Other);
        assert_eq!(
            Undefined::read(vec![partial.clone()]).map(|u| u.class()),
            Some(Class::Partial)
        );
        let mixed = Undefined::read(vec![partial, other]).expect("two reads were undefined");
        assert_eq!(mixed.class(), Class::Other);
        assert_eq!(
            *mixed.cause(),
            Cause::Read(vec![Ref::binding("a"), Ref::binding("b")])
        );
        assert_eq!(Undefined::read(Vec::new()), None);
    }

    #[test]
    fn no_value_given_is_partial_at_a_root_alone() {
        assert_eq!(Undefined::no_value_given(true).class(), Class::Partial);
        assert_eq!(Undefined::no_value_given(false).class(), Class::Other);
        assert_eq!(Undefined::literal().class(), Class::Partial);
        assert_eq!(Undefined::operation().class(), Class::Other);
        assert_eq!(Undefined::not_assigned_in_trial().class(), Class::Other);
        for class in [Class::Partial, Class::Other] {
            assert_eq!(Undefined::argument(class).class(), class);
        }
    }
}
