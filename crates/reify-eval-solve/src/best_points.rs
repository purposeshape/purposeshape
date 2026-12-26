//! Which tried candidates are a part's best points, and what they show
//! (docs/prds/solve-on-the-core.md section 5.8, leaf η #11843). Pure: fed
//! each candidate's judgement in the order tried, with the verdicts its
//! trial read, by the part's outcome (`answers`).
//!
//! With no fitting candidate, the best points are the candidates turned
//! down by the fewest objections, all tied ones: each constraint that
//! turned a candidate down is one objection, and so is a structure read
//! that turned it down, which names no constraint. "No value fits" names
//! each constraint that turned a best point down, once, in first-read
//! order, with its verdict at the trial of the first best point it turned
//! down ([`BestPoints::named`]). So a constraint that turned down only
//! candidates worse than the best is not named, and the order candidates
//! are tried in never changes which constraints are.
//!
//! A stopped search reports one point it reached ([`BestPoints::best`]):
//! the first fitting candidate no fitting one is closer than, else the
//! first candidate turned down by the fewest objections. A trial that
//! showed nothing (C4) reports its own candidate, the first such
//! ([`BestPoints::shown_nothing`]).
//!
//! Generic over the verdict, which needs only the constraint it is of, so
//! that this module's tests build their own.

use reify_eval_instances::{ConstraintName, TrialVerdict};
use reify_ir::Value;

use crate::closeness::Closeness;

/// A verdict as the best points need it: the constraint it is of.
pub(crate) trait OfConstraint: Clone {
    type Constraint: PartialEq;

    fn constraint(&self) -> &Self::Constraint;
}

impl OfConstraint for TrialVerdict {
    type Constraint = ConstraintName;

    fn constraint(&self) -> &ConstraintName {
        &self.constraint
    }
}

/// A candidate's values, in the part's order, and every verdict its trial
/// read, in the order read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Point<V> {
    pub(crate) values: Vec<Value>,
    pub(crate) verdicts: Vec<V>,
}

/// What the candidates turned down by the fewest objections so far show:
/// only what [`BestPoints::named`] and [`BestPoints::best`] read, so that a
/// part with many tied candidates holds one point, not one per candidate.
#[derive(Debug, Clone)]
struct Fewest<V> {
    /// How many objections each of them had.
    objections: usize,
    /// The first of them tried.
    first: Point<V>,
    /// Each constraint that turned one of them down, once, in first-read
    /// order, with its verdict at the trial of the first of them it turned
    /// down.
    named: Vec<V>,
}

impl<V: OfConstraint> Fewest<V> {
    /// The fewest so far, the first of them `first`, which had
    /// `objections` and was turned down by `by`.
    fn new(objections: usize, first: Point<V>, by: Vec<V>) -> Self {
        let mut fewest = Fewest {
            objections,
            first,
            named: Vec::new(),
        };
        fewest.name(by);
        fewest
    }

    /// Names each constraint of `by` not named yet, in `by`'s order.
    fn name(&mut self, by: Vec<V>) {
        for verdict in by {
            if !self
                .named
                .iter()
                .any(|seen| seen.constraint() == verdict.constraint())
            {
                self.named.push(verdict);
            }
        }
    }
}

/// What the candidates tried so far show of a part's best points.
#[derive(Debug, Clone)]
pub(crate) struct BestPoints<V> {
    /// The candidates turned down by the fewest objections so far.
    fewest: Option<Fewest<V>>,
    /// The first fitting candidate no fitting one tried so far is closer
    /// than, with its closeness.
    closest: Option<(Closeness, Point<V>)>,
    /// The first candidate whose trial showed nothing.
    nothing: Option<Point<V>>,
}

impl<V: OfConstraint> BestPoints<V> {
    pub(crate) fn new() -> Self {
        BestPoints {
            fewest: None,
            closest: None,
            nothing: None,
        }
    }

    /// The candidate `values`, turned down by the verdicts `by`, one per
    /// constraint, and by a structure read where `unnamed`, its trial
    /// reading `verdicts`.
    pub(crate) fn turned_down(
        &mut self,
        values: Vec<Value>,
        by: Vec<V>,
        unnamed: bool,
        verdicts: Vec<V>,
    ) {
        let objections = by.len() + usize::from(unnamed);
        match &mut self.fewest {
            Some(fewest) if objections == fewest.objections => fewest.name(by),
            Some(fewest) if objections > fewest.objections => {}
            _ => {
                let first = Point { values, verdicts };
                self.fewest = Some(Fewest::new(objections, first, by));
            }
        }
    }

    /// The candidate `values`, which fits as close as `closeness` says,
    /// its trial reading `verdicts`.
    pub(crate) fn fits(&mut self, values: Vec<Value>, closeness: &Closeness, verdicts: Vec<V>) {
        if self
            .closest
            .as_ref()
            .is_none_or(|(closest, _)| closeness < closest)
        {
            self.closest = Some((closeness.clone(), Point { values, verdicts }));
        }
    }

