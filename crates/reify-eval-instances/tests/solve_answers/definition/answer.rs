//! Specification 2.3, "The answer for a part": 2.1 and the three steps of 2.2
//! put together, judged unknown by unknown.

use super::comparisons::first_two;
use super::default::{default, separated, settled};
use super::fits::shows;
use super::ranks::{CannotCompare, Stopped};
use super::values::{decided_or_not_unique, distinct};
use super::{
    Answer, Candidate, Nothing, PartAnswer, PartProblem, Shows, Sort, Trial, Tries, Unknown,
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
    let trials: Vec<&Trial> = candidates.iter().map(|(_, trial)| trial).collect();
    let ranked = first_two(problem, &trials, &fitting);
    let values = |u: Unknown| values_among(problem, candidates, &ranked.left, u);
    match ranked.stopped {
        Some(stopped) => where_a_rank_stopped(problem, values, stopped),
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

/// 2.2, "A rank that cannot compare": "an unknown that has one value among
/// the candidates left is decided, and every other unknown of the part has
/// no value, with a reason that names the objectives".
fn where_a_rank_stopped(
    problem: &PartProblem,
    values: impl Fn(Unknown) -> Vec<usize>,
    stopped: Stopped,
) -> PartAnswer {
    let Stopped { rank, why } = stopped;
    let reason = match why {
        CannotCompare::Conflict => Answer::ObjectivesConflict { rank },
        CannotCompare::Undetermined => Answer::ObjectiveUndetermined { rank },
    };
    let answers = (0..problem.unknowns.len())
        .map(|u| {
            let values = values(u);
            if values.len() == 1 {
                decided_or_not_unique(&values)
            } else {
                reason.clone()
            }
        })
        .collect();
    PartAnswer::Answers(answers)
}

/// Where an unknown stands once the first two comparisons are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// One value, settled: by an `==` or an objective, or as a discrete
    /// unknown.
    Settled,
    /// A real unknown with one value that no comparison settled: the
    /// default's, by the stretch around its value.
    LoneForTheDefault,
    /// A real unknown with several values that the default may choose among.
    OpenForTheDefault,
    /// Several values that the default never chooses among.
    NeverByTheDefault,
}

/// 2.3, "Decided" and "Not unique", judged unknown by unknown, after the
/// default (2.2, "Third"). Every unknown is judged first, so the order of
/// the part's unknowns changes no answer (2.6, "reordering members changes
/// no answer"); a failure met in judging any of them is the part's answer.
/// Then:
///
/// - an unknown the default never chooses makes every unknown left several
///   values not unique (2.2, PROPOSED: "where such an unknown is not unique,
///   an unknown tied to it is not unique either"), and each unknown with one
///   value keeps it;
/// - otherwise one unknown for the default gets the default, and two or more
///   are the rooms the plan has not built (2.2, "Until the search for it is
///   built such a part answers the failure 'not built yet'").
fn by_the_default(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    tries: &mut dyn Tries,
) -> Result<PartAnswer, PartAnswer> {
    let unknowns = 0..problem.unknowns.len();
    let values: Vec<Vec<usize>> = unknowns
        .clone()
        .map(|u| values_among(problem, candidates, left, u))
        .collect();
    let judged: Vec<Result<Standing, PartAnswer>> = unknowns
        .map(|u| standing(problem, candidates, left, u, values[u].len()))
        .collect();
    let standings = strongest_failure_first(judged)?;
    let mut answers: Vec<Answer> = values.iter().map(|v| decided_or_not_unique(v)).collect();
    if standings.contains(&Standing::NeverByTheDefault) {
        return Ok(PartAnswer::Answers(answers));
    }
    let for_the_default: Vec<Unknown> = (0..standings.len())
        .filter(|&u| standings[u] != Standing::Settled)
        .collect();
    match for_the_default[..] {
        [] => {}
        [u] => answers[u] = default(problem, candidates, left, u, tries)?,
        _ => return Ok(PartAnswer::SeveralTiedRealUnknowns),
    }
    Ok(PartAnswer::Answers(answers))
}

/// 2.2, "Third": the default never chooses an integer, boolean or
/// enumeration unknown ("The default never ranks two candidates that differ
/// in" one), a real unknown "that an objective reads directly", nor one
/// "that the `==` comparison leaves with two or more separate values". A
/// real unknown left one value is settled only where an `==` or an objective
/// removed another value of it that fits ([`settled`]).
fn standing(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    u: Unknown,
    values: usize,
) -> Result<Standing, PartAnswer> {
    let discrete = problem.unknowns[u].sort == Sort::Discrete;
    let read_directly = problem
        .terms
        .iter()
        .any(|term| term.read_directly_by.contains(&u));
    let several = values > 1;
    Ok(match (several, discrete || read_directly) {
        (false, true) => Standing::Settled,
        (true, true) => Standing::NeverByTheDefault,
        (false, false) if settled(problem, candidates, left, u)? => Standing::Settled,
        (false, false) => Standing::LoneForTheDefault,
        (true, false) if separated(problem, candidates, left, u)? => Standing::NeverByTheDefault,
        (true, false) => Standing::OpenForTheDefault,
    })
}

/// The standings, or the strongest failure met in judging them: blocked,
/// then a failure inside, then "none found" inside.
fn strongest_failure_first(
    judged: Vec<Result<Standing, PartAnswer>>,
) -> Result<Vec<Standing>, PartAnswer> {
    let strength = |failure: &PartAnswer| match failure {
        PartAnswer::Blocked => 3,
        PartAnswer::Unsettled(Nothing::Failure) => 2,
        PartAnswer::Unsettled(Nothing::NoneFound) => 1,
        _ => 0,
    };
    let strongest = judged
        .iter()
        .filter_map(|standing| standing.as_ref().err())
        .max_by_key(|failure| strength(failure));
    match strongest {
        Some(failure) => Err(failure.clone()),
        None => Ok(judged.into_iter().flatten().collect()),
    }
}

/// The distinct values `unknown` takes among the candidates `left` (Part 3,
/// "Real values").
fn values_among(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    unknown: Unknown,
) -> Vec<usize> {
    let positions = left.iter().map(|&c| candidates[c].0[unknown]);
    distinct(&problem.unknowns[unknown], positions)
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

    /// Critic's A6, 2.6: "reordering members changes no answer". The same
    /// part with its two unknowns in either order.
    #[test]
    fn the_order_of_the_unknowns_changes_no_answer() {
        let in_order = |reverse: bool| {
            let mut unknowns = vec![real(&[-1.0, 0.0, 1.0], MICROMETRE), discrete(&[0.0, 1.0])];
            if reverse {
                unknowns.reverse();
            }
            let (x, n) = if reverse { (1, 0) } else { (0, 1) };
            Model::new(unknowns)
                .equality(move |v| v[x] * v[x] - 1.0, MICROMETRE)
                .verdict(move |v| {
                    if v[x] == 0.0 && v[n] == 0.0 {
                        Verdict::Undetermined(vec![Cause {
                            at: CauseAt::InnerNoneFound,
                            part_can_affect: true,
                        }])
                    } else {
                        Verdict::Satisfied
                    }
                })
        };
        let forward = answer_of(in_order(false));
        assert_eq!(forward, answer_of(in_order(true)));
        assert_eq!(forward, PartAnswer::Unsettled(Nothing::NoneFound));
    }

    /// Critic's A12: listed -1, 1, 5 with `0 <= x <= 4` gives the middle of
    /// the stretch, not the one listed value that fits.
    #[test]
    fn a_lone_fitting_real_value_goes_to_the_default() {
        let model =
            Model::new(vec![real(&[-1.0, 1.0, 5.0], MICROMETRE)]).constraint(between(0.0, 4.0));
        let PartAnswer::Answers(found) = answer_of(model) else {
            panic!("an answer");
        };
        let [Answer::Decided(Chosen::Between(x))] = found[..] else {
            panic!("{found:?}");
        };
        assert!((x - 2.0).abs() <= MICROMETRE, "{x}");
    }

    #[test]
    fn a_lone_real_value_beside_another_for_the_default_is_not_built_yet() {
        let model = Model::new(vec![
            real(&[0.0, 1.0], MICROMETRE),
            real(&[0.0, 1.0, 2.0, 3.0], MICROMETRE),
        ])
        .constraint(|v| v[0] == 0.0 && v[1] >= 1.0 && v[1] <= 2.0);
        assert_eq!(answer_of(model), PartAnswer::SeveralTiedRealUnknowns);
    }

    #[test]
    fn a_lone_real_value_beside_an_integer_left_open_keeps_its_value() {
        let model = Model::new(vec![
            real(&[-1.0, 1.0, 5.0], MICROMETRE),
            discrete(&[0.0, 1.0]),
        ])
        .constraint(between(0.0, 4.0));
        assert_eq!(
            answer_of(model),
            answers(vec![listed(1), not_unique(&[0, 1])])
        );
    }

    /// Critic's A3: a miss of one part in two million of its tolerance is a
    /// miss; the caller, not the definition, rounds what it cannot resolve.
    #[test]
    fn a_tiny_miss_still_loses_the_equality_comparison() {
        let model = Model::new(vec![discrete(&[0.0, 1.0])])
            .equality(|v| v[0] * 5e-10, MICROMETRE)
            .term(term(&[], Sense::Maximize, &[0]), value(|v| v[0]));
        assert_eq!(answer_of(model), answers(vec![listed(0)]));
    }

    /// Critic's A11, Part 3: "Two real values within it are the same value".
    #[test]
    fn real_values_within_the_tolerance_are_one_decided_value() {
        let model = Model::new(vec![real(&[0.0, 0.0001], MICROMETRE)])
            .term(term(&[], Sense::Maximize, &[0]), value(|v| 0.0 * v[0]));
        assert_eq!(answer_of(model), answers(vec![listed(0)]));
    }

    /// "Only what no objective reads": `Beam` with `minimize len` and an
    /// `Asm` whose `y`, between 0 and `len`, no objective reads: `len` =
    /// 10 mm and `y` = 5 mm.
    #[test]
    fn an_unknown_no_objective_reads_takes_the_default_after_the_objective() {
        let lengths = [10.0, 50.0, 100.0];
        let model = Model::new(vec![
            real(&lengths, MICROMETRE),
            real(&[-1.0, 0.0, 5.0, 10.0, 11.0], MICROMETRE),
        ])
        .constraint(|v| v[1] >= 0.0 && v[1] <= v[0])
        .term(term(&["a"], Sense::Minimize, &[0]), value(|v| v[0]));
        let PartAnswer::Answers(found) = answer_of(model) else {
            panic!("an answer");
        };
        let [
            Answer::Decided(Chosen::Listed(0)),
            Answer::Decided(Chosen::Between(y)),
        ] = found[..]
        else {
            panic!("{found:?}");
        };
        assert!((y - 5.0).abs() <= MICROMETRE, "{y}");
    }
}
