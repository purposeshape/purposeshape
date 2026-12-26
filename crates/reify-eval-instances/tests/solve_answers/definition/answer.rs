//! Specification 2.3, "The answer for a part": 2.1 and the three steps of 2.2
//! put together, judged unknown by unknown.

use super::closeness::closest;
use super::default::{default, separated};
use super::fits::shows;
use super::ranks::{CannotCompare, Ranked, Stopped, by_ranks};
use super::{
    Answer, Candidate, Chosen, Nothing, PartAnswer, PartProblem, Shows, Sort, TermShown, Trial,
    Tries, Unknown,
};

/// 2.3: "Let the best candidates of a part be the fitting candidates that no
/// fitting candidate is better than." `candidates` holds every combination
/// of the part's listed values with what its trial showed. In order:
///
/// - a trial that blocks: the failure "blocked" (2.1, "Where a constraint
///   that counts answers a failure ...");
/// - a trial that shows nothing: unsettled (Part 3, C4: "Unless it can
///   settle its own answer without that candidate, it answers 'none found'
///   too, or the same failure"; this writing never settles it without);
/// - no candidate fits: "No value fits" for every unknown;
/// - otherwise the best candidates by the `==` comparison and the ranks
///   (2.2, "First" and "Second"), then the default (2.2, "Third").
pub fn answer(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    tries: &mut dyn Tries,
) -> PartAnswer {
    let shown: Vec<Shows> = candidates
        .iter()
        .map(|(_, trial)| shows(&trial.verdicts))
        .collect();
    if shown.contains(&Shows::Blocks) {
        return PartAnswer::Blocked;
    }
    if let Some(nothing) = nothing_shown(&shown) {
        return PartAnswer::Unsettled(nothing);
    }
    let fitting: Vec<usize> = (0..candidates.len())
        .filter(|&c| shown[c] == Shows::Fits)
        .collect();
    if fitting.is_empty() {
        return PartAnswer::Answers(vec![Answer::NoValueFits; problem.unknowns.len()]);
    }
    let ranked = compared(problem, candidates, fitting);
    match ranked.stopped {
        Some(stopped) => PartAnswer::Answers(where_a_rank_stopped(
            problem,
            candidates,
            &ranked.left,
            stopped,
        )),
        None => by_the_default(problem, candidates, &ranked.left, tries)
            .unwrap_or_else(|failure| failure),
    }
}

/// A failure met inside is the stronger answer one level up (C4).
fn nothing_shown(shown: &[Shows]) -> Option<Nothing> {
    [Nothing::Failure, Nothing::NoneFound]
        .into_iter()
        .find(|&nothing| shown.contains(&Shows::Nothing(nothing)))
}

/// 2.2, "Each chooses only among the candidates that the ones before it
/// leave equally good": the `==` comparison, then the ranks.
fn compared(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    fitting: Vec<usize>,
) -> Ranked {
    let misses: Vec<&[f64]> = fitting
        .iter()
        .map(|&c| candidates[c].1.misses.as_slice())
        .collect();
    let closest: Vec<usize> = closest(&misses).into_iter().map(|i| fitting[i]).collect();
    let terms: Vec<&[TermShown]> = candidates
        .iter()
        .map(|(_, trial)| trial.terms.as_slice())
        .collect();
    by_ranks(&problem.terms, &terms, closest)
}

/// 2.2, "A rank that cannot compare": "an unknown that has one value among
/// the candidates left is decided, and every other unknown of the part has
/// no value, with a reason that names the objectives".
fn where_a_rank_stopped(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    stopped: Stopped,
) -> Vec<Answer> {
    let Stopped { rank, why } = stopped;
    let reason = match why {
        CannotCompare::Conflict => Answer::ObjectivesConflict { rank },
        CannotCompare::Undetermined => Answer::ObjectiveUndetermined { rank },
    };
    (0..problem.unknowns.len())
        .map(|u| match values_among(candidates, left, u)[..] {
            [value] => Answer::Decided(Chosen::Listed(value)),
            _ => reason.clone(),
        })
        .collect()
}

