#[cfg(test)]
mod tests {
    use super::parts;

    fn split(unknowns: &[&'static str], links: &[(u32, &[&'static str])], absent: &[u32]) -> Vec<Vec<&'static str>> {
        let links: Vec<(u32, Vec<&'static str>)> =
            links.iter().map(|(id, tied)| (*id, tied.to_vec())).collect();
        parts(unknowns, &links, absent)
    }

    #[test]
    fn unknowns_no_link_ties_are_each_a_part_of_their_own() {
        assert_eq!(split(&["a", "b"], &[], &[]), vec![vec!["a"], vec!["b"]]);
    }

    #[test]
    fn a_link_ties_its_unknowns_into_one_part_in_the_unknowns_order() {
        assert_eq!(
            split(&["a", "b", "c"], &[(1, &["c", "a"])], &[]),
            vec![vec!["a", "c"], vec!["b"]]
        );
    }

    /// Ties are transitive, and a part sits where its first unknown does.
    #[test]
    fn parts_are_the_connected_components_in_the_unknowns_order() {
        assert_eq!(
            split(
                &["a", "b", "c", "d", "e"],
                &[(1, &["d", "b"]), (2, &["e", "c"]), (3, &["a", "e"])],
                &[]
            ),
            vec![vec!["a", "c", "e"], vec!["b", "d"]]
        );
    }

    #[test]
    fn an_absent_link_ties_nothing() {
        assert_eq!(
            split(&["a", "b"], &[(1, &["a", "b"])], &[1]),
            vec![vec!["a"], vec!["b"]]
        );
        assert_eq!(
            split(&["a", "b"], &[(1, &["a", "b"]), (2, &["b", "a"])], &[1]),
            vec![vec!["a", "b"]]
        );
    }

    #[test]
    fn a_link_of_one_unknown_ties_nothing() {
        assert_eq!(
            split(&["a", "b"], &[(1, &["a"]), (2, &["b"])], &[]),
            vec![vec!["a"], vec!["b"]]
        );
    }

    /// Spec Part 5 point 2: absence alone splits. A link whose presence is
    /// undetermined, or one left out of a trial's judgement, is not absent,
    /// so it ties.
    #[test]
    fn a_link_absence_does_not_name_still_ties() {
        assert_eq!(
            split(&["a", "b"], &[(1, &["a", "b"])], &[7]),
            vec![vec!["a", "b"]]
        );
    }

    /// A link naming an unknown that is not in the list (one absent itself)
    /// ties only those it names that are.
    #[test]
    fn a_link_ties_only_the_unknowns_listed() {
        assert_eq!(
            split(&["a", "b"], &[(1, &["a", "z"])], &[]),
            vec![vec!["a"], vec!["b"]]
        );
    }
}
