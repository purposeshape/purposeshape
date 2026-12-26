//! Specification 2.2, "Third": "A stretch is a largest interval of values at
//! which the candidate fits by 2.1, with `==` constraints not judged." The
//! stretches of one real unknown, with every other unknown held, as its
//! listed values show them and as halving between listed values finds their
//! ends (Part 5, point 19: the reference "also tries values between two
//! adjacent listed ones, to find where a stretch ends").

use super::fits::shows;
use super::{Candidate, PartAnswer, PartProblem, Shows, Sort, Trial, Tries, Unknown, Verdict};

/// A run of adjacent listed values that fit with `==` not judged: from
/// `first` to `last`, both included, as places in the numeric order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub first: usize,
    pub last: usize,
}

impl Run {
    pub fn holds(&self, place: usize) -> bool {
        (self.first..=self.last).contains(&place)
    }

    pub fn listed_values(&self) -> usize {
        self.last - self.first + 1
    }
}

/// A stretch whose two ends are each known within the tolerance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub low: f64,
    pub high: f64,
}

impl Stretch {
    pub fn width(&self) -> f64 {
        self.high - self.low
    }

    pub fn middle(&self) -> f64 {
        (self.low + self.high) / 2.0
    }

    /// 2.2, PROPOSED: the smaller distance to the stretch's two ends.
    pub fn room(&self, at: f64) -> f64 {
        (at - self.low).min(self.high - at)
    }
}

/// Whether a trial's verdicts fit by 2.1, with or without the `==`
/// constraints judged. A trial that blocks or shows nothing makes the whole
/// part's answer [`PartAnswer::Blocked`] or [`PartAnswer::Unsettled`].
pub fn fits(
    problem: &PartProblem,
    verdicts: &[Verdict],
    judge_equalities: bool,
) -> Result<bool, PartAnswer> {
    assert_eq!(
        verdicts.len(),
        problem.equalities.len(),
        "one verdict for each constraint that counts"
    );
    let judged: Vec<Verdict> = verdicts
        .iter()
        .zip(&problem.equalities)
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

/// One real unknown's values, with every other unknown held as in `held`.
pub struct Line<'a> {
    pub problem: &'a PartProblem,
    candidates: &'a [(Candidate, Trial)],
    pub unknown: Unknown,
    pub held: Candidate,
    /// The listed positions in order of their numbers; a place is an index
    /// into this.
    order: Vec<usize>,
}

impl<'a> Line<'a> {
    pub fn new(
        problem: &'a PartProblem,
        candidates: &'a [(Candidate, Trial)],
        unknown: Unknown,
        held: &Candidate,
    ) -> Line<'a> {
        let listed = &problem.unknowns[unknown];
        assert!(
            listed.sort == Sort::Real && listed.reals.len() == listed.len,
            "a stretch needs a real unknown with a number for each listed value: unknown {unknown} is {listed:?}"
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

    pub fn tolerance(&self) -> f64 {
        self.problem.unknowns[self.unknown].tolerance
    }

    /// Each end is known only within the tolerance, so two widths or rooms
    /// within twice it are equal.
    pub fn slack(&self) -> f64 {
        2.0 * self.tolerance()
    }

    pub fn places(&self) -> usize {
        self.order.len()
    }

    pub fn position(&self, place: usize) -> usize {
        self.order[place]
    }

    pub fn number(&self, place: usize) -> f64 {
        self.problem.unknowns[self.unknown].reals[self.order[place]]
    }

    /// The places of the given candidates' values of the unknown, ascending.
    pub fn places_of<'c>(&self, candidates: impl Iterator<Item = &'c Candidate>) -> Vec<usize> {
        let place_of = |position: usize| self.order.iter().position(|&p| p == position);
        let mut places: Vec<usize> = candidates
            .filter_map(|candidate| place_of(candidate[self.unknown]))
            .collect();
        places.sort_unstable();
        places.dedup();
        places
    }

    /// 2.3, "No bound on that side": a run holding the first or the last
    /// listed value has no end on that side among the listed values.
    pub fn reaches_edge(&self, run: &Run) -> bool {
        run.first == 0 || run.last == self.order.len() - 1
    }