/// 2.3, "Decided": "an unknown that has the same value in every best
/// candidate has that value"; 2.3, "Not unique", judged unknown by unknown.
/// The unknowns the first two steps leave open go to the default (2.2,
/// "Third"), unless the default never chooses one of them; then each open
/// unknown is not unique (2.2, PROPOSED: "where such an unknown is not
/// unique, an unknown tied to it is not unique either"). Two or more open
/// real unknowns are the rooms the plan has not built (2.2, "Until the
/// search for it is built such a part answers the failure 'not built
/// yet'").
fn by_the_default(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    tries: &mut dyn Tries,
) -> Result<PartAnswer, PartAnswer> {
    let values: Vec<Vec<usize>> = (0..problem.unknowns.len())
        .map(|u| values_among(candidates, left, u))
        .collect();
    let mut answers: Vec<Answer> = values.iter().map(|v| decided_or_not_unique(v)).collect();
    let open: Vec<Unknown> = (0..values.len()).filter(|&u| values[u].len() > 1).collect();
    for &u in &open {
        if never_by_the_default(problem, candidates, left, u)? {
            return Ok(PartAnswer::Answers(answers));
        }
    }
    match open[..] {
        [] => {}
        [u] => answers[u] = default(problem, candidates, left, u, tries)?,
        _ => return Ok(PartAnswer::SeveralTiedRealUnknowns),
    }
    Ok(PartAnswer::Answers(answers))
}

/// 2.2, "Third": the default never chooses an integer, boolean or
/// enumeration unknown ("The default never ranks two candidates that differ
/// in" one), a real unknown "that an objective reads directly", nor one
/// "that the `==` comparison leaves with two or more separate values".
fn never_by_the_default(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    u: Unknown,
) -> Result<bool, PartAnswer> {
    let discrete = problem.unknowns[u].sort == Sort::Discrete;
    let read_directly = problem
        .terms
        .iter()
        .any(|term| term.read_directly_by.contains(&u));
    Ok(discrete || read_directly || separated(problem, candidates, left, u)?)
}

fn decided_or_not_unique(values: &[usize]) -> Answer {
    match values {
        [value] => Answer::Decided(Chosen::Listed(*value)),
        _ => Answer::NotUnique(values.iter().copied().map(Chosen::Listed).collect()),
    }
}

/// The positions `unknown` takes among the candidates `left`, ascending.
fn values_among(candidates: &[(Candidate, Trial)], left: &[usize], unknown: Unknown) -> Vec<usize> {
    let mut values: Vec<usize> = left.iter().map(|&c| candidates[c].0[unknown]).collect();
    values.sort_unstable();
    values.dedup();
    values
}

#[cfg(test)]
mod tests {
    use super::super::model::{Model, discrete, holds, real, steps, term};
    use super::super::parts::parts;
    use super::super::{Answer, Cause, CauseAt, Chosen, Nothing, PartAnswer, Sense};
    use super::super::{TermShown, Verdict};
    use super::answer;

    const MICROMETRE: f64 = 1e-3;

    fn answer_of(mut model: Model) -> PartAnswer {
        let (problem, candidates) = (model.problem(), model.candidates());
        answer(&problem, &candidates, &mut model)
    }

    fn answers(answers: Vec<Answer>) -> PartAnswer {
        PartAnswer::Answers(answers)
    }

    fn listed(position: usize) -> Answer {
        Answer::Decided(Chosen::Listed(position))
    }

    fn not_unique(positions: &[usize]) -> Answer {
        Answer::NotUnique(positions.iter().copied().map(Chosen::Listed).collect())
    }

    fn value(at: impl Fn(&[f64]) -> f64 + 'static) -> impl Fn(&[f64]) -> TermShown {
        move |v| TermShown::Value(at(v))
    }

    fn between(low: f64, high: f64) -> impl Fn(&[f64]) -> bool {
        move |v: &[f64]| v[0] >= low && v[0] <= high
    }

    /// The first shape the check exists for.
    #[test]
    fn two_unknowns_fitting_only_as_0_1_and_1_0_are_each_not_unique() {
        let model = Model::new(vec![discrete(&[0.0, 1.0]), discrete(&[0.0, 1.0])])
            .constraint(|v| v[0] + v[1] == 1.0);
        let expected = answers(vec![not_unique(&[0, 1]), not_unique(&[0, 1])]);
        assert_eq!(answer_of(model), expected);
    }

    #[test]
    fn two_reals_an_objective_reads_and_leaves_tied_are_each_not_unique() {
        let model = Model::new(vec![
            real(&[0.0, 1.0], MICROMETRE),
            real(&[0.0, 1.0], MICROMETRE),
        ])
        .constraint(|v| v[0] + v[1] == 1.0)
        .term(term(&[], Sense::Minimize, &[0, 1]), value(|v| v[0] + v[1]));
        let expected = answers(vec![not_unique(&[0, 1]), not_unique(&[0, 1])]);
        assert_eq!(answer_of(model), expected);
    }