    /// The candidate `values`, whose trial showed nothing, reading
    /// `verdicts`: the first such is kept.
    pub(crate) fn showed_nothing(&mut self, values: Vec<Value>, verdicts: Vec<V>) {
        self.nothing.get_or_insert(Point { values, verdicts });
    }

    /// Each constraint that turned a best point down, once, in first-read
    /// order, with its verdict at the trial of the first best point it
    /// turned down.
    pub(crate) fn named(&self) -> Vec<V> {
        self.fewest
            .as_ref()
            .map(|fewest| fewest.named.clone())
            .unwrap_or_default()
    }

    /// The point a stopped search reached: the first fitting candidate no
    /// fitting one is closer than, else the first candidate turned down by
    /// the fewest objections; none where no candidate fit or was turned
    /// down.
    pub(crate) fn best(&self) -> Option<Point<V>> {
        if let Some((_, point)) = &self.closest {
            return Some(point.clone());
        }
        self.fewest.as_ref().map(|fewest| fewest.first.clone())
    }

    /// The first candidate whose trial showed nothing (C4).
    pub(crate) fn shown_nothing(&self) -> Option<Point<V>> {
        self.nothing.clone()
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::Value;

    use super::{BestPoints, OfConstraint, Point};
    use crate::closeness::Closeness;

    /// A verdict of the constraint `constraint`, read at the trial of the
    /// candidate `at`, which is all a best point needs of a verdict here.
    #[derive(Debug, Clone, PartialEq)]
    struct Read {
        constraint: &'static str,
        at: i64,
    }

    impl OfConstraint for Read {
        type Constraint = &'static str;

        fn constraint(&self) -> &&'static str {
            &self.constraint
        }
    }

    fn read(constraint: &'static str, at: i64) -> Read {
        Read { constraint, at }
    }

    /// The verdicts of `constraints` at the trial of `at`.
    fn reads(at: i64, constraints: &[&'static str]) -> Vec<Read> {
        constraints.iter().map(|c| read(c, at)).collect()
    }

    /// The candidate `at`, turned down by `by`, and by an unnamed objection
    /// where `unnamed`; its trial read `by` and `satisfied`, satisfied.
    fn turned(
        points: &mut BestPoints<Read>,
        at: i64,
        by: &[&'static str],
        unnamed: bool,
        satisfied: &[&'static str],
    ) {
        let mut verdicts = reads(at, by);
        verdicts.extend(reads(at, satisfied));
        points.turned_down(vec![Value::Int(at)], reads(at, by), unnamed, verdicts);
    }

    /// The constraints `points` names for "no value fits", by name.
    fn named_constraints(points: &BestPoints<Read>) -> Vec<&'static str> {
        points.named().iter().map(|read| read.constraint).collect()
    }

    /// Each order of `items`.
    fn orders<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
        if items.len() <= 1 {
            return vec![items.to_vec()];
        }
        let mut all = Vec::new();
        for at in 0..items.len() {
            let mut rest = items.to_vec();
            let first = rest.remove(at);
            for mut order in orders(&rest) {
                order.insert(0, first.clone());
                all.push(order);
            }
        }
        all
    }

    type Candidate = (i64, &'static [&'static str]);

    /// The points of the candidates `tried`, in that order, each turned
    /// down by the constraints it lists.
    fn turned_all(tried: &[Candidate]) -> BestPoints<Read> {
        let mut points = BestPoints::new();
        for (at, by) in tried {
            turned(&mut points, *at, by, false, &[]);
        }
        points
    }

    /// `constraint-violated-at-every-value-still-counts`'s `Asm` (ruled,
    /// Q1): 10 mm is turned down by `x == 20mm` (c0) and `x - x >= 1mm`
    /// (c1), 20 mm by c1 alone. The best point is 20 mm, and only c1 is
    /// named, with its verdict at 20 mm's trial, in either order tried.
    #[test]
    fn asm_names_only_the_constraint_that_turned_its_best_point_down() {
        for tried in orders::<Candidate>(&[(10, &["c0", "c1"]), (20, &["c1"])]) {
            assert_eq!(
                turned_all(&tried).named(),
                vec![read("c1", 20)],
                "{tried:?}"
            );
        }
    }

    /// `solve-that-finds-nothing`'s `S`: 2 mm turned down by `x >= 5mm`
    /// (c0), 4 mm by both, 6 mm by `x <= 3mm` (c1). The best points are 2 mm
    /// and 6 mm, and each constraint is named with its verdict at the first
    /// best point it turned down; whatever the order tried, both are named.
    #[test]
    fn s_names_each_constraint_at_the_first_best_point_it_turned_down() {
        let tried: [Candidate; 3] = [(2, &["c0"]), (4, &["c0", "c1"]), (6, &["c1"])];
        assert_eq!(
            turned_all(&tried).named(),
            vec![read("c0", 2), read("c1", 6)]
        );
        for order in orders(&tried) {
            let mut named = named_constraints(&turned_all(&order));
            named.sort_unstable();
            assert_eq!(named, ["c0", "c1"], "{order:?}");
        }
    }

