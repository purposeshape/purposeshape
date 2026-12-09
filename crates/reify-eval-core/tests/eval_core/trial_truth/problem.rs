//! The sets of slots put on trial, the domain of a set, and the problems
//! over a domain.

use crate::sequences::design::Part;

/// One candidate: a part for each slot on trial, in order.
pub type Candidate = Vec<Part>;

/// Which sets of slots a line of a walk puts on trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetsOnTrial {
    /// Each slot alone.
    Singles,
    /// Each slot alone, then each pair.
    SinglesAndPairs,
}

impl SetsOnTrial {
    /// The sets of the slots at `slots`, indices in increasing order.
    pub fn of(self, slots: &[usize]) -> Vec<Vec<usize>> {
        let ones = slots.iter().map(|slot| vec![*slot]);
        let pairs = slots.iter().enumerate().flat_map(|(at, first)| {
            slots[at + 1..]
                .iter()
                .map(move |second| vec![*first, *second])
        });
        match self {
            SetsOnTrial::Singles => ones.collect(),
            SetsOnTrial::SinglesAndPairs => ones.chain(pairs).collect(),
        }
    }
}

/// The cross product of `outcomes`, each list the outcomes of one slot on
/// trial, the last slot varying fastest.
pub fn domain(outcomes: &[&[Part]]) -> Vec<Candidate> {
    outcomes.iter().fold(vec![Vec::new()], |candidates, parts| {
        candidates
            .iter()
            .flat_map(|candidate| {
                parts.iter().map(|part| {
                    let mut longer = candidate.clone();
                    longer.push(*part);
                    longer
                })
            })
            .collect()
    })
}

/// Which problems a domain gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problems {
    /// Each candidate as the only one: one trial on a cold store.
    Alone,
    /// The whole domain in order: each trial after the others warmed the
    /// store.
    InOrder,
    /// The whole domain, last first.
    Reversed,
    /// The whole domain with each candidate twice in a row: the second
    /// trial of each pair finds in the store what the first computed.
    Doubled,
}

impl Problems {
    pub const EVERY: [Problems; 4] = [
        Problems::Alone,
        Problems::InOrder,
        Problems::Reversed,
        Problems::Doubled,
    ];

    /// The problems over `domain`, each its candidates in order.
    pub fn of(self, domain: &[Candidate]) -> Vec<Vec<Candidate>> {
        match self {
            Problems::Alone => domain
                .iter()
                .map(|candidate| vec![candidate.clone()])
                .collect(),
            Problems::InOrder => vec![domain.to_vec()],
            Problems::Reversed => vec![domain.iter().rev().cloned().collect()],
            Problems::Doubled => {
                let twice = domain
                    .iter()
                    .flat_map(|candidate| [candidate.clone(), candidate.clone()]);
                vec![twice.collect()]
            }
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Problems::Alone => "one candidate alone",
            Problems::InOrder => "every candidate in order",
            Problems::Reversed => "every candidate, last first",
            Problems::Doubled => "every candidate in order, each twice in a row",
        }
    }
}

mod tests {
    use super::{Problems, SetsOnTrial, domain};
    use crate::sequences::design::Part;

    #[test]
    fn the_sets_on_trial_are_each_slot_alone_and_each_pair() {
        assert_eq!(
            SetsOnTrial::SinglesAndPairs.of(&[0, 1, 2]),
            [
                vec![0],
                vec![1],
                vec![2],
                vec![0, 1],
                vec![0, 2],
                vec![1, 2]
            ]
        );
        assert_eq!(SetsOnTrial::Singles.of(&[0, 2]), [vec![0], vec![2]]);
        assert_eq!(
            SetsOnTrial::SinglesAndPairs.of(&[1, 3]),
            [vec![1], vec![3], vec![1, 3]]
        );
    }

    #[test]
    fn the_domain_of_a_set_is_the_cross_product_of_its_slots_outcomes() {
        let a = [Part::Int(1), Part::Int(2)];
        let b = [Part::Int(3), Part::Flag(true), Part::Int(4)];
        let candidates = domain(&[&a, &b]);
        assert_eq!(candidates.len(), 6);
        let distinct = (0..6).all(|x| (0..x).all(|y| candidates[x] != candidates[y]));
        assert!(distinct, "{candidates:?}");
        assert_eq!(candidates[1], [Part::Int(1), Part::Flag(true)]);
        assert_eq!(domain(&[&a]), [vec![Part::Int(1)], vec![Part::Int(2)]]);
    }

    #[test]
    fn the_problems_of_a_domain_hold_its_candidates_alone_in_order_reversed_and_doubled() {
        let domain = [vec![Part::Int(1)], vec![Part::Int(2)]];
        let one = |value| vec![Part::Int(value)];
        assert_eq!(Problems::Alone.of(&domain), [vec![one(1)], vec![one(2)]]);
        assert_eq!(Problems::InOrder.of(&domain), [vec![one(1), one(2)]]);
        assert_eq!(Problems::Reversed.of(&domain), [vec![one(2), one(1)]]);
        assert_eq!(
            Problems::Doubled.of(&domain),
            [vec![one(1), one(1), one(2), one(2)]]
        );
    }
}
