//! What an answer read, as a host is told it (PRD 5.2, 12.2): a place a
//! body or the stored requests a lookup followed asked for, resolved, or a
//! child the answer's run declared and read.

use crate::input::InputKey;
use crate::path::Path;
use crate::step::Step;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// The answer at a path.
    Answer(Path),
    /// The declaration of the node at a path: read while turning a ref
    /// into a path, since a passed binding walked through that declarer
    /// (PRD 13.2 point 30); for a view-opener, also a declaration member
    /// of what its trials rested on.
    Declaration(Path),
    /// A snapshot input.
    Input(InputKey),
    /// The child the answer's run declared at this step below its own
    /// path, and read.
    Child(Step),
}