    pub fn runs(&self) -> Result<Vec<Run>, PartAnswer> {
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

    /// The stretch around a run that reaches no edge: each end lies between
    /// the run's outermost value and the next listed value, which does not
    /// fit, and is found by halving.
    pub fn stretch(&self, run: &Run, tries: &mut dyn Tries) -> Result<Stretch, PartAnswer> {
        let low = self.end_between(self.number(run.first), self.number(run.first - 1), tries)?;
        let high = self.end_between(self.number(run.last), self.number(run.last + 1), tries)?;
        Ok(Stretch { low, high })
    }

    /// Whether the candidate holding the listed value at `place` fits, `==`
    /// not judged.
    pub fn fits_at_place(&self, place: usize) -> Result<bool, PartAnswer> {
        let mut wanted = self.held.clone();
        wanted[self.unknown] = self.order[place];
        let (_, trial) = self
            .candidates
            .iter()
            .find(|(candidate, _)| *candidate == wanted)
            .unwrap_or_else(|| panic!("no trial among the candidates for {wanted:?}"));
        fits(self.problem, &trial.verdicts, false)
    }

    /// Halving between a value that fits and one that does not, `==` not
    /// judged, until the two are within the tolerance; the end is put at the
    /// middle of the last two.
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
            let trial = tries.trial(self.unknown, middle, &self.held);
            if fits(self.problem, &trial.verdicts, false)? {
                inside = middle;
            } else {
                outside = middle;
            }
        }
        Ok((inside + outside) / 2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::{Model, holds, real, steps};
    use super::super::{Cause, CauseAt, Nothing, PartAnswer, Verdict};
    use super::{Line, Run};

    const MICROMETRE: f64 = 1e-3;

    fn line_runs(model: &Model) -> Vec<Run> {
        let (problem, candidates) = (model.problem(), model.candidates());
        Line::new(&problem, &candidates, 0, &vec![0])
            .runs()
            .unwrap()
    }

    #[test]
    fn runs_are_adjacent_listed_values_that_fit_in_numeric_order() {
        let model = Model::new(vec![real(&[5.0, 1.0, 3.0, 2.0, 4.0], MICROMETRE)])
            .constraint(|v| v[0] != 3.0);
        let runs = line_runs(&model);
        assert_eq!(
            runs,
            vec![Run { first: 0, last: 1 }, Run { first: 3, last: 4 }]
        );
    }

    #[test]
    fn an_equality_is_not_judged_in_a_run() {
        let model = Model::new(vec![real(&steps(1.0, 4.0, 1.0), MICROMETRE)])
            .equality(|v| v[0] - 2.0, MICROMETRE);
        assert_eq!(line_runs(&model), vec![Run { first: 0, last: 3 }]);
    }

    #[test]
    fn each_end_is_found_within_the_tolerance_by_halving() {
        let mut model = Model::new(vec![real(&steps(2.0, 14.0, 2.0), MICROMETRE)])
            .constraint(|v| v[0] >= 3.0 && v[0] <= 12.0);
        let (problem, candidates) = (model.problem(), model.candidates());
        let line = Line::new(&problem, &candidates, 0, &vec![0]);
        let run = line.runs().unwrap()[0];
        let stretch = line.stretch(&run, &mut model).unwrap();
        assert!((stretch.low - 3.0).abs() <= MICROMETRE, "{stretch:?}");
        assert!((stretch.high - 12.0).abs() <= MICROMETRE, "{stretch:?}");
        assert!(model.tries <= 2 * 12, "{} tries", model.tries);
    }

    #[test]
    fn a_try_that_shows_nothing_leaves_the_part_unsettled() {
        let inner = Verdict::Undetermined(vec![Cause {
            at: CauseAt::InnerNoneFound,
            part_can_affect: true,
        }]);
        let mut model =
            Model::new(vec![real(&steps(2.0, 14.0, 2.0), MICROMETRE)]).verdict(move |v| {
                if (v[0] / 2.0).fract() == 0.0 {
                    holds(v[0] >= 3.0 && v[0] <= 12.0)
                } else {
                    inner.clone()
                }
            });
        let (problem, candidates) = (model.problem(), model.candidates());
        let line = Line::new(&problem, &candidates, 0, &vec![0]);
        let run = line.runs().unwrap()[0];
        assert_eq!(
            line.stretch(&run, &mut model),
            Err(PartAnswer::Unsettled(Nothing::NoneFound))
        );
    }
}
