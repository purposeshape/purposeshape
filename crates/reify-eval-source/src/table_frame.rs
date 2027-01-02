//! Where the units of a member table stand while one of the two passes of
//! the second output, [`crate::can_read`] and [`crate::can_affect`], reads
//! them: both settle the forms of each definition
//! ([`crate::definition_forms`]), so a frame's instance and its writer are
//! forms.

use reify_core::{PathElement, PathKey, PathName, PathStep};

use crate::definition_forms::Form;
use crate::forall_range::CollectionRoot;
use crate::member_table::MemberTable;
use crate::unit::Units;

/// Where a table's units stand: the instance their bare names read, the
/// writer `self` reads in braces, the braces whose `let`s they read, and,
/// where a forall block's units are read for its verdict on one entry, that
/// entry.
#[derive(Clone, Copy)]
pub(crate) struct Frame<'d> {
    pub(crate) instance: Form<'d>,
    pub(crate) writer: Option<Form<'d>>,
    /// Where the table's units are: its definition's, or the writer's.
    pub(crate) units: &'d Units,
    pub(crate) braces: Option<&'d MemberTable>,
    /// Where a read of the forall block's element reads: nowhere at none.
    pub(crate) element: Option<EntryAt<'d>>,
}

/// One entry of a keyed collection.
#[derive(Clone, Copy)]
pub(crate) struct EntryAt<'d> {
    /// The instance of the frame that declares the collection.
    pub(crate) root: CollectionRoot,
    pub(crate) collection: &'d PathName,
    pub(crate) key: &'d PathKey,
}

impl EntryAt<'_> {
    /// Its steps below the instance that declares the collection.
    pub(crate) fn steps(&self) -> [PathStep; 2] {
        [
            PathStep::Member(self.collection.clone()),
            PathStep::Element(PathElement::Key(self.key.clone())),
        ]
    }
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
