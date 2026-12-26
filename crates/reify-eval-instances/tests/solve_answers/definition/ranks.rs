//! Specification 2.2, "Second, the written objectives, rank by rank": which
//! of the candidates the `==` comparison left the objectives leave.

use super::{Sense, Term, TermShown};

/// Why a rank could not compare (2.2, "A rank that cannot compare").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CannotCompare {
    /// "No candidate left is best for all its sums": "objectives conflict".
    Conflict,
    /// "One of its terms cannot be evaluated under the candidates left, for
    /// a cause no unknown of the part can affect": "objective undetermined".
    Undetermined,
}

/// A rank that could not compare: its number, counted from 0, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped {
    pub rank: usize,
    pub why: CannotCompare,
}

/// What the ranks leave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    /// The candidates left: where a rank could not compare, the ones that
    /// rank was handed.
    pub left: Vec<usize>,
    pub stopped: Option<Stopped>,
}

/// 2.2, "Rank" (PROPOSED): "a term's rank is the number of writers, of terms
/// the part uses, that its own writer is inside"; 2.2, "Before": one
/// writer is inside another when the other's steps are a proper prefix of
/// its own.
pub fn rank(terms: &[Term], term: usize) -> usize {
    let own = &terms[term].writer;
    let mut outer: Vec<&Vec<String>> = terms
        .iter()
        .map(|other| &other.writer)
        .filter(|writer| writer.len() < own.len() && own.starts_with(writer))
        .collect();
    outer.sort();
    outer.dedup();
    outer.len()
}

/// 2.2, "Between ranks": "the earlier rank chooses first, and a later rank
/// chooses only among candidates with the same value of every earlier
/// sum". 2.2, "A rank that cannot compare", PROPOSED: "later ranks and the
/// default are not used for that part". `shown[c]` is candidate `c`'s term
/// values, in the order of `terms`; `left` the candidates to choose among.
pub fn by_ranks(terms: &[Term], shown: &[&[TermShown]], left: Vec<usize>) -> Ranked {
    let ranks = (0..terms.len()).map(|term| rank(terms, term)).max();
    let mut left = left;
    for rank_number in ranks.map_or(0..0, |last| 0..last + 1) {
        let in_rank: Vec<usize> = (0..terms.len())
            .filter(|&term| rank(terms, term) == rank_number)
            .collect();
        match within_rank(terms, &in_rank, shown, &left) {
            Ok(best) => left = best,
            Err(why) => {
                let stopped = Stopped {
                    rank: rank_number,
                    why,
                };
                return Ranked {
                    left,
                    stopped: Some(stopped),
                };
            }
        }
    }
    Ranked {
        left,
        stopped: None,
    }
}

/// 2.2, "Within a rank": "terms of one sense and one dimension are added
/// into one sum", and "a rank that holds several sums ... leaves the
/// candidates that are best for every sum at once". A term undetermined for
/// a cause no unknown of the part can affect, under any candidate left,
/// stops the rank before its sums are compared.
fn within_rank(
    terms: &[Term],
    in_rank: &[usize],
    shown: &[&[TermShown]],
    left: &[usize],
) -> Result<Vec<usize>, CannotCompare> {
    let unreachable_gap = |c: &usize| {
        in_rank.iter().any(|&term| {
            shown[*c][term]
                == TermShown::Undetermined {
                    part_can_affect: false,
                }
        })
    };
    if left.iter().any(unreachable_gap) {
        return Err(CannotCompare::Undetermined);
    }
    let sums = sums(terms, in_rank);
    let best: Vec<usize> = left
        .iter()
        .copied()
        .filter(|&c| sums.iter().all(|sum| sum.is_best(c, shown, left)))
        .collect();
    if best.is_empty() {
        Err(CannotCompare::Conflict)
    } else {
        Ok(best)
    }
}

/// One sum of a rank: its sense and its terms, in the order of the part's
/// terms.
struct Sum {
    sense: Sense,
    terms: Vec<usize>,
}

/// A sum's value under one candidate. 2.2, PROPOSED: a term "that cannot be
/// evaluated under some candidates only, for a cause the part's unknowns can
/// affect, turns no candidate down, and such a candidate is never better
/// than one under which the term has a value".
#[derive(Debug, Clone, Copy, PartialEq)]
enum SumShown {
    Value(f64),
    NoValue,
}

