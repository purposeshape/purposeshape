//! What a name answers when two or more of its declarations hold (rule E;
//! PRD 5.4): a failure of its own code, naming each colliding declaration
//! by its position among the name's declarations and by the guard cells it
//! read holding. It is a description of its own and not an
//! [`InstanceFailure`](crate::failure::InstanceFailure) variant, so the
//! core refs it holds never reach a host's answer. The refs are relative to
//! the failing node's own bindings, as a cause's refs are, so it holds no
//! path (contract 5.4).

use reify_eval_core::{Hash128, Ref};

use crate::content::content_of;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct AmbiguousDeclaration {
    /// The declarations that hold, in declaration order.
    pub(crate) colliding: Vec<Collided>,
}

/// One declaration that holds: its position among the name's declarations,
/// and its guard cells, outermost first, every one read holding; none for
/// a declaration with no guard.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Collided {
    pub(crate) position: u64,
    pub(crate) guards: Vec<Ref>,
}

impl AmbiguousDeclaration {
    pub(crate) const CODE: &'static str = "ambiguous-declaration";

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}
