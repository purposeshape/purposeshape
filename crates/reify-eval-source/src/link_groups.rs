//! The one statement of how links make groups (specification 1, "Group"):
//! two things are in one group where a chain of links joins them, each link
//! joining everything it holds. The affect pass takes its solve groups and
//! its tie classes from here (`affect_closures`, over the source sets of a
//! definition's links), and the instance layer takes a problem's groups
//! from here too (`reify-eval-instances`' `problem_relations/groups.rs`,
//! over the unknowns that reach each link), so the two cannot group the
//! same links differently.

use std::collections::HashSet;
use std::hash::Hash;

/// The groups `links` make: each link's items share a group, and two links
/// that share an item share theirs. An empty link joins nothing, and an
/// item no link holds is in no group. The groups come in no stated order.
pub fn link_groups<T: Clone + Eq + Hash>(
    links: impl IntoIterator<Item = HashSet<T>>,
) -> Vec<HashSet<T>> {
    let mut found: Vec<HashSet<T>> = Vec::new();
    for link in links {
        if link.is_empty() {
            continue;
        }
        let mut merged = link;
        let mut kept = Vec::with_capacity(found.len() + 1);
        for group in found.drain(..) {
            if group.iter().any(|item| merged.contains(item)) {
                merged.extend(group);
            } else {
                kept.push(group);
            }
        }
        kept.push(merged);
        found = kept;
    }
    found
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::link_groups;

    fn sorted(groups: Vec<HashSet<u8>>) -> Vec<Vec<u8>> {
        let mut groups: Vec<Vec<u8>> = groups
            .into_iter()
            .map(|group| {
                let mut group: Vec<u8> = group.into_iter().collect();
                group.sort_unstable();
                group
            })
            .collect();
        groups.sort();
        groups
    }

    /// A chain of links joins its ends; a link that shares nothing stays
    /// apart, and an empty link joins nothing.
    #[test]
    fn a_chain_of_links_joins_its_ends_and_nothing_else() {
        let links = [
            HashSet::from([1, 2]),
            HashSet::from([5]),
            HashSet::new(),
            HashSet::from([3, 4]),
            HashSet::from([2, 3]),
        ];
        assert_eq!(sorted(link_groups(links)), [vec![1, 2, 3, 4], vec![5]]);
    }
}