/// The rank's terms grouped by sense and dimension, each group in order of
/// its first term.
fn sums(terms: &[Term], in_rank: &[usize]) -> Vec<Sum> {
    let mut sums: Vec<Sum> = Vec::new();
    for &term in in_rank {
        let same = |sum: &&mut Sum| {
            let first = &terms[sum.terms[0]];
            first.sense == terms[term].sense && first.dimension == terms[term].dimension
        };
        match sums.iter_mut().find(same) {
            Some(sum) => sum.terms.push(term),
            None => sums.push(Sum {
                sense: terms[term].sense,
                terms: vec![term],
            }),
        }
    }
    sums
}

impl Sum {
    /// The sum under candidate `c`, its terms added in order; an absent term
    /// adds nothing.
    fn under(&self, c: usize, shown: &[&[TermShown]]) -> SumShown {
        let mut total = 0.0;
        for &term in &self.terms {
            match shown[c][term] {
                TermShown::Value(value) => total += value,
                TermShown::Absent => {}
                TermShown::Undetermined { .. } => return SumShown::NoValue,
            }
        }
        SumShown::Value(total)
    }

    /// Whether `a` is better than `b` under this sum, exactly (2.2, "Between
    /// ranks", ruled "Exact").
    fn better(&self, a: SumShown, b: SumShown) -> bool {
        match (a, b) {
            (SumShown::Value(a), SumShown::Value(b)) => match self.sense {
                Sense::Minimize => a < b,
                Sense::Maximize => a > b,
            },
            (SumShown::Value(_), SumShown::NoValue) => true,
            (SumShown::NoValue, _) => false,
        }
    }

    /// Whether no candidate of `left` is better than `c` under this sum.
    fn is_best(&self, c: usize, shown: &[&[TermShown]], left: &[usize]) -> bool {
        let own = self.under(c, shown);
        !left
            .iter()
            .any(|&other| self.better(self.under(other, shown), own))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Sense, Term, TermShown};
    use super::{CannotCompare, Ranked, Stopped, by_ranks, rank};

    fn term(writer: &[&str], sense: Sense, dimension: &str) -> Term {
        Term {
            writer: writer.iter().map(|step| step.to_string()).collect(),
            sense,
            dimension: dimension.to_string(),
            read_directly_by: vec![],
        }
    }

    fn values(rows: &[&[f64]]) -> Vec<Vec<TermShown>> {
        rows.iter()
            .map(|row| row.iter().map(|&v| TermShown::Value(v)).collect())
            .collect()
    }

    fn choose(terms: &[Term], shown: &[Vec<TermShown>]) -> Ranked {
        let shown: Vec<&[TermShown]> = shown.iter().map(Vec::as_slice).collect();
        by_ranks(terms, &shown, (0..shown.len()).collect())
    }

    fn left(left: Vec<usize>) -> Ranked {
        Ranked {
            left,
            stopped: None,
        }
    }

    /// Point 15: with `A` beside `B` that holds `B'`, `A` ranks with `B`.
    #[test]
    fn rank_counts_the_writers_of_used_terms_a_writer_is_inside() {
        let terms = vec![
            term(&["a"], Sense::Minimize, "m"),
            term(&["b"], Sense::Minimize, "m"),
            term(&["b", "inner"], Sense::Minimize, "m"),
            term(&[], Sense::Minimize, "m"),
        ];
        let ranks: Vec<usize> = (0..terms.len()).map(|t| rank(&terms, t)).collect();
        assert_eq!(ranks, vec![1, 1, 2, 0]);
    }

    /// Entry `pass-through-wrapper-adds-no-rank`.
    #[test]
    fn a_wrapper_that_writes_no_objective_adds_no_rank() {
        let terms = vec![
            term(&["wrap", "a"], Sense::Minimize, "kg"),
            term(&["b"], Sense::Minimize, "kg"),
        ];
        assert_eq!((rank(&terms, 0), rank(&terms, 1)), (0, 0));
    }

    #[test]
    fn terms_of_one_sense_and_dimension_in_one_rank_are_added() {
        let terms = vec![
            term(&["a"], Sense::Minimize, "kg"),
            term(&["b"], Sense::Minimize, "kg"),
        ];
        let shown = values(&[&[9.0, 5.0], &[5.0, 10.0], &[8.0, 6.0]]);
        assert_eq!(choose(&terms, &shown), left(vec![0, 2]));
    }

