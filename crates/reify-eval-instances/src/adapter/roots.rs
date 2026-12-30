//! The binding names a unit's references are read through (PRD 5.5): a
//! reference rooted at the unit's instance reads through one binding, and
//! one rooted at its writer through another. Every node reads them through
//! [`INSTANCE`] and [`WRITER`], save a parameter given a guarded argument
//! handed down by path (leaf ψ₃ #12085, [`crate::handed_arguments`]), which
//! evaluates that argument at the instance the argument's braces are
//! written on and its own default at its own instance, in one node, so it
//! binds the argument's two places under names of their own
//! ([`ARGUMENT_INSTANCE`], [`ARGUMENT_WRITER`]). [`Roots::of_argument`] says
//! which of the two a node's argument is read through, for its guard, its
//! unit, its writer's unknown and the placements it is re-expressed by
//! ([`crate::handed_down`]) alike.

use reify_eval_core::{Cx, Produced, Ref};

use crate::cell_result::CellResult;
use crate::core_seam;
use crate::declarations::{ARGUMENT_HANDED, ARGUMENT_INSTANCE, ARGUMENT_WRITER, INSTANCE, WRITER};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Roots {
    instance: &'static str,
    writer: &'static str,
}

impl Roots {
    /// A node's own: its instance and its writer.
    pub(crate) const OWN: Roots = Roots {
        instance: INSTANCE,
        writer: WRITER,
    };

    /// A guarded handed argument's: the instance its braces are written on
    /// and that instance's writer, as the node binds them.
    pub(crate) const HANDED_ARGUMENT: Roots = Roots {
        instance: ARGUMENT_INSTANCE,
        writer: ARGUMENT_WRITER,
    };

    /// What the argument the node is given is read through: the argument's
    /// own places where the node binds them, for a guarded one handed down
    /// by path, else the node's own.
    pub(crate) async fn of_argument(cx: &Cx) -> Result<Roots, Produced<CellResult>> {
        let handed = core_seam::optional::<(), _>(cx, &Ref::binding(ARGUMENT_HANDED)).await?;
        Ok(match handed {
            Some(_) => Roots::HANDED_ARGUMENT,
            None => Roots::OWN,
        })
    }

    /// `at`, a ref the adapter roots at [`INSTANCE`] or [`WRITER`], read
    /// through these names instead; any other ref unchanged.
    pub(crate) fn rebased(self, at: Ref) -> Ref {
        let binding = match at.binding_name() {
            name if name == INSTANCE => self.instance,
            name if name == WRITER => self.writer,
            _ => return at,
        };
        if self == Roots::OWN {
            return at;
        }
        at.steps()
            .iter()
            .fold(Ref::binding(binding), |rebased, step| {
                rebased.step(step.clone())
            })
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_eval_core::Ref;

    use super::Roots;
    use crate::declarations::{ARGUMENT_INSTANCE, ARGUMENT_WRITER, ELEMENT, INSTANCE, WRITER};
    use crate::step_map;

    #[test]
    fn a_ref_is_read_through_the_roots_it_is_given() {
        let t = step_map::member(&PathName::new("t").expect("an identifier"));
        let at = |name: &str| Ref::binding(name).step(t.clone());
        assert_eq!(Roots::OWN.rebased(at(INSTANCE)), at(INSTANCE));
        assert_eq!(
            Roots::HANDED_ARGUMENT.rebased(at(INSTANCE)),
            at(ARGUMENT_INSTANCE)
        );
        assert_eq!(
            Roots::HANDED_ARGUMENT.rebased(at(WRITER)),
            at(ARGUMENT_WRITER)
        );
        assert_eq!(Roots::HANDED_ARGUMENT.rebased(at(ELEMENT)), at(ELEMENT));
    }
}
