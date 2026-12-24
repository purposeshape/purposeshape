//! What an objective asks of a solve: the sense in which its expression is
//! to be optimised, and the line it is written as. Objectives are recorded,
//! not acted on.

use std::sync::Arc;

/// Whether an objective's expression is to be made small or large.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sense {
    Minimize,
    Maximize,
}

impl Sense {
    /// The word an objective of this sense is written with.
    pub fn word(self) -> &'static str {
        match self {
            Sense::Minimize => "minimize",
            Sense::Maximize => "maximize",
        }
    }
}

/// An objective member as it is written: its sense, and its line, which is
/// the sense's word, a space, and the source text of its expression exactly
/// as written (`minimize 2 * (rail + post)`), a trailing guard not part of it.
/// A solve's record and its reports name an objective by its line (spec 2.2,
/// "Writer"); the line is read from the source, never re-rendered.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WrittenObjective {
    pub sense: Sense,
    pub line: Arc<str>,
}