    /// The second shape: an earlier rank leaves `a` one value, then a rank
    /// of a `minimize` beside a `maximize` cannot compare.
    #[test]
    fn a_rank_that_cannot_compare_leaves_what_an_earlier_rank_decided() {
        let model = Model::new(vec![discrete(&[1.0, 2.0]), discrete(&[1.0, 2.0, 3.0])])
            .term(term(&[], Sense::Minimize, &[0]), value(|v| v[0]))
            .term(term(&["p"], Sense::Minimize, &[1]), value(|v| v[1]))
            .term(term(&["p"], Sense::Maximize, &[1]), value(|v| v[1]));
        let expected = answers(vec![listed(0), Answer::ObjectivesConflict { rank: 1 }]);
        assert_eq!(answer_of(model), expected);
    }

    /// `minimize len * rate` with `rate` missing, after an objective that
    /// settled `len`.
    #[test]
    fn an_objective_undetermined_takes_only_what_is_still_open() {
        let gap = TermShown::Undetermined {
            part_can_affect: false,
        };
        let model = Model::new(vec![discrete(&[10.0, 100.0]), discrete(&[1.0, 2.0])])
            .term(term(&[], Sense::Maximize, &[0]), value(|v| v[0]))
            .term(term(&["beam"], Sense::Minimize, &[0]), move |_| gap);
        let expected = answers(vec![listed(1), Answer::ObjectiveUndetermined { rank: 1 }]);
        assert_eq!(answer_of(model), expected);
    }

    /// The third shape, on the model of "Exact": `maximize y` under
    /// `y <= 50mm + (len - 10mm) / 10^10`, before the beam's `minimize len`.
    #[test]
    fn an_earlier_sum_one_part_in_ten_billion_better_decides_alone() {
        let model = Model::new(vec![
            real(&[10.0, 100.0], MICROMETRE),
            real(&[50.0, 50.0 * (1.0 + 1e-10)], MICROMETRE),
        ])
        .constraint(|v| v[1] <= 50.0 + (v[0] - 10.0) * 1e-10)
        .term(term(&[], Sense::Maximize, &[1]), value(|v| v[1]))
        .term(term(&["a"], Sense::Minimize, &[0]), value(|v| v[0]));
        assert_eq!(answer_of(model), answers(vec![listed(1), listed(1)]));
    }

    /// 2026-12-09: an integer from 1 to 4 with nothing to choose by.
    #[test]
    fn an_integer_with_nothing_to_choose_by_is_not_unique() {
        let model = Model::new(vec![discrete(&[1.0, 2.0, 3.0, 4.0])]);
        assert_eq!(answer_of(model), answers(vec![not_unique(&[0, 1, 2, 3])]));
    }

    /// "Yes: wall is 2 mm": one unknown the same in every best candidate.
    #[test]
    fn an_unknown_the_same_in_every_best_candidate_is_decided() {
        let model = Model::new(vec![discrete(&[1.0, 2.0, 3.0]), discrete(&[0.0, 1.0])])
            .constraint(|v| v[0] == 2.0);
        assert_eq!(
            answer_of(model),
            answers(vec![listed(1), not_unique(&[0, 1])])
        );
    }

    /// 2.6, `minimize rail + post` with `rail` having no value that fits:
    /// two parts, and `post` is still minimised.
    #[test]
    fn rail_with_no_value_leaves_post_minimised() {
        assert_eq!(parts(2, &[vec![0], vec![1]]), vec![vec![0], vec![1]]);
        let rail = Model::new(vec![discrete(&[1.0, 2.0, 3.0])])
            .constraint(|v| v[0] > 5.0)
            .term(term(&[], Sense::Minimize, &[0]), value(|v| v[0]));
        let post = Model::new(vec![discrete(&[2.0, 3.0, 4.0])])
            .term(term(&[], Sense::Minimize, &[0]), value(|v| v[0]));
        assert_eq!(answer_of(rail), answers(vec![Answer::NoValueFits]));
        assert_eq!(answer_of(post), answers(vec![listed(0)]));
    }

