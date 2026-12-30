//! The collections a definition's table writes, which the lowering
//! recognises a count constraint against, and how a sub is written as one.

use reify_ast::{ColonBody, MemberDecl, SubDecl, SubForm};
use reify_core::SourceSpan;

use crate::group::held_branches;

/// A collection the definition's table writes.
pub(crate) struct WrittenCollection {
    pub(crate) name: String,
    pub(crate) list: bool,
    pub(crate) span: SourceSpan,
}

/// The collections a definition's table writes, its own and the ones it
/// inherits, inside group branches too; gathered before its members are
/// lowered, since a count constraint may be written before its collection.
#[derive(Default)]
pub(crate) struct TableCollections {
    collections: Vec<WrittenCollection>,
}

impl TableCollections {
    /// Add the collections `members` write.
    pub(crate) fn gather<'d>(&mut self, members: impl IntoIterator<Item = &'d MemberDecl>) {
        for decl in members {
            if let MemberDecl::Sub(sub) = decl
                && let Some(list) = list_or_keyed(sub)
            {
                self.collections.push(WrittenCollection {
                    name: sub.name.clone(),
                    list,
                    span: sub.span,
                });
            }
            self.gather(held_branches(decl).into_iter().flatten());
        }
    }

    /// The names of the list collections.
    pub(crate) fn lists(&self) -> Vec<&str> {
        self.collections
            .iter()
            .filter(|collection| collection.list)
            .map(|collection| collection.name.as_str())
            .collect()
    }

    /// The collection named `name`, a list or keyed.
    pub(crate) fn named(&self, name: &str) -> Option<&WrittenCollection> {
        self.collections
            .iter()
            .find(|collection| collection.name == name)
    }

    /// Where the collection `name`, one the table writes, is written.
    pub(crate) fn span_of(&self, name: &str) -> SourceSpan {
        self.named(name).map_or_else(
            || panic!("`{name}` is a collection the table writes"),
            |collection| collection.span,
        )
    }
}

/// Whether `sub` is a list collection (`true`) or a keyed one (`false`);
/// `None` for a single sub.
pub(crate) fn list_or_keyed(sub: &SubDecl) -> Option<bool> {
    match &sub.form {
        SubForm::Collection { .. } => Some(true),
        SubForm::Colon {
            body: Some(ColonBody::Keyed(_)),
            ..
        } => Some(false),
        SubForm::Instantiation { .. }
        | SubForm::Colon {
            body: None | Some(ColonBody::Members { .. }),
            ..
        }
        | SubForm::Derived(_) => None,
    }
}
