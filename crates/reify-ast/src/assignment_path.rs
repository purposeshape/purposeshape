//! The name of an assignment in a sub's braces: one name, or a path through
//! subs (`mid.leaf.w`). See docs/prds/solve-on-the-core.md D17 and
//! docs/solve-specification.md 2.8.

use std::fmt;

use reify_core::{SourceSpan, SpannedIdent};

/// The name an assignment in a sub's braces assigns: a parameter's name, or a
/// path of two or more names through subs, each hop spanned.
///
/// Never empty. A reader that wants a parameter's name asks [`Self::as_name`],
/// which answers only for one hop, so no reader can take a hop of a longer
/// path for the whole name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentPath {
    hops: Vec<SpannedIdent>,
}

impl AssignmentPath {
    /// A path of the given hops, in source order.
    ///
    /// Panics if `hops` is empty.
    pub fn new(hops: Vec<SpannedIdent>) -> Self {
        assert!(
            !hops.is_empty(),
            "an assignment path has at least one hop: an empty path names nothing"
        );
        Self { hops }
    }

    /// Every hop, in source order; never empty.
    pub fn hops(&self) -> &[SpannedIdent] {
        &self.hops
    }

    /// The parameter's name when the path is one name; `None` for a path of
    /// two or more names.
    pub fn as_name(&self) -> Option<&SpannedIdent> {
        match self.hops.as_slice() {
            [name] => Some(name),
            _ => None,
        }
    }

    /// From the first hop's start to the last hop's end.
    pub fn span(&self) -> SourceSpan {
        let first = self
            .hops
            .first()
            .expect("an assignment path is never empty");
        let last = self.hops.last().expect("an assignment path is never empty");
        SourceSpan::new(first.span.start, last.span.end)
    }
}

impl From<SpannedIdent> for AssignmentPath {
    fn from(name: SpannedIdent) -> Self {
        Self { hops: vec![name] }
    }
}

/// The hops joined by `.`, for messages only; never parsed back.
impl fmt::Display for AssignmentPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, hop) in self.hops.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            f.write_str(&hop.name)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::AssignmentPath;
    use reify_core::{SourceSpan, SpannedIdent};

    fn hop(name: &str, start: u32) -> SpannedIdent {
        SpannedIdent {
            name: name.to_string(),
            span: SourceSpan::new(start, start + name.len() as u32),
        }
    }

    #[test]
    #[should_panic(expected = "an assignment path has at least one hop")]
    fn a_path_of_no_hops_is_refused() {
        let _ = AssignmentPath::new(Vec::new());
    }

    #[test]
    fn a_one_hop_path_is_a_name() {
        let path = AssignmentPath::new(vec![hop("t", 4)]);
        assert_eq!(path.hops().len(), 1);
        let name = path.as_name().expect("a one-hop path is a name");
        assert_eq!(name.name, "t");
        assert_eq!(name.span, SourceSpan::new(4, 5));
    }

    #[test]
    fn a_two_hop_path_is_not_a_name() {
        let path = AssignmentPath::new(vec![hop("leaf", 0), hop("t", 5)]);
        assert!(path.as_name().is_none());
        assert_eq!(path.hops().len(), 2);
    }

    #[test]
    fn a_path_displays_its_hops_joined_by_dots() {
        let path = AssignmentPath::new(vec![hop("leaf", 0), hop("t", 5)]);
        assert_eq!(path.to_string(), "leaf.t");
        let path = AssignmentPath::new(vec![hop("mid", 0), hop("leaf", 4), hop("w", 9)]);
        assert_eq!(path.to_string(), "mid.leaf.w");
    }

    #[test]
    fn a_path_spans_its_first_hop_to_its_last() {
        let path = AssignmentPath::new(vec![hop("mid", 10), hop("leaf", 14), hop("w", 19)]);
        assert_eq!(path.span(), SourceSpan::new(10, 20));
    }

    #[test]
    fn a_spanned_ident_is_a_one_hop_path() {
        let path: AssignmentPath = hop("t", 7).into();
        assert_eq!(path.hops(), &[hop("t", 7)]);
        assert_eq!(path.as_name().map(|n| n.name.as_str()), Some("t"));
    }
}