    /// `Tie`'s shape: `b == 7mm` (c2) turns down every candidate with
    /// b = 6 mm, beside c0 or c1, and the candidates with b = 7 mm are
    /// turned down by c0 or c1 alone: c2 turned no best point down, so c0
    /// and c1 are named and c2 is not.
    #[test]
    fn a_constraint_that_turned_down_only_worse_candidates_is_not_named() {
        let tried: [Candidate; 4] = [
            (26, &["c0", "c2"]),
            (27, &["c0"]),
            (66, &["c1", "c2"]),
            (67, &["c1"]),
        ];
        for order in orders(&tried) {
            let mut named = named_constraints(&turned_all(&order));
            named.sort_unstable();
            assert_eq!(named, ["c0", "c1"], "{order:?}");
        }
    }

    /// A single candidate turned down by two constraints is the one best
    /// point, and both are named, in the order its trial read them.
    #[test]
    fn a_single_candidate_names_every_constraint_that_turned_it_down() {
        let points = turned_all(&[(5, &["c0", "c1"])]);
        assert_eq!(points.named(), vec![read("c0", 5), read("c1", 5)]);
    }

    /// A structure read that turned a candidate down names no constraint
    /// (since #12640) but is an objection like any other: a candidate it
    /// alone turned down is a best point beside one c0 alone turned down,
    /// and only c0 is named; beside c0 it makes two objections; and a part
    /// whose one candidate it turned down names no constraint.
    #[test]
    fn an_unnamed_objection_counts_as_one_and_names_nothing() {
        let mut points = BestPoints::new();
        turned(&mut points, 1, &[], true, &["c1"]);
        turned(&mut points, 2, &["c0"], false, &[]);
        assert_eq!(points.named(), vec![read("c0", 2)]);

        let mut points = BestPoints::new();
        turned(&mut points, 1, &["c0"], true, &[]);
        turned(&mut points, 2, &["c1"], false, &[]);
        assert_eq!(points.named(), vec![read("c1", 2)]);

        let mut points = BestPoints::new();
        turned(&mut points, 1, &[], true, &["c0"]);
        assert_eq!(points.named(), Vec::new());
    }

    /// The best point a stopped search reached (leaf ι's stop): the first
    /// fitting candidate no fitting one is closer than, with its trial's
    /// verdicts, whatever was turned down; with none fitting, the first
    /// candidate turned down by the fewest objections.
    #[test]
    fn a_stop_s_best_point_is_the_closest_fitting_candidate_else_the_fewest_objections() {
        let fit = |points: &mut BestPoints<Read>, at: i64, misses: &[f64]| {
            points.fits(
                vec![Value::Int(at)],
                &Closeness::missing(misses),
                reads(at, &["c0"]),
            );
        };
        let mut points = BestPoints::new();
        turned(&mut points, 2, &["c1"], false, &["c0"]);
        fit(&mut points, 4, &[0.5]);
        fit(&mut points, 6, &[]);
        fit(&mut points, 8, &[]);
        fit(&mut points, 10, &[0.1]);
        assert_eq!(
            points.best(),
            Some(Point {
                values: vec![Value::Int(6)],
                verdicts: reads(6, &["c0"]),
            })
        );

        let mut points = BestPoints::new();
        turned(&mut points, 2, &["c0", "c1"], false, &[]);
        turned(&mut points, 4, &["c0"], false, &["c1"]);
        turned(&mut points, 6, &["c1"], false, &["c0"]);
        assert_eq!(
            points.best(),
            Some(Point {
                values: vec![Value::Int(4)],
                verdicts: vec![read("c0", 4), read("c1", 4)],
            })
        );

        assert_eq!(BestPoints::<Read>::new().best(), None);
    }

    /// C4: the point of a trial that showed nothing is the first such
    /// candidate, with its trial's verdicts.
    #[test]
    fn the_first_trial_that_showed_nothing_gives_its_point() {
        let mut points = BestPoints::new();
        assert_eq!(points.shown_nothing(), None);
        turned(&mut points, 1, &["c0"], false, &[]);
        points.showed_nothing(vec![Value::Int(3)], reads(3, &["c0"]));
        points.showed_nothing(vec![Value::Int(5)], reads(5, &["c1"]));
        assert_eq!(
            points.shown_nothing(),
            Some(Point {
                values: vec![Value::Int(3)],
                verdicts: reads(3, &["c0"]),
            })
        );
    }
}
