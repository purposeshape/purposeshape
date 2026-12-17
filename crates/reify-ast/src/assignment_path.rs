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
