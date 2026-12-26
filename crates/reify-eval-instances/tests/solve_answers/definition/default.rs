//! Specification 2.2, "Third, the default": what it gives one real unknown,
//! with every other unknown of the part held, and when it may not choose.

use super::comparisons::as_good;
use super::stretch::{Line, Run, fits};
use super::values::{decided_or_not_unique, distinct};
use super::{Answer, Candidate, Chosen, PartAnswer, PartProblem, Trial, Tries, Unknown};

/// 2.2, "Third": "the midpoint of the widest unbroken stretch of values that
/// fit". `left` is the candidates the first two comparisons left; they
/// differ only in `unknown`.
///
/// - Where every stretch holding a value left is left whole, the widest of
///   them gives the default, or each of several of equal width (2.2, "Two
///   widest stretches of equal width make the unknown not unique"). A
///   stretch reaching the first or last listed value gives
///   [`Answer::NoBound`] (2.3, "No bound on that side", PROPOSED: "this
///   holds whatever other, bounded, stretches exist").
/// - Where the values left are an unbroken part of one stretch, the one with
///   most room gives it (2.2, PROPOSED: "the default is the candidate left
///   that has the most room in the stretch").
/// - Otherwise the values left are separate and stand as they are (2.2, "An
///   unknown that the `==` comparison leaves with two or more separate
///   values is not unique").
pub fn default(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    unknown: Unknown,
    tries: &mut dyn Tries,
) -> Result<Answer, PartAnswer> {
    let line = Line::new(problem, candidates, unknown, &candidates[left[0]].0);
    let left = Left::new(&line, candidates, left);
    let considered: Vec<Run> = line
        .runs()?
        .into_iter()
        .filter(|run| left.places.iter().any(|&place| run.holds(place)))
        .collect();
    let left_in = |run: &Run| left.places.iter().filter(|&&p| run.holds(p)).count();
    if considered
        .iter()
        .all(|run| left_in(run) == run.listed_values())
    {
        widest_stretch(&line, &considered, &left, tries)
    } else if let [run] = considered.as_slice()
        && unbroken(&left.places)
    {
        most_room(&line, run, &left, tries)
    } else {
        Ok(left.stand)
    }
}

