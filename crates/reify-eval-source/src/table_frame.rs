//! Where the units of a member table stand while one of the two passes of
//! the second output, [`crate::can_read`] and [`crate::can_affect`], reads
//! them: both settle the forms of each definition
//! ([`crate::definition_forms`]), so a frame's instance and its writer are
//! forms.

use crate::definition_forms::Form;
use crate::forall_range::ForallOver;
use crate::member_table::MemberTable;
use crate::unit::Units;

/// Where a table's units stand: the instance their bare names read, the
/// writer `self` reads in braces, the braces whose `let`s they read, and
/// what the forall block one of them is the constraint of ranges over.
#[derive(Clone, Copy)]
pub(crate) struct Frame<'d> {
    pub(crate) instance: Form<'d>,
    pub(crate) writer: Option<Form<'d>>,
    /// Where the table's units are: its definition's, or the writer's.
    pub(crate) units: &'d Units,
    pub(crate) braces: Option<&'d MemberTable>,
    /// What an element read stands at an element of.
    pub(crate) element: Option<&'d ForallOver>,
}

impl<'d> Frame<'d> {
    pub(crate) fn own(instance: Form<'d>) -> Self {
        Self {
            instance,
            writer: None,
            units: &instance.definition.units,
            braces: None,
            element: None,
        }
    }

    /// The frame of the braces `braces`, about an instance of `instance`,
    /// that `writer` writes.
    pub(crate) fn braces(
        instance: Form<'d>,
        writer: Form<'d>,
        braces: Option<&'d MemberTable>,
    ) -> Self {
        Self {
            instance,
            writer: Some(writer),
            units: &writer.definition.units,
            braces,
            element: None,
        }
    }
}