    /// Entry `two-parts-of-opposite-sense-in-one-rank`, without `Asm`'s own
    /// objective.
    #[test]
    fn opposite_senses_with_no_candidate_best_for_both_conflict() {
        let terms = vec![
            term(&["beam"], Sense::Minimize, "m"),
            term(&["peg"], Sense::Maximize, "m"),
        ];
        let shown = values(&[&[10.0, 10.0], &[50.0, 50.0]]);
        let stopped = Stopped {
            rank: 0,
            why: CannotCompare::Conflict,
        };
        assert_eq!(choose(&terms, &shown).stopped, Some(stopped));
    }

    #[test]
    fn opposite_senses_leave_what_is_best_for_both() {
        let terms = vec![
            term(&[], Sense::Minimize, "m"),
            term(&[], Sense::Maximize, "m"),
        ];
        let shown = values(&[&[1.0, 5.0], &[1.0, 3.0], &[2.0, 5.0]]);
        assert_eq!(choose(&terms, &shown), left(vec![0]));
    }

    /// 2026-12-13, "User before used": `y` = 50 mm, then `len` = 50 mm.
    #[test]
    fn the_earlier_rank_chooses_first() {
        let terms = vec![
            term(&["a"], Sense::Minimize, "m"),
            term(&[], Sense::Maximize, "m"),
        ];
        let shown = values(&[&[40.0, 40.0], &[50.0, 50.0], &[60.0, 50.0]]);
        assert_eq!(choose(&terms, &shown), left(vec![1]));
    }

    /// 2026-12-15, "Exact": sums that differ by one part in 10^10 are not
    /// equally good, so the later rank is not consulted between them.
    #[test]
    fn sums_differing_by_one_part_in_ten_billion_are_not_equal() {
        let terms = vec![
            term(&[], Sense::Maximize, "m"),
            term(&["beam"], Sense::Minimize, "m"),
        ];
        let shown = values(&[&[0.05, 0.01], &[0.05 * (1.0 + 1e-10), 0.1]]);
        assert_eq!(choose(&terms, &shown), left(vec![1]));
    }

    /// `minimize len * rate` with `rate` missing, after a rank that settled
    /// `len`.
    #[test]
    fn a_term_with_no_value_for_a_cause_the_part_cannot_reach_stops_its_rank() {
        let terms = vec![
            term(&[], Sense::Maximize, "m"),
            term(&["beam"], Sense::Minimize, "m"),
        ];
        let gap = TermShown::Undetermined {
            part_can_affect: false,
        };
        let shown = vec![
            vec![TermShown::Value(100.0), gap],
            vec![TermShown::Value(90.0), gap],
        ];
        let stopped = Stopped {
            rank: 1,
            why: CannotCompare::Undetermined,
        };
        let ranked = Ranked {
            left: vec![0],
            stopped: Some(stopped),
        };
        assert_eq!(choose(&terms, &shown), ranked);
    }

    #[test]
    fn a_term_with_no_value_the_part_can_reach_is_never_better() {
        let terms = vec![term(&[], Sense::Minimize, "m")];
        let gap = TermShown::Undetermined {
            part_can_affect: true,
        };
        let shown = vec![vec![gap], vec![TermShown::Value(7.0)], vec![gap]];
        assert_eq!(choose(&terms, &shown), left(vec![1]));
        let all_gaps = vec![vec![gap], vec![gap]];
        assert_eq!(choose(&terms, &all_gaps), left(vec![0, 1]));
    }

    #[test]
    fn an_absent_term_adds_nothing_to_its_sum() {
        let terms = vec![
            term(&[], Sense::Minimize, "m"),
            term(&[], Sense::Minimize, "m"),
        ];
        let shown = vec![
            vec![TermShown::Value(3.0), TermShown::Absent],
            vec![TermShown::Value(1.0), TermShown::Value(1.0)],
        ];
        assert_eq!(choose(&terms, &shown), left(vec![1]));
    }

    #[test]
    fn with_no_terms_every_candidate_is_left() {
        assert_eq!(choose(&[], &[vec![], vec![]]), left(vec![0, 1]));
    }
}
