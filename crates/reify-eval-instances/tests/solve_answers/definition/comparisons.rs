//! Specification 2.2, the first two of its three comparisons together: "Each
//! chooses only among the candidates that the ones before it leave equally
//! good."

use super::closeness::closest;
use super::ranks::{Ranked, by_ranks};
use super::{PartProblem, TermShown, Trial};

/// The `==` comparison (2.2, "First") among the candidates `among`, then the
/// ranks (2.2, "Second") among those it leaves. `trials[c]` is what
/// candidate `c`'s trial showed.
pub fn first_two(problem: &PartProblem, trials: &[&Trial], among: &[usize]) -> Ranked {
    let misses: Vec<&[f64]> = among.iter().map(|&c| trials[c].misses.as_slice()).collect();
    let closest: Vec<usize> = closest(&misses).into_iter().map(|i| among[i]).collect();
    let terms: Vec<&[TermShown]> = trials.iter().map(|trial| trial.terms.as_slice()).collect();
    by_ranks(&problem.terms, &terms, closest)
}

/// Whether each of `tried`, put beside the candidates `left` that the first
/// two comparisons left, is among those the two comparisons leave again.
pub fn as_good(problem: &PartProblem, left: &[&Trial], tried: &[Trial]) -> bool {
    let trials: Vec<&Trial> = left.iter().copied().chain(tried).collect();
    let all: Vec<usize> = (0..trials.len()).collect();
    let ranked = first_two(problem, &trials, &all);
    ranked.stopped.is_none() && (left.len()..trials.len()).all(|t| ranked.left.contains(&t))
}

#[cfg(test)]
mod tests {
    use super::super::model::term;
    use super::super::{PartProblem, Sense, TermShown, Trial};
    use super::{as_good, first_two};

    fn problem() -> PartProblem {
        PartProblem {
            unknowns: vec![],
            equalities: vec![],
            terms: vec![term(&[], Sense::Minimize, &[])],
        }
    }

    fn trial(misses: &[f64], term: f64) -> Trial {
        Trial {
            verdicts: vec![],
            misses: misses.to_vec(),
            terms: vec![TermShown::Value(term)],
        }
    }

    #[test]
    fn the_equality_comparison_comes_before_the_ranks() {
        let trials = [trial(&[0.5], 1.0), trial(&[0.0], 9.0), trial(&[0.0], 5.0)];
        let trials: Vec<&Trial> = trials.iter().collect();
        assert_eq!(first_two(&problem(), &trials, &[0, 1, 2]).left, vec![2]);
        assert_eq!(first_two(&problem(), &trials, &[0, 1]).left, vec![1]);
    }

    #[test]
    fn a_tried_value_is_as_good_only_if_both_comparisons_keep_it() {
        let left = [trial(&[0.0], 2.0), trial(&[0.0], 2.0)];
        let left: Vec<&Trial> = left.iter().collect();
        assert!(as_good(&problem(), &left, &[trial(&[0.0], 2.0)]));
        assert!(as_good(&problem(), &left, &[trial(&[0.0], 1.0)]));
        assert!(!as_good(&problem(), &left, &[trial(&[0.5], 2.0)]));
        assert!(!as_good(&problem(), &left, &[trial(&[0.0], 3.0)]));
        let one_worse = [trial(&[0.0], 2.0), trial(&[0.0], 3.0)];
        assert!(!as_good(&problem(), &left, &one_worse));
    }
}
