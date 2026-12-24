//! What a member whose presence is undetermined answers (PRD 5.4): a
//! failure of its own code, naming the cell that was undefined, a guard or
//! a collection's count, and the class of why. It is a description of its own and not an
//! [`InstanceFailure`](crate::failure::InstanceFailure) variant, so the
//! core ref it holds never reaches a host's answer. The ref is relative to
//! the failing node's own bindings, as a cause's refs are, so it holds no
//! path (contract 5.4).

use reify_eval_core::{Failure, Hash128, Ref};

use crate::cause::Class;
use crate::content::content_of;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PresenceUndetermined {
    /// Where the undefined value was read: a guard cell, the count cell of
    /// a list collection, or, for a forall block, the collection whose
    /// presence that left undetermined, or, for a forall block over values,
    /// its own range unit.
    pub(crate) undefined_at: Ref,
    pub(crate) class: Class,
}

impl PresenceUndetermined {
    pub(crate) const CODE: &'static str = "presence-undetermined";

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }

    /// The undetermined presence `failure` describes, where it describes
    /// one; none for every other failure. A walk reads the ref it names to
    /// follow a structure read's gap (`trial_walk`).
    pub(crate) fn of(failure: &Failure) -> Option<PresenceUndetermined> {
        match failure {
            Failure::Described { description, .. } => {
                description.read::<PresenceUndetermined>().cloned()
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::{Description, Failure, KindId, Ref};

    use super::PresenceUndetermined;
    use crate::cause::Class;

    /// A described undetermined presence is decoded with its ref and
    /// class; a blocked-by is none.
    #[test]
    fn an_undetermined_presence_is_decoded_from_its_described_failure() {
        let undetermined = PresenceUndetermined {
            undefined_at: Ref::binding("declarer"),
            class: Class::Other,
        };
        let failure = Failure::Described {
            kind: KindId("test.kind"),
            code: PresenceUndetermined::CODE,
            description: Description::of(undetermined.clone(), undetermined.content()),
        };
        assert_eq!(PresenceUndetermined::of(&failure), Some(undetermined));
        assert_eq!(
            PresenceUndetermined::of(&Failure::BlockedBy {
                at: Ref::binding("declarer"),
            }),
            None
        );
    }
}