    /// "All four stand", point 3: `n` from 2 to 4, `n * pitch <= 120mm`,
    /// `pitch >= 10mm`: `n` is not unique, and so is `pitch`.
    #[test]
    fn an_unknown_tied_to_an_integer_left_open_is_not_unique() {
        let model = Model::new(vec![
            discrete(&[2.0, 3.0, 4.0]),
            real(&steps(0.0, 70.0, 10.0), MICROMETRE),
        ])
        .constraint(|v| v[0] * v[1] <= 120.0 && v[1] >= 10.0);
        let expected = answers(vec![
            not_unique(&[0, 1, 2]),
            not_unique(&[1, 2, 3, 4, 5, 6]),
        ]);
        assert_eq!(answer_of(model), expected);
    }

    /// The `Bracket` with `load` missing (2026-12-08, "Decide from the
    /// rest"): 7.5 mm; with `t == 5mm`, 5 mm; with `minimize t`, 3 mm.
    #[test]
    fn a_constraint_left_out_leaves_the_rest_to_decide() {
        let load_missing = |_: &[f64]| {
            Verdict::Undetermined(vec![Cause {
                at: CauseAt::Place,
                part_can_affect: false,
            }])
        };
        let bracket = || {
            Model::new(vec![real(&steps(2.0, 14.0, 1.0), MICROMETRE)])
                .constraint(between(3.0, 12.0))
                .verdict(load_missing)
        };
        let PartAnswer::Answers(alone) = answer_of(bracket()) else {
            panic!("the bracket alone has an answer");
        };
        let [Answer::Decided(Chosen::Between(t))] = alone[..] else {
            panic!("{alone:?}");
        };
        assert!((t - 7.5).abs() <= MICROMETRE, "{t}");
        let pinned = bracket().equality(|v| v[0] - 5.0, MICROMETRE);
        assert_eq!(answer_of(pinned), answers(vec![listed(3)]));
        let minimised = bracket().term(term(&[], Sense::Minimize, &[0]), value(|v| v[0]));
        assert_eq!(answer_of(minimised), answers(vec![listed(1)]));
    }

    /// "Change to: remove it": `side * side == 1` with a plain `auto`.
    #[test]
    fn two_roots_of_an_equality_are_not_unique() {
        let model = Model::new(vec![real(&steps(-2.0, 2.0, 0.5), MICROMETRE)])
            .equality(|v| v[0] * v[0] - 1.0, MICROMETRE);
        assert_eq!(answer_of(model), answers(vec![not_unique(&[2, 6])]));
    }

    /// "Only what no objective reads": two equal minima at 2 and 8 with
    /// bounds 0 to 11.
    #[test]
    fn an_objective_that_reads_an_unknown_and_leaves_it_tied_is_not_unique() {
        let model = Model::new(vec![real(&steps(0.0, 11.0, 1.0), MICROMETRE)]).term(
            term(&[], Sense::Minimize, &[0]),
            value(|v| (v[0] - 2.0).powi(2) * (v[0] - 8.0).powi(2)),
        );
        assert_eq!(answer_of(model), answers(vec![not_unique(&[2, 8])]));
    }

    /// "Rooms, confirmed when built": two unknowns above 0 with a sum below
    /// 100 mm.
    #[test]
    fn two_real_unknowns_left_to_the_default_are_not_built_yet() {
        let model = Model::new(vec![
            real(&steps(0.0, 100.0, 25.0), MICROMETRE),
            real(&steps(0.0, 100.0, 25.0), MICROMETRE),
        ])
        .constraint(|v| v[0] > 0.0 && v[1] > 0.0 && v[0] + v[1] < 100.0);
        assert_eq!(answer_of(model), PartAnswer::SeveralTiedRealUnknowns);
    }

    #[test]
    fn a_trial_that_blocks_blocks_the_part() {
        let model = Model::new(vec![discrete(&[1.0, 2.0])]).verdict(|v| {
            if v[0] == 2.0 {
                Verdict::Failed(vec![])
            } else {
                Verdict::Violated
            }
        });
        assert_eq!(answer_of(model), PartAnswer::Blocked);
    }

    /// Part 3, C4: a candidate whose trial shows nothing is not counted as
    /// not fitting, even beside one that fits.
    #[test]
    fn a_trial_that_shows_nothing_leaves_the_part_unsettled() {
        let model = Model::new(vec![discrete(&[1.0, 2.0])]).verdict(|v| {
            let inner = Cause {
                at: CauseAt::InnerNoneFound,
                part_can_affect: true,
            };
            if v[0] == 2.0 {
                Verdict::Undetermined(vec![inner])
            } else {
                holds(true)
            }
        });
        assert_eq!(answer_of(model), PartAnswer::Unsettled(Nothing::NoneFound));
    }
}