/// 2.2, "An unknown that the `==` comparison leaves with two or more separate
/// values is not unique, and the default does not choose between them":
/// whether, with the other unknowns held as in some candidate left, two
/// values of `unknown` left have between them a listed value that fits with
/// `==` constraints not judged and was not left.
pub fn separated(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    unknown: Unknown,
) -> Result<bool, PartAnswer> {
    for &c in left {
        let held = &candidates[c].0;
        let line = Line::new(problem, candidates, unknown, held);
        let alike = left
            .iter()
            .map(|&other| &candidates[other].0)
            .filter(|other| differs_only_at(held, other, unknown));
        let places = line.places_of(alike);
        for pair in places.windows(2) {
            for between in pair[0] + 1..pair[1] {
                if line.fits_at_place(between)? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// Whether a real unknown that the first two comparisons left one listed
/// value is settled by them, and so not the default's (2.2, "Third": only an
/// `==` or an objective settles a real unknown; the lead's reading of Part 5,
/// point 19). It is settled if, with the other unknowns held as in some
/// candidate left, another listed value of it fits by 2.1 with `==`
/// constraints not judged: an `==`, the closeness comparison or a rank
/// removed that value.
pub fn settled(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    unknown: Unknown,
) -> Result<bool, PartAnswer> {
    for &c in left {
        let line = Line::new(problem, candidates, unknown, &candidates[c].0);
        let own = line.places_of(std::iter::once(&candidates[c].0))[0];
        for place in (0..line.places()).filter(|&place| place != own) {
            if line.fits_at_place(place)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The candidates the first two comparisons left, as the default sees them.
struct Left<'a> {
    trials: Vec<&'a Trial>,
    /// Their values of the unknown, as places on the line, ascending.
    places: Vec<usize>,
    /// What they answer for the unknown as they stand: its one value, or
    /// "not unique" with each of its values.
    stand: Answer,
}

impl<'a> Left<'a> {
    fn new(line: &Line, candidates: &'a [(Candidate, Trial)], left: &[usize]) -> Left<'a> {
        let positions = left.iter().map(|&c| candidates[c].0[line.unknown]);
        let listed = &line.problem.unknowns[line.unknown];
        Left {
            trials: left.iter().map(|&c| &candidates[c].1).collect(),
            places: line.places_of(left.iter().map(|&c| &candidates[c].0)),
            stand: decided_or_not_unique(&distinct(listed, positions)),
        }
    }
}

fn widest_stretch(
    line: &Line,
    runs: &[Run],
    left: &Left,
    tries: &mut dyn Tries,
) -> Result<Answer, PartAnswer> {
    if runs.iter().any(|run| line.reaches_edge(run)) {
        return Ok(Answer::NoBound);
    }
    let mut stretches = Vec::new();
    for run in runs {
        stretches.push(line.stretch(run, tries)?);
    }
    let widest = stretches.iter().map(|s| s.width()).fold(f64::MIN, f64::max);
    let middles: Vec<f64> = stretches
        .iter()
        .filter(|stretch| stretch.width() >= widest - line.slack())
        .map(|stretch| stretch.middle())
        .collect();
    given_by_trying(line, &middles, left, tries)
}

/// 2.2: "Each chooses only among the candidates that the ones before it
/// leave equally good." Each middle the default would give is tried once.
/// One that does not fit with `==` not judged breaks its stretch. One that
/// an `==` turns down, or that the first two comparisons put below the
/// candidates left, shows that they tell values inside the stretch apart, so
/// the stretch was not left whole and the values left stand as they are.
fn given_by_trying(
    line: &Line,
    middles: &[f64],
    left: &Left,
    tries: &mut dyn Tries,
) -> Result<Answer, PartAnswer> {
    let trials: Vec<Trial> = middles
        .iter()
        .map(|&at| tries.trial(line.unknown, at, &line.held))
        .collect();
    let (mut broken, mut turned_down) = (false, false);
    for trial in &trials {
        broken |= !fits(line.problem, &trial.verdicts, false)?;
        turned_down |= !fits(line.problem, &trial.verdicts, true)?;
    }
    if broken {
        return Ok(Answer::StretchBroken);
    }
    if turned_down || !as_good(line.problem, &left.trials, &trials) {
        return Ok(left.stand.clone());
    }
    Ok(match middles {
        [middle] => Answer::Decided(Chosen::Between(*middle)),
        _ => Answer::NotUnique(middles.iter().copied().map(Chosen::Between).collect()),
    })
}

/// 2.2, PROPOSED: "the one whose smaller distance to the stretch's two ends
/// is largest".
fn most_room(
    line: &Line,
    run: &Run,
    left: &Left,
    tries: &mut dyn Tries,
) -> Result<Answer, PartAnswer> {
    if line.reaches_edge(run) {
        return Ok(Answer::NoBound);
    }
    let stretch = line.stretch(run, tries)?;
    let room = |place: usize| stretch.room(line.number(place));
    let most = left
        .places
        .iter()
        .map(|&place| room(place))
        .fold(f64::MIN, f64::max);
    let roomiest = left
        .places
        .iter()
        .filter(|&&place| room(place) >= most - line.slack())
        .map(|&place| line.position(place));
    let listed = &line.problem.unknowns[line.unknown];
    let by_room = |chosen: Chosen| match chosen {
        Chosen::Listed(position) => Chosen::Roomiest(position),
        other => other,
    };
    Ok(match decided_or_not_unique(&distinct(listed, roomiest)) {
        Answer::Decided(chosen) => Answer::Decided(by_room(chosen)),
        Answer::NotUnique(chosen) => Answer::NotUnique(chosen.into_iter().map(by_room).collect()),
        other => other,
    })
}

fn unbroken(places: &[usize]) -> bool {
    places.windows(2).all(|pair| pair[1] == pair[0] + 1)
}

fn differs_only_at(a: &Candidate, b: &Candidate, unknown: Unknown) -> bool {
    a.iter()
        .zip(b)
        .enumerate()
        .all(|(u, (x, y))| u == unknown || x == y)
}

#[cfg(test)]
mod tests {
    use super::super::model::{Model, real, steps, term};
    use super::super::{Answer, Chosen, PartAnswer, Sense, Shows, TermShown, fits::shows};
    use super::{default, separated, settled};

    const MICROMETRE: f64 = 1e-3;

    fn listed(numbers: &[f64]) -> Model {
        Model::new(vec![real(numbers, MICROMETRE)])
    }

    /// One real unknown `t`, in millimetres listed from `from` to `to`.
    fn one(from: f64, to: f64, step: f64) -> Model {
        listed(&steps(from, to, step))
    }

    fn fitting(model: &Model) -> Vec<usize> {
        let candidates = model.candidates();
        (0..candidates.len())
            .filter(|&c| shows(&candidates[c].1.verdicts) == Shows::Fits)
            .collect()
    }

    fn default_of(mut model: Model, left: &[usize]) -> Result<Answer, PartAnswer> {
        let (problem, candidates) = (model.problem(), model.candidates());
        default(&problem, &candidates, left, 0, &mut model)
    }

    fn default_over_fitting(model: Model) -> Result<Answer, PartAnswer> {
        let left = fitting(&model);
        default_of(model, &left)
    }

    fn assert_between(answer: Result<Answer, PartAnswer>, expected: f64) {
        assert_all_between(answer, &[expected], |shown| match shown {
            Answer::Decided(chosen) => vec![chosen],
            _ => vec![],
        });
    }

    fn assert_not_unique_between(answer: Result<Answer, PartAnswer>, expected: &[f64]) {
        assert_all_between(answer, expected, |shown| match shown {
            Answer::NotUnique(chosen) => chosen,
            _ => vec![],
        });
    }

    fn assert_all_between(
        answer: Result<Answer, PartAnswer>,
        expected: &[f64],
        chosen: impl Fn(Answer) -> Vec<Chosen>,
    ) {
        let shown = chosen(answer.clone().expect("an answer"));
        assert_eq!(shown.len(), expected.len(), "{answer:?}");
        for (chosen, &want) in shown.iter().zip(expected) {
            let Chosen::Between(at) = chosen else {
                panic!("{answer:?}")
            };
            assert!((at - want).abs() <= MICROMETRE, "{at} is not {want}");
        }
    }

    fn between(low: f64, high: f64) -> impl Fn(&[f64]) -> bool {
        move |v: &[f64]| v[0] >= low && v[0] <= high
    }

    fn not_unique(positions: &[usize]) -> Result<Answer, PartAnswer> {
        Ok(Answer::NotUnique(
            positions.iter().copied().map(Chosen::Listed).collect(),
        ))
    }

    /// 2026-12-14, "By what fits": `t >= 3mm`, `t <= 12mm`: 7.5 mm.
    #[test]
    fn the_middle_of_one_bounded_stretch() {
        assert_between(
            default_over_fitting(one(2.0, 14.0, 2.0).constraint(between(3.0, 12.0))),
            7.5,
        );
    }

    /// `t > 1mm`, `t < 25mm`, `t * 2 < 30mm`: 8 mm, the strict bounds as the
    /// non-strict.
    #[test]
    fn strict_bounds_give_the_same_middle() {
        let model =
            one(0.0, 20.0, 2.0).constraint(|v| v[0] > 1.0 && v[0] < 25.0 && v[0] * 2.0 < 30.0);
        assert_between(default_over_fitting(model), 8.0);
    }

    /// `t >= 2mm`, `t * t <= 100mm^2`: 6 mm.
    #[test]
    fn a_bound_written_as_a_square_gives_the_same_middle() {
        let model = one(1.0, 13.0, 3.0).constraint(|v| v[0] >= 2.0 && v[0] * v[0] <= 100.0);
        assert_between(default_over_fitting(model), 6.0);
    }

    /// "All four stand", point 1: `t != 5mm` in 3 to 12 mm: 8.5 mm.
    #[test]
    fn a_not_equal_ends_a_stretch() {
        let model = one(2.0, 13.0, 1.0)
            .constraint(between(3.0, 12.0))
            .constraint(|v| (v[0] - 5.0).abs() > MICROMETRE);
        assert_between(default_over_fitting(model), 8.5);
    }

    /// A gap from 5 to 9 in 3 to 12: 10.5 mm.
    #[test]
    fn the_widest_of_two_stretches() {
        let model = one(2.0, 13.0, 1.0)
            .constraint(between(3.0, 12.0))
            .constraint(|v| v[0] <= 5.0 || v[0] >= 9.0);
        assert_between(default_over_fitting(model), 10.5);
    }

    /// "All four stand", point 2: `t != 7.5mm` in 3 to 12 mm shows 5.25 mm
    /// and 9.75 mm, each of them tried.
    #[test]
    fn two_widest_stretches_of_equal_width_are_not_unique_and_each_is_tried() {
        let mut numbers = steps(2.0, 13.0, 1.0);
        numbers.push(7.5);
        let not_at = |at: f64| move |v: &[f64]| (v[0] - at).abs() > MICROMETRE;
        let tie = || {
            listed(&numbers)
                .constraint(between(3.0, 12.0))
                .constraint(not_at(7.5))
        };
        assert_not_unique_between(default_over_fitting(tie()), &[5.25, 9.75]);
        let one_middle_broken = tie().constraint(not_at(9.75));
        assert_eq!(
            default_over_fitting(one_middle_broken),
            Ok(Answer::StretchBroken)
        );
    }

    /// "All four stand", point 4, and its PROPOSED "whatever other, bounded,
    /// stretches exist".
    #[test]
    fn a_stretch_reaching_the_last_listed_value_has_no_bound() {
        let open = one(2.0, 14.0, 2.0).constraint(|v| v[0] >= 3.0);
        assert_eq!(default_over_fitting(open), Ok(Answer::NoBound));
        let with_a_bounded_one =
            one(0.0, 20.0, 1.0).constraint(|v| v[0] >= 2.0 && (v[0] <= 12.0 || v[0] >= 19.0));
        assert_eq!(
            default_over_fitting(with_a_bounded_one),
            Ok(Answer::NoBound)
        );
    }

    #[test]
    fn a_middle_that_does_not_fit_breaks_the_stretch() {
        let model = one(2.0, 14.0, 2.0)
            .constraint(between(3.0, 12.0))
            .constraint(|v| (v[0] - 7.5).abs() > MICROMETRE);
        assert_eq!(default_over_fitting(model), Ok(Answer::StretchBroken));
    }

    /// "An `==` is met first and never ends a stretch": an `==` met at every
    /// listed value but missed between 2 and 4 leaves the low end at 3 mm,
    /// so 7.5 mm, where judging it would put the end at 4 mm and give 8 mm.
    #[test]
    fn an_equality_never_ends_a_stretch() {
        let met_at_listed_values_and_from_six = |v: &[f64]| {
            if v[0] < 6.0 {
                (std::f64::consts::FRAC_PI_2 * v[0]).sin()
            } else {
                0.0
            }
        };
        let model = one(2.0, 14.0, 2.0)
            .constraint(between(3.0, 12.0))
            .equality(met_at_listed_values_and_from_six, MICROMETRE);
        let (problem, candidates) = (model.problem(), model.candidates());
        let left = fitting(&model);
        assert!(!separated(&problem, &candidates, &left, 0).unwrap());
        assert_between(default_of(model, &left), 7.5);
    }

    /// Critic's A1: listed -1, 0, 2, 3 with `0 <= x <= 2` and an `==` that 0
    /// and 2 meet exactly and 1 misses by half its tolerance. The middle loses
    /// the `==` comparison, so 0 and 2 stand.
    #[test]
    fn a_middle_that_loses_the_equality_comparison_leaves_the_values_left() {
        let model = listed(&[-1.0, 0.0, 2.0, 3.0])
            .constraint(between(0.0, 2.0))
            .equality(|v| v[0] * (2.0 - v[0]) * 0.0005, MICROMETRE);
        assert_eq!(default_of(model, &[1, 2]), not_unique(&[1, 2]));
    }

    /// The same, where an objective that does not read `x` directly tells the
    /// middle apart from 0 and 2.
    #[test]
    fn a_middle_an_objective_puts_below_leaves_the_values_left() {
        let x_times_two_less_x = |v: &[f64]| TermShown::Value(v[0] * (2.0 - v[0]));
        let objective = |sense| {
            listed(&[-1.0, 0.0, 2.0, 3.0])
                .constraint(between(0.0, 2.0))
                .term(term(&["child"], sense, &[]), x_times_two_less_x)
        };
        assert_eq!(
            default_of(objective(Sense::Minimize), &[1, 2]),
            not_unique(&[1, 2])
        );
        assert_between(default_of(objective(Sense::Maximize), &[1, 2]), 1.0);
    }

    /// `side * side == 1` with -1 and 1 listed beside -2 and 2, bounds at
    /// ±1.5: the `==` turns the middle down, so the two roots stand.
    #[test]
    fn a_middle_an_equality_turns_down_leaves_the_roots() {
        let model = listed(&[-2.0, -1.0, 1.0, 2.0])
            .constraint(between(-1.5, 1.5))
            .equality(|v| v[0] * v[0] - 1.0, MICROMETRE);
        let roots = fitting(&model);
        assert_eq!(roots, vec![1, 2]);
        assert_eq!(default_of(model, &roots), not_unique(&[1, 2]));
    }

    /// Entry `default-where-an-objective-leaves-part-of-a-stretch`: 40 mm by
    /// most room, against 25 mm for the middle of what is left.
    #[test]
    fn where_an_objective_leaves_part_of_a_stretch_the_most_room() {
        let model = one(-10.0, 110.0, 10.0).constraint(between(0.0, 100.0));
        let ten_to_forty = [2, 3, 4, 5];
        assert_eq!(
            default_of(model, &ten_to_forty),
            Ok(Answer::Decided(Chosen::Roomiest(5)))
        );
    }

    /// `side * side == 1`: the `==` leaves -1 and 1, separated by values
    /// that fit with the `==` not judged.
    #[test]
    fn two_roots_of_an_equality_are_separate() {
        let model = one(-2.0, 2.0, 0.5).equality(|v| v[0] * v[0] - 1.0, MICROMETRE);
        let (problem, candidates) = (model.problem(), model.candidates());
        let roots = fitting(&model);
        assert_eq!(roots, vec![2, 6]);
        assert!(separated(&problem, &candidates, &roots, 0).unwrap());
        assert_eq!(default_of(model, &roots), not_unique(&[2, 6]));
    }

    #[test]
    fn values_a_constraint_separates_are_not_separated_by_the_equality() {
        let model = one(2.0, 13.0, 1.0)
            .constraint(between(3.0, 12.0))
            .constraint(|v| (v[0] - 5.0).abs() > MICROMETRE);
        let (problem, candidates) = (model.problem(), model.candidates());
        let left = fitting(&model);
        assert!(!separated(&problem, &candidates, &left, 0).unwrap());
    }

    /// Critic's A12: listed -1, 1, 5 with `0 <= x <= 4`. The one listed value
    /// that fits is a sample of the stretch 0 to 4, not a decision.
    #[test]
    fn a_lone_fitting_value_is_not_settled_and_gives_its_stretch() {
        let model = listed(&[-1.0, 1.0, 5.0]).constraint(between(0.0, 4.0));
        let (problem, candidates) = (model.problem(), model.candidates());
        assert!(!settled(&problem, &candidates, &[1], 0).unwrap());
        assert_between(default_of(model, &[1]), 2.0);
        let at_the_edge = listed(&[0.0, 1.0]).constraint(|v| v[0] > 0.0);
        assert_eq!(default_of(at_the_edge, &[1]), Ok(Answer::NoBound));
    }

    #[test]
    fn a_value_an_equality_picks_from_several_that_fit_is_settled() {
        let model = listed(&[1.0, 2.0, 3.0]).equality(|v| v[0] - 2.0, MICROMETRE);
        let (problem, candidates) = (model.problem(), model.candidates());
        assert!(settled(&problem, &candidates, &[1], 0).unwrap());
    }
}
