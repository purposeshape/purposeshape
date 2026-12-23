//! An objective as a solve's comparison names it (PRD solve-on-the-core
//! 5.7, leaf ζ #11842; specification 2.2, "Writer", "Before"): its line as
//! written, its sense, who wrote it, and the instance whose braces hold it.
//!
//! A line's writer is the instance of the definition whose text holds it;
//! a line in a sub's braces is a member of the sub, and its writer is the
//! instance that wrote the braces. How instances are laid out stays this
//! crate's, so a writer is given only as typed steps below the solve's
//! owner, or as the instance that wrote the owner's own braces, which is
//! outside the owner. Which writer is inside which is answered here alone
//! ([`Writer::is_inside`]): by belonging, so an instance an expression in
//! braces makes, named under its writer, stands beside the sub that
//! receives it (PROPOSED, specification Part 5 point 23).

use std::sync::Arc;

use reify_core::PathStep;
use reify_eval_source::Sense;

/// An objective line a part's solve uses, as the walk read it at the
/// instance it entered.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectiveLine {
    pub writer: Writer,
    /// The line as written: the sense's word and the expression's text.
    pub line: Arc<str>,
    pub sense: Sense,
    /// For a line written in braces, the instance whose braces hold it,
    /// typed below the solve's owner (empty for the owner itself); `None`
    /// for a line of the instance's own definition.
    pub in_braces_of: Option<Vec<PathStep>>,
}

/// Who wrote an objective line, as seen from a solve's owner.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Writer {
    /// The instance at these typed steps below the owner; none for the
    /// owner itself.
    Below(Vec<PathStep>),
    /// The instance that wrote the owner's own braces: outside the owner.
    OwnersWriter,
}

impl Writer {
    /// Whether this writer is strictly inside `other`: an instance below
    /// the owner is inside each instance whose steps are a strict prefix of
    /// its own, and inside the owner's writer; the owner's writer is inside
    /// no writer the solve sees.
    // G-allow: a solve's ranks count the writers a line's writer is inside (reify-eval-solve)
    pub fn is_inside(&self, other: &Writer) -> bool {
        match (self, other) {
            (Writer::Below(steps), Writer::Below(outer)) => {
                steps.len() > outer.len() && steps.starts_with(outer)
            }
            (Writer::Below(_), Writer::OwnersWriter) => true,
            (Writer::OwnersWriter, _) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{PathName, PathStep};

    use super::Writer;

    fn below(steps: &[&str]) -> Writer {
        Writer::Below(
            steps
                .iter()
                .map(|step| PathStep::Member(PathName::new(*step).expect("an identifier")))
                .collect(),
        )
    }

    #[test]
    fn a_writer_is_inside_each_strict_prefix_and_the_owners_writer() {
        assert!(below(&["a"]).is_inside(&below(&[])));
        assert!(below(&["a", "b"]).is_inside(&below(&["a"])));
        assert!(below(&["a", "b"]).is_inside(&below(&[])));
        assert!(below(&[]).is_inside(&Writer::OwnersWriter));
        assert!(below(&["a"]).is_inside(&Writer::OwnersWriter));
    }

    #[test]
    fn a_writer_is_not_inside_itself_a_sibling_or_anything_below_it() {
        assert!(!below(&["a"]).is_inside(&below(&["a"])));
        assert!(!below(&["a"]).is_inside(&below(&["b"])));
        assert!(!below(&[]).is_inside(&below(&["a"])));
        assert!(!below(&["ab"]).is_inside(&below(&["a"])));
        assert!(!Writer::OwnersWriter.is_inside(&Writer::OwnersWriter));
        assert!(!Writer::OwnersWriter.is_inside(&below(&[])));
    }
}
