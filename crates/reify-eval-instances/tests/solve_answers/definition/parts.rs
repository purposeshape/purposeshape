//! Specification 1, "Link" and "Part": the present unknowns of one group fall
//! into parts, two unknowns sharing a part when a chain of links joins them.

use super::Unknown;

/// Specification 1, "Part": "Two unknowns are in the same part if a link can
/// be affected by both, directly or through a chain of links." Each element
/// of `links` lists the unknowns that can affect one link that is present
/// (1, "Link": "A link that is absent is no link"). An unknown that affects
/// no link is a part of its own. The parts come in order of their first
/// unknown, each part's unknowns in ascending order.
pub fn parts(unknowns: usize, links: &[Vec<Unknown>]) -> Vec<Vec<Unknown>> {
    let neighbours = neighbours(unknowns, links);
    let mut placed = vec![false; unknowns];
    let mut parts = Vec::new();
    for first in 0..unknowns {
        if !placed[first] {
            parts.push(part_reached_from(first, &neighbours, &mut placed));
        }
    }
    parts
}

/// For each unknown, the unknowns that share a link with it. Joining each
/// unknown of a link to the next is enough: a chain reaches them all.
fn neighbours(unknowns: usize, links: &[Vec<Unknown>]) -> Vec<Vec<Unknown>> {
    let mut neighbours = vec![Vec::new(); unknowns];
    for pair in links.iter().flat_map(|link| link.windows(2)) {
        neighbours[pair[0]].push(pair[1]);
        neighbours[pair[1]].push(pair[0]);
    }
    neighbours
}

/// Every unknown a chain of links reaches from `first`, in ascending order,
/// each marked in `placed`.
fn part_reached_from(
    first: Unknown,
    neighbours: &[Vec<Unknown>],
    placed: &mut [bool],
) -> Vec<Unknown> {
    let mut part = Vec::new();
    let mut to_visit = vec![first];
    placed[first] = true;
    while let Some(unknown) = to_visit.pop() {
        part.push(unknown);
        for &next in &neighbours[unknown] {
            if !placed[next] {
                placed[next] = true;
                to_visit.push(next);
            }
        }
    }
    part.sort_unstable();
    part
}

#[cfg(test)]
mod tests {
    use super::parts;

    #[test]
    fn an_unknown_that_affects_no_link_is_a_part_of_its_own() {
        assert_eq!(parts(3, &[]), vec![vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn a_chain_of_links_joins_unknowns_no_single_link_holds() {
        let links = vec![vec![0, 1], vec![1, 2], vec![3]];
        assert_eq!(parts(5, &links), vec![vec![0, 1, 2], vec![3], vec![4]]);
    }

    #[test]
    fn parts_come_in_order_of_their_first_unknown() {
        let links = vec![vec![3, 1], vec![2, 0]];
        assert_eq!(parts(4, &links), vec![vec![0, 2], vec![1, 3]]);
    }

    /// 2.6, "A term of an objective ties only the unknowns that can affect
    /// that term": in `minimize rail + post` each term is its own link.
    #[test]
    fn rail_plus_post_is_two_parts_and_rail_times_post_is_one() {
        assert_eq!(parts(2, &[vec![0], vec![1]]), vec![vec![0], vec![1]]);
        assert_eq!(parts(2, &[vec![0, 1]]), vec![vec![0, 1]]);
    }
}
