//! What an objective asks of a solve: the sense in which its expression is
//! to be optimised. Objectives are recorded, not acted on.

/// Whether an objective's expression is to be made small or large.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sense {
    Minimize,
    Maximize,
}
