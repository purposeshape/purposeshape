//! Specification 2.2, "Third, the default", for one real unknown with every
//! other unknown of the part held, over listed values and the values between
//! them that Part 5, point 19 lets the reference try.

use super::fits::shows;
use super::{
    Answer, Candidate, Chosen, PartAnswer, PartProblem, Shows, Sort, Trial, Tries, Unknown, Verdict,
};

/// 2.2, "Third": "the midpoint of the widest unbroken stretch of values that
/// fit". `left` is the candidates the first two comparisons left; they
/// differ only in `unknown`. The stretches are the runs of adjacent listed
/// values that fit with `==` constraints not judged; each end is found by
/// halving between a run's outermost value and the next listed one.
///
/// - Where every stretch holding a candidate left is left whole, the widest
///   of them gives the default (2.2, "Two widest stretches of equal width
///   make the unknown not unique"); a stretch reaching the first or last
///   listed value gives [`Answer::NoBound`] (2.3, "No bound on that side",
///   PROPOSED: "this holds whatever other, bounded, stretches exist").
/// - Where the candidates left are an unbroken part of one stretch, the one
///   with most room gives it (2.2, PROPOSED: "the default is the candidate
///   left that has the most room in the stretch").
/// - Otherwise the candidates left are separate values, and the unknown is
///   not unique (2.2, "An unknown that the `==` comparison leaves with two
///   or more separate values is not unique").
///
/// A trial between listed values that blocks or shows nothing makes the
/// whole part's answer [`PartAnswer::Blocked`] or [`PartAnswer::Unsettled`].
pub fn default(
    problem: &PartProblem,
    candidates: &[(Candidate, Trial)],
    left: &[usize],
    unknown: Unknown,
    tries: &mut dyn Tries,
) -> Result<Answer, PartAnswer> {
    let line = Line::new(problem, candidates, unknown, &candidates[left[0]].0);
    let places = line.places_of(left.iter().map(|&c| &candidates[c].0));
    let considered: Vec<Run> = line
        .runs()?
        .into_iter()
        .filter(|run| places.iter().any(|&place| run.holds(place)))
        .collect();
    let left_in = |run: &Run| places.iter().filter(|&&place| run.holds(place)).count();
    if considered.iter().all(|run| left_in(run) == run.len()) {
        widest_stretch(&line, &considered, tries)
    } else if let [run] = considered.as_slice()
        && unbroken(&places)
    {
        most_room(&line, run, &places, tries)
    } else {
        Ok(line.not_unique(&places))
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

fn widest_stretch(line: &Line, runs: &[Run], tries: &mut dyn Tries) -> Result<Answer, PartAnswer> {
    if runs.iter().any(|run| line.reaches_edge(run)) {
        return Ok(Answer::NoBound);
    }
    let stretches = runs
        .iter()
        .map(|run| line.stretch(run, tries))
        .collect::<Result<Vec<Stretch>, PartAnswer>>()?;
    let widest = stretches
        .iter()
        .map(Stretch::width)
        .fold(f64::MIN, f64::max);
    let middles: Vec<f64> = stretches
        .iter()
        .filter(|stretch| stretch.width() >= widest - line.slack())
        .map(Stretch::middle)
        .collect();
    if let [middle] = middles[..] {
        let fits = line.fits_between(middle, tries, true)?;
        Ok(if fits {
            Answer::Decided(Chosen::Between(middle))
        } else {
            Answer::StretchBroken
        })
    } else {
        Ok(Answer::NotUnique(
            middles.into_iter().map(Chosen::Between).collect(),
        ))
    }
}

/// 2.2, PROPOSED: "the one whose smaller distance to the stretch's two ends
/// is largest".
fn most_room(
    line: &Line,
    run: &Run,
    places: &[usize],
    tries: &mut dyn Tries,
) -> Result<Answer, PartAnswer> {
    if line.reaches_edge(run) {
        return Ok(Answer::NoBound);
    }
    let stretch = line.stretch(run, tries)?;
    let room = |place: usize| stretch.room(line.number(place));
    let most = places
        .iter()
        .map(|&place| room(place))
        .fold(f64::MIN, f64::max);
    let roomiest: Vec<usize> = places
        .iter()
        .copied()
        .filter(|&place| room(place) >= most - line.slack())
        .collect();
    Ok(match roomiest[..] {
        [place] => Answer::Decided(Chosen::Listed(line.order[place])),
        _ => line.not_unique(&roomiest),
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

/// A run of adjacent listed values that fit: from `first` to `last`, both
/// included, as places in the numeric order.
#[derive(Debug, Clone, Copy)]
struct Run {
    first: usize,
    last: usize,
}

impl Run {
    fn holds(&self, place: usize) -> bool {
        (self.first..=self.last).contains(&place)
    }

    fn len(&self) -> usize {
        self.last - self.first + 1
    }
}

/// A stretch whose two ends are known within the tolerance.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    low: f64,
    high: f64,
}

impl Stretch {
    fn width(&self) -> f64 {
        self.high - self.low
    }

    fn middle(&self) -> f64 {
        (self.low + self.high) / 2.0
    }

    fn room(&self, at: f64) -> f64 {
        (at - self.low).min(self.high - at)
    }
}

/// One real unknown's values, with every other unknown held as in `held`.
struct Line<'a> {
    problem: &'a PartProblem,
    candidates: &'a [(Candidate, Trial)],
    unknown: Unknown,
    held: Candidate,
    /// The listed positions in order of their numbers; a place is an index
    /// into this.
    order: Vec<usize>,
}

impl<'a> Line<'a> {
    fn new(
        problem: &'a PartProblem,
        candidates: &'a [(Candidate, Trial)],
        unknown: Unknown,
        held: &Candidate,
    ) -> Line<'a> {
        let listed = &problem.unknowns[unknown];
        assert!(
            listed.sort == Sort::Real && listed.reals.len() == listed.len,
            "the default needs a real unknown with a number for each listed value: unknown {unknown} is {listed:?}"
        );
        assert!(
            listed.tolerance > 0.0,
            "a real unknown needs a positive tolerance: unknown {unknown} has {}",
            listed.tolerance
        );
        let mut order: Vec<usize> = (0..listed.len).collect();
        order.sort_by(|&a, &b| listed.reals[a].total_cmp(&listed.reals[b]));
        Line {
            problem,
            candidates,
            unknown,
            held: held.clone(),
            order,
        }
    }

    fn tolerance(&self) -> f64 {
        self.problem.unknowns[self.unknown].tolerance
    }

    /// Each end is known only within the tolerance, so two widths or rooms
    /// within twice it are equal.
    fn slack(&self) -> f64 {
        2.0 * self.tolerance()
    }

    fn number(&self, place: usize) -> f64 {
        self.problem.unknowns[self.unknown].reals[self.order[place]]
    }

    /// The places of the given candidates' values of the unknown, ascending.
    fn places_of<'c>(&self, candidates: impl Iterator<Item = &'c Candidate>) -> Vec<usize> {
        let place_of = |position: usize| self.order.iter().position(|&p| p == position);
        let mut places: Vec<usize> = candidates
            .filter_map(|candidate| place_of(candidate[self.unknown]))
            .collect();
        places.sort_unstable();
        places.dedup();
        places
    }

    fn reaches_edge(&self, run: &Run) -> bool {
        run.first == 0 || run.last == self.order.len() - 1
    }

    fn runs(&self) -> Result<Vec<Run>, PartAnswer> {
        let mut runs: Vec<Run> = Vec::new();
        for place in 0..self.order.len() {
            if !self.fits_at_place(place)? {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run.last + 1 == place => run.last = place,
                _ => runs.push(Run {
                    first: place,
                    last: place,
                }),
            }
        }
        Ok(runs)
    }

    fn stretch(&self, run: &Run, tries: &mut dyn Tries) -> Result<Stretch, PartAnswer> {
        let low = self.end_between(self.number(run.first), self.number(run.first - 1), tries)?;
        let high = self.end_between(self.number(run.last), self.number(run.last + 1), tries)?;
        Ok(Stretch { low, high })
    }

    /// Halving between a value that fits and one that does not, `==` not
    /// judged, until the two are within the tolerance.
    fn end_between(
        &self,
        inside: f64,
        outside: f64,
        tries: &mut dyn Tries,
    ) -> Result<f64, PartAnswer> {
        let (mut inside, mut outside) = (inside, outside);
        while (outside - inside).abs() > self.tolerance() {
            let middle = (inside + outside) / 2.0;
            if middle == inside || middle == outside {
                break;
            }
            if self.fits_between(middle, tries, false)? {
                inside = middle;
            } else {
                outside = middle;
            }
        }
        Ok((inside + outside) / 2.0)
    }

    /// Whether the candidate holding the listed value at `place` fits, `==`
    /// not judged.
    fn fits_at_place(&self, place: usize) -> Result<bool, PartAnswer> {
        let mut wanted = self.held.clone();
        wanted[self.unknown] = self.order[place];
        let (_, trial) = self
            .candidates
            .iter()
            .find(|(candidate, _)| *candidate == wanted)
            .unwrap_or_else(|| panic!("no trial among the candidates for {wanted:?}"));
        self.fits(&trial.verdicts, false)
    }

    fn fits_between(
        &self,
        at: f64,
        tries: &mut dyn Tries,
        judge_equalities: bool,
    ) -> Result<bool, PartAnswer> {
        let verdicts = tries.verdicts(self.unknown, at, &self.held);
        self.fits(&verdicts, judge_equalities)
    }

    fn fits(&self, verdicts: &[Verdict], judge_equalities: bool) -> Result<bool, PartAnswer> {
        let equalities = &self.problem.equalities;
        assert_eq!(
            verdicts.len(),
            equalities.len(),
            "one verdict for each constraint that counts"
        );
        let judged: Vec<Verdict> = verdicts
            .iter()
            .zip(equalities)
            .filter(|&(_, &equality)| judge_equalities || !equality)
            .map(|(verdict, _)| verdict.clone())
            .collect();
        match shows(&judged) {
            Shows::Fits => Ok(true),
            Shows::TurnedDown => Ok(false),
            Shows::Nothing(nothing) => Err(PartAnswer::Unsettled(nothing)),
            Shows::Blocks => Err(PartAnswer::Blocked),
        }
    }

    fn not_unique(&self, places: &[usize]) -> Answer {
        let mut positions: Vec<usize> = places.iter().map(|&place| self.order[place]).collect();
        positions.sort_unstable();
        Answer::NotUnique(positions.into_iter().map(Chosen::Listed).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::{Model, holds, real, steps};
    use super::super::{Answer, Chosen, Nothing, PartAnswer, Shows, Verdict};
    use super::super::{Cause, CauseAt, fits::shows};
    use super::{default, separated};

    const MICROMETRE: f64 = 1e-3;

    /// One real unknown `t`, in millimetres listed from `from` to `to`.
    fn one(from: f64, to: f64, step: f64) -> Model {
        Model::new(vec![real(&steps(from, to, step), MICROMETRE)])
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
        match answer {
            Ok(Answer::Decided(Chosen::Between(at))) => {
                assert!(
                    (at - expected).abs() <= MICROMETRE,
                    "{at} is not {expected}"
                )
            }
            other => panic!("expected {expected}, got {other:?}"),
        }
    }

    fn assert_not_unique_between(answer: Result<Answer, PartAnswer>, expected: &[f64]) {
        let Ok(Answer::NotUnique(shown)) = answer else {
            panic!("expected not unique, got {answer:?}");
        };
        assert_eq!(shown.len(), expected.len(), "{shown:?}");
        for (chosen, &want) in shown.iter().zip(expected) {
            let Chosen::Between(at) = chosen else {
                panic!("{chosen:?}")
            };
            assert!((at - want).abs() <= MICROMETRE, "{at} is not {want}");
        }
    }

    fn between(low: f64, high: f64) -> impl Fn(&[f64]) -> bool {
        move |v: &[f64]| v[0] >= low && v[0] <= high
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
    /// and 9.75 mm.
    #[test]
    fn two_widest_stretches_of_equal_width_are_not_unique() {
        let mut listed = steps(2.0, 13.0, 1.0);
        listed.push(7.5);
        let model = Model::new(vec![real(&listed, MICROMETRE)])
            .constraint(between(3.0, 12.0))
            .constraint(|v| (v[0] - 7.5).abs() > MICROMETRE);
        assert_not_unique_between(default_over_fitting(model), &[5.25, 9.75]);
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

    /// Entry `default-where-an-objective-leaves-part-of-a-stretch`: 40 mm by
    /// most room, against 25 mm for the middle of what is left.
    #[test]
    fn where_an_objective_leaves_part_of_a_stretch_the_most_room() {
        let model = one(-10.0, 110.0, 10.0).constraint(between(0.0, 100.0));
        let ten_to_forty = [2, 3, 4, 5];
        assert_eq!(
            default_of(model, &ten_to_forty),
            Ok(Answer::Decided(Chosen::Listed(5)))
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
        assert_eq!(
            default_of(model, &roots),
            Ok(Answer::NotUnique(vec![
                Chosen::Listed(2),
                Chosen::Listed(6)
            ]))
        );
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

    #[test]
    fn a_try_that_shows_nothing_leaves_the_part_unsettled() {
        let inner = Verdict::Undetermined(vec![Cause {
            at: CauseAt::InnerNoneFound,
            part_can_affect: true,
        }]);
        let model = one(2.0, 14.0, 2.0).verdict(move |v| {
            let listed = (v[0] / 2.0).fract() == 0.0;
            if listed {
                holds(between(3.0, 12.0)(v))
            } else {
                inner.clone()
            }
        });
        assert_eq!(
            default_over_fitting(model),
            Err(PartAnswer::Unsettled(Nothing::NoneFound))
        );
    }

    #[test]
    fn each_end_is_found_within_the_tolerance_by_halving() {
        let mut model = one(2.0, 14.0, 2.0).constraint(between(3.0, 12.0));
        let (problem, candidates) = (model.problem(), model.candidates());
        let left = fitting(&model);
        let answer = default(&problem, &candidates, &left, 0, &mut model);
        assert_between(Ok(answer.unwrap()), 7.5);
        assert!(model.tries <= 2 * 12 + 1, "{} tries", model.tries);
    }
}
