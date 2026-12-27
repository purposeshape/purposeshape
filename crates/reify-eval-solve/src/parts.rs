//! A group's parts (docs/prds/solve-on-the-core.md section 5.5 step 2;
//! specification 1, "Part", and Part 5 point 2): the unknowns its present
//! links tie together. The links, each with the unknowns it ties and
//! whether it is there, are the instance crate's `group_links`; one that
//! is absent, by a guard read before the first trial, ties nothing.
//! Absence alone splits: a link whose presence is undetermined, or that a
//! trial leaves out of its judgement, still ties. Pure, over the caller's
//! ids.

/// The parts of `unknowns`: the connected components of the links not
/// `absent`, each a part's unknowns in `unknowns`' order, the parts in the
/// order of their first unknowns. A link ties only those of its unknowns
/// that `unknowns` lists; its unknowns are borrowed, never copied.
pub(crate) fn parts<U: PartialEq + Clone, L: PartialEq, T: AsRef<[U]>>(
    unknowns: &[U],
    links: &[(L, T)],
    absent: &[L],
) -> Vec<Vec<U>> {
    let mut part_of: Vec<usize> = (0..unknowns.len()).collect();
    for (link, tied) in links {
        if absent.contains(link) {
            continue;
        }
        let mut at = tied
            .as_ref()
            .iter()
            .filter_map(|unknown| unknowns.iter().position(|listed| listed == unknown));
        let Some(first) = at.next() else {
            continue;
        };
        for other in at {
            let (kept, merged) = (part_of[first], part_of[other]);
            for label in &mut part_of {
                if *label == merged {
                    *label = kept;
                }
            }
        }
    }
    let mut labels: Vec<usize> = Vec::new();
    let mut found: Vec<Vec<U>> = Vec::new();
    for (unknown, label) in unknowns.iter().zip(&part_of) {
        match labels.iter().position(|seen| seen == label) {
            Some(at) => found[at].push(unknown.clone()),
            None => {
                labels.push(*label);
                found.push(vec![unknown.clone()]);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::parts;

    fn split(
        unknowns: &[&'static str],
        links: &[(u32, &[&'static str])],
        absent: &[u32],
    ) -> Vec<Vec<&'static str>> {
        let links: Vec<(u32, Vec<&'static str>)> = links
            .iter()
            .map(|(id, tied)| (*id, tied.to_vec()))
            .collect();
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
