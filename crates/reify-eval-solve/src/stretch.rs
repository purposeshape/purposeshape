//! The reference's stretch finder (docs/prds/solve-on-the-core.md section
//! 5.6 step 1, decision D15, leaf ζ #11842; specification 2.2, "Third",
//! PROPOSED in Part 5 points 17 and 19): the default for one real unknown,
//! the others held, found through trials alone. Pure: it asks for each
//! trial it needs and is told whether the value fits; the solve's body
//! makes the trials, and reads no setting for it.
//!
//! It is given each listed value of the unknown with its fit verdict, from
//! the reference's own trials, and the values the comparisons before it
//! left. The unknown is real, so a listed value written as an integer is a
//! number like any other. A stretch is a run of fitting listed values,
//! sorted. A run that reaches the first or the last listed value has no
//! end the finder can see, so the answer is "none found", naming the
//! missing bound, whatever other stretches exist (2.3). Otherwise each end
//! of each stretch it needs is halved, between the run's outer fitting
//! value and its neighbour that does not fit, until the bracket is within
//! the stated tolerance; the end is the bracket's fitting side, so it fits.
//! Then:
//! - where every fitting listed value is left, the midpoint of the widest
//!   stretch, asked once as a check ([`Next::Check`]), which the solve's
//!   body judges whole, since the finder gives it: where it does not fit,
//!   the stretch was not unbroken and no value is claimed (C1). Two widest
//!   stretches whose widths agree within twice the tolerance are not
//!   unique, since an end is known only within it
//!   ([`StretchAnswer::TiedMidpoints`]); each midpoint shown is asked as a
//!   check too. [`StretchAnswer::checked`] names the values an answer gives
//!   that were checked.
//! - where only some are left, the one left whose smaller distance to its
//!   stretch's ends is largest, "most room" (point 17); two whose rooms
//!   agree within twice the tolerance are not unique. Each was tried.

use reify_core::DimensionVector;
use reify_eval_instances::{Side, Stretch};
use reify_ir::Value;

use crate::si_number::si_number;
use crate::stated_tolerance::stated_tolerance;

/// What the finder needs next.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Next {
    /// A halving trial of this value, the unknown's others held: the
    /// finder needs only whether it fits. Answer it with
    /// [`StretchFinder::tell`].
    Try(Value),
    /// A trial of a value the finder would give, the unknown's others
    /// held: the midpoint, or each of two tied midpoints. Answer it with
    /// [`StretchFinder::tell`]; the caller judges it whole, since what the
    /// finder gives is put beside the values the comparisons left.
    Check(Value),
    End(Box<StretchAnswer>),
}

/// The default the finder found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StretchAnswer {
    /// The midpoint of the widest stretch, which fits: asked as a check.
    Midpoint { value: Value, stretch: Stretch },
    /// The value left with most room in its stretch, a listed value
    /// already tried.
    MostRoom { value: Value, stretch: Stretch },
    /// The midpoints of two widest stretches whose widths agree within
    /// twice the tolerance, each fitting, equally good to the default,
    /// lower first: each asked as a check.
    TiedMidpoints([Value; 2]),
    /// Two values left whose rooms agree within twice the tolerance, each
    /// a fitting listed value already tried, equally good to the default.
    NotUnique([Value; 2]),
    /// A run of fitting values reaches the first or last listed value,
    /// `edge`, whose trial showed it: no constraint the list shows bounds
    /// the unknown on that side.
    NoneFound { missing_bound: Side, edge: Value },
    /// The midpoint's own trial did not fit, so its stretch was not
    /// unbroken: no value is claimed.
    MidpointDoesNotFit { midpoint: Value },
}

impl StretchAnswer {
    /// The values this answer gives that the finder asked as checks
    /// ([`Next::Check`]), in the order asked: the midpoint, or both tied
    /// midpoints. None for an answer that gives listed values already
    /// tried (most room) or no value at all.
    pub(crate) fn checked(&self) -> &[Value] {
        match self {
            StretchAnswer::Midpoint { value, .. } => std::slice::from_ref(value),
            StretchAnswer::TiedMidpoints(shown) => shown,
            StretchAnswer::MostRoom { .. }
            | StretchAnswer::NotUnique(_)
            | StretchAnswer::NoneFound { .. }
            | StretchAnswer::MidpointDoesNotFit { .. } => &[],
        }
    }
}

/// The finder's state.
#[derive(Debug, Clone)]
pub(crate) struct StretchFinder {
    dimension: DimensionVector,
    /// The stretches it needs, in order.
    stretches: Vec<Found>,
    /// The values left, each with its number, ascending; none where every
    /// fitting listed value is.
    some_left: Option<Vec<(f64, Value)>>,
    phase: Phase,
    /// The number last asked to be tried, until it is told.
    asked: Option<f64>,
}

/// A stretch being found: the bracket at each end.
#[derive(Debug, Clone)]
struct Found {
    low: Bracket,
    high: Bracket,
}

/// A fitting value and a value beside it that does not fit.
#[derive(Debug, Clone, Copy)]
struct Bracket {
    fits: f64,
    not: f64,
}

#[derive(Debug, Clone)]
enum Phase {
    /// Halving the bracket at this place, two per stretch, low first.
    Halving(usize),
    /// Trying `values`, of which the first `fit` fit, before `answer`.
    Checking {
        values: Vec<f64>,
        fit: usize,
        answer: StretchAnswer,
    },
    Done(StretchAnswer),
}

impl StretchFinder {
    /// The finder for an unknown whose listed values are `listed`, each
    /// with its fit verdict, of which the comparisons before the default
    /// left `left`, each a fitting listed value.
    ///
    /// # Panics
    ///
    /// Where no value of `left` is a fitting listed value inside a stretch:
    /// the default is asked only for an unknown with several such values.
    pub(crate) fn new(listed: Vec<(Value, bool)>, left: &[Value]) -> Self {
        let dimension = listed
            .iter()
            .find_map(|(value, _)| si_number(value))
            .map_or(DimensionVector::DIMENSIONLESS, |(_, dimension)| dimension);
        let mut numbered: Vec<(f64, bool, &Value)> = listed
            .iter()
            .filter_map(|(value, fits)| si_number(value).map(|(at, _)| (at, *fits, value)))
            .collect();
        numbered.sort_by(|a, b| a.0.total_cmp(&b.0));
        let edge = |at: Option<&(f64, bool, &Value)>| at.map(|(_, _, value)| (*value).clone());
        let (lowest, highest) = (edge(numbered.first()), edge(numbered.last()));
        let sorted: Vec<(f64, bool)> = numbered.iter().map(|(at, fits, _)| (*at, *fits)).collect();
        let done = |answer| Self {
            dimension,
            stretches: Vec::new(),
            some_left: None,
            phase: Phase::Done(answer),
            asked: None,
        };
        if let (Some((_, true)), Some(edge)) = (sorted.first(), lowest) {
            return done(StretchAnswer::NoneFound {
                missing_bound: Side::Below,
                edge,
            });
        }
        if let (Some((_, true)), Some(edge)) = (sorted.last(), highest) {
            return done(StretchAnswer::NoneFound {
                missing_bound: Side::Above,
                edge,
            });
        }

        let given = left;
        let mut left: Vec<(f64, Value)> = given
            .iter()
            .filter_map(|value| si_number(value).map(|(at, _)| (at, value.clone())))
            .collect();
        left.sort_by(|a, b| a.0.total_cmp(&b.0));
        let every_left = sorted
            .iter()
            .filter(|(_, fits)| *fits)
            .all(|(at, _)| left.iter().any(|(value, _)| value == at));

        // Each run of fitting listed values, by its first and last place;
        // neither is first or last, since neither end of the list fits.
        let mut stretches = Vec::new();
        let mut at = 0;
        while at < sorted.len() {
            if !sorted[at].1 {
                at += 1;
                continue;
            }
            let first = at;
            while at + 1 < sorted.len() && sorted[at + 1].1 {
                at += 1;
            }
            let last = at;
            let (low, high) = (sorted[first].0, sorted[last].0);
            let needed = every_left || left.iter().any(|(value, _)| (low..=high).contains(value));
            if needed {
                stretches.push(Found {
                    low: Bracket {
                        fits: low,
                        not: sorted[first - 1].0,
                    },
                    high: Bracket {
                        fits: high,
                        not: sorted[last + 1].0,
                    },
                });
            }
            at += 1;
        }
        assert!(
            !stretches.is_empty(),
            "the default is asked only for an unknown with fitting values left: \
             listed {listed:?}, left {given:?}"
        );
        Self {
            dimension,
            stretches,
            some_left: (!every_left).then_some(left),
            phase: Phase::Halving(0),
            asked: None,
        }
    }

    /// What the finder needs next.
    pub(crate) fn next(&mut self) -> Next {
        loop {
            match &self.phase {
                Phase::Halving(at) => {
                    let at = *at;
                    let Some(bracket) = self.bracket(at) else {
                        self.phase = self.judged();
                        continue;
                    };
                    let middle = bracket.fits + (bracket.not - bracket.fits) / 2.0;
                    let within = (bracket.fits - bracket.not).abs() <= self.tolerance(bracket.fits)
                        || middle == bracket.fits
                        || middle == bracket.not;
                    if within {
                        self.phase = Phase::Halving(at + 1);
                        continue;
                    }
                    self.asked = Some(middle);
                    return Next::Try(self.value(middle));
                }
                Phase::Checking {
                    values,
                    fit,
                    answer,
                } => {
                    if let Some(&value) = values.get(*fit) {
                        self.asked = Some(value);
                        return Next::Check(self.value(value));
                    }
                    self.phase = Phase::Done(answer.clone());
                }
                Phase::Done(answer) => return Next::End(Box::new(answer.clone())),
            }
        }
    }

    /// Whether the value last asked for fits.
    ///
    /// # Panics
    ///
    /// Where no value is waiting to be told.
    pub(crate) fn tell(&mut self, fits: bool) {
        let asked = self
            .asked
            .take()
            .expect("told only after a trial was asked");
        match &mut self.phase {
            Phase::Halving(at) => {
                let at = *at;
                let found = &mut self.stretches[at / 2];
                let bracket = if at.is_multiple_of(2) {
                    &mut found.low
                } else {
                    &mut found.high
                };
                if fits {
                    bracket.fits = asked;
                } else {
                    bracket.not = asked;
                }
            }
            Phase::Checking { fit, .. } => {
                if fits {
                    *fit += 1;
                } else {
                    let midpoint = Value::from_real_scalar(asked, self.dimension);
                    self.phase = Phase::Done(StretchAnswer::MidpointDoesNotFit { midpoint });
                }
            }
            Phase::Done(_) => unreachable!("nothing is asked once the finder has ended"),
        }
    }

    /// The bracket at `at`, two per stretch, low first.
    fn bracket(&self, at: usize) -> Option<Bracket> {
        let found = self.stretches.get(at / 2)?;
        Some(if at.is_multiple_of(2) {
            found.low
        } else {
            found.high
        })
    }

    /// What follows once every end is halved.
    fn judged(&self) -> Phase {
        let ends: Vec<(f64, f64)> = self
            .stretches
            .iter()
            .map(|found| (found.low.fits, found.high.fits))
            .collect();
        match &self.some_left {
            None => self.widest(&ends),
            Some(left) => Phase::Done(self.most_room(&ends, left)),
        }
    }

    /// The midpoint of the widest of `ends`, to be tried; two whose widths
    /// agree within twice the tolerance, both midpoints to be tried.
    fn widest(&self, ends: &[(f64, f64)]) -> Phase {
        let widths: Vec<f64> = ends.iter().map(|(low, high)| high - low).collect();
        let widest = (0..ends.len())
            .reduce(|best, at| if widths[at] > widths[best] { at } else { best })
            .expect("at least one stretch");
        let middle = |(low, high): (f64, f64)| low + (high - low) / 2.0;
        let midpoint = middle(ends[widest]);
        let band = 2.0 * self.tolerance(midpoint);
        let tied: Vec<usize> = (0..ends.len())
            .filter(|&at| (widths[at] - widths[widest]).abs() <= band)
            .collect();
        if let [first, second, ..] = tied[..] {
            let shown = [middle(ends[first]), middle(ends[second])];
            return Phase::Checking {
                values: shown.to_vec(),
                fit: 0,
                answer: StretchAnswer::TiedMidpoints(shown.map(|at| self.value(at))),
            };
        }
        let (low, high) = ends[widest];
        Phase::Checking {
            values: vec![midpoint],
            fit: 0,
            answer: StretchAnswer::Midpoint {
                value: self.value(midpoint),
                stretch: self.stretch(low, high),
            },
        }
    }

    /// The value of `left` with most room in its stretch of `ends`; two
    /// whose rooms agree within twice the tolerance are not unique.
    fn most_room(&self, ends: &[(f64, f64)], left: &[(f64, Value)]) -> StretchAnswer {
        // Each value left in a stretch, as its room, its number (read once,
        // in `new`), the value itself and the stretch's ends.
        let rooms: Vec<(f64, f64, &Value, (f64, f64))> = left
            .iter()
            .filter_map(|(at, value)| {
                let &(low, high) = ends
                    .iter()
                    .find(|(low, high)| (*low..=*high).contains(at))?;
                Some(((at - low).min(high - at), *at, value, (low, high)))
            })
            .collect();
        let most = rooms
            .iter()
            .enumerate()
            .reduce(|best, room| if room.1.0 > best.1.0 { room } else { best })
            .map(|(at, _)| at)
            .expect("a value left lies in a stretch it needs");
        let (room, number, value, (low, high)) = &rooms[most];
        let band = 2.0 * self.tolerance(*number);
        if let Some((_, other_number, other, _)) = rooms
            .iter()
            .enumerate()
            .find(|(at, (other, _, _, _))| *at != most && (other - room).abs() <= band)
            .map(|(_, room)| room)
        {
            let mut shown = [(*value).clone(), (*other).clone()];
            if other_number < number {
                shown.swap(0, 1);
            }
            return StretchAnswer::NotUnique(shown);
        }
        StretchAnswer::MostRoom {
            value: (*value).clone(),
            stretch: self.stretch(*low, *high),
        }
    }

    fn stretch(&self, low: f64, high: f64) -> Stretch {
        Stretch {
            low: self.value(low),
            high: self.value(high),
        }
    }

    /// The unknown's value whose number is `at`.
    fn value(&self, at: f64) -> Value {
        Value::from_real_scalar(at, self.dimension)
    }

    /// The stated tolerance at `at`; none past what is finite.
    fn tolerance(&self, at: f64) -> f64 {
        stated_tolerance(&self.value(at)).unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_instances::{Side, Stretch};
    use reify_ir::Value;

    use super::{Next, StretchAnswer, StretchFinder};
    use crate::stated_tolerance::stated_tolerance;

    const MM: f64 = 1e-3;
    /// The `==` tolerance of a length, within which `!=` fails.
    const UM: f64 = 1e-6;

    fn mm(millimetres: f64) -> Value {
        Value::length(millimetres * MM)
    }

    fn si(value: &Value) -> f64 {
        match value {
            Value::Scalar { si_value, .. } => *si_value,
            other => panic!("a length, not {other:?}"),
        }
    }

    /// What the finder answers for `listed` (millimetres), each with the
    /// verdict `fits` gives, `left` the values the earlier comparisons left
    /// (every fitting listed value where none are named), and each trial it
    /// asked for, in SI.
    fn found(
        listed: &[f64],
        left: Option<&[f64]>,
        fits: impl Fn(f64) -> bool,
    ) -> (StretchAnswer, Vec<Asked>) {
        let listed: Vec<(Value, bool)> = listed
            .iter()
            .map(|&value| (mm(value), fits(value * MM)))
            .collect();
        let left: Vec<Value> = match left {
            Some(left) => left.iter().map(|&value| mm(value)).collect(),
            None => listed
                .iter()
                .filter(|(_, fits)| *fits)
                .map(|(value, _)| value.clone())
                .collect(),
        };
        drive(StretchFinder::new(listed, &left), si, fits)
    }

    /// A trial the finder asked for, by its number: a value it halves
    /// with, or a check of a value it would give.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Asked {
        Try(f64),
        Check(f64),
    }

    impl Asked {
        fn at(self) -> f64 {
            match self {
                Asked::Try(at) | Asked::Check(at) => at,
            }
        }

        fn is_check(self) -> bool {
            matches!(self, Asked::Check(_))
        }
    }

    /// What `finder` answers, each trial it asks for read by `read` and
    /// told the verdict `fits` gives, whichever kind it is, and each trial
    /// it asked for.
    fn drive(
        mut finder: StretchFinder,
        read: impl Fn(&Value) -> f64,
        fits: impl Fn(f64) -> bool,
    ) -> (StretchAnswer, Vec<Asked>) {
        let mut tried = Vec::new();
        loop {
            let asked = match finder.next() {
                Next::Try(value) => Asked::Try(read(&value)),
                Next::Check(value) => Asked::Check(read(&value)),
                Next::End(answer) => return (*answer, tried),
            };
            tried.push(asked);
            finder.tell(fits(asked.at()));
            assert!(
                tried.len() < 1000,
                "the finder asks for finitely many trials"
            );
        }
    }

    /// `listed` as integers, each with the verdict `fits` gives.
    fn ints(listed: &[i64], fits: impl Fn(f64) -> bool) -> Vec<(Value, bool)> {
        listed
            .iter()
            .map(|&n| (Value::Int(n), fits(n as f64)))
            .collect()
    }

    /// A dimensionless real's number: what the finder asks to try for a
    /// dimensionless unknown, whatever kind its listed values are.
    fn dimensionless_real(value: &Value) -> f64 {
        match value {
            Value::Real(at) => *at,
            other => panic!("a dimensionless real, not {other:?}"),
        }
    }

    /// A number's SI value, whatever its kind.
    fn number(value: &Value) -> f64 {
        value
            .as_f64()
            .unwrap_or_else(|| panic!("a number, not {value:?}"))
    }

    /// Whether `value` is a value of `expected`'s kind and dimension,
    /// within `expected`'s stated tolerance of it.
    fn near(value: &Value, expected: &Value) -> bool {
        let tolerance = stated_tolerance(expected).expect("a real value");
        std::mem::discriminant(value) == std::mem::discriminant(expected)
            && value.dimension() == expected.dimension()
            && (number(value) - number(expected)).abs() <= tolerance
    }

    /// `stretch`'s ends are near `low` and `high`, and each fits.
    fn assert_stretch(stretch: &Stretch, low: Value, high: Value, fits: impl Fn(f64) -> bool) {
        assert!(
            near(&stretch.low, &low),
            "low end {:?} is not {low:?}",
            stretch.low
        );
        assert!(
            near(&stretch.high, &high),
            "high end {:?} is not {high:?}",
            stretch.high
        );
        assert!(
            fits(number(&stretch.low)),
            "an end is the fitting side of its bracket"
        );
        assert!(
            fits(number(&stretch.high)),
            "an end is the fitting side of its bracket"
        );
    }

    fn midpoint(answer: StretchAnswer) -> (Value, Stretch) {
        match answer {
            StretchAnswer::Midpoint { value, stretch } => (value, stretch),
            other => panic!("a midpoint, not {other:?}"),
        }
    }

    fn plain(at: f64) -> bool {
        (3.0 * MM..=12.0 * MM).contains(&at)
    }

    /// `t >= 3mm`, `t <= 12mm`, listed around it: 7.5 mm, its stretch's
    /// ends halved to within the tolerance of 3 and 12 mm; the midpoint
    /// tried once, last.
    #[test]
    fn the_default_is_the_midpoint_of_the_stretch_halved_to_the_tolerance() {
        let (answer, tried) = found(&[2.0, 3.0, 7.5, 12.0, 13.0], None, plain);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, &mm(7.5)), "{value:?} is not 7.5 mm");
        assert_stretch(&stretch, mm(3.0), mm(12.0), plain);
        assert_eq!(
            tried.last(),
            Some(&Asked::Check(si(&value))),
            "the midpoint is checked last"
        );
        assert_eq!(
            tried
                .iter()
                .filter(|asked| asked.at() == si(&value))
                .count(),
            1,
            "the midpoint is tried once"
        );
    }

    /// The finder asks to check the value it would give, the midpoint, and
    /// only it: every trial before it is a halving trial, which needs only
    /// whether the value fits.
    #[test]
    fn the_midpoint_is_asked_as_a_check_and_every_halving_value_as_a_try() {
        let (answer, tried) = found(&[2.0, 3.0, 7.5, 12.0, 13.0], None, plain);
        let claimed: Vec<f64> = answer.checked().iter().map(si).collect();
        let (value, _) = midpoint(answer);
        assert_eq!(claimed, vec![si(&value)], "the answer claims its check");
        let checks: Vec<f64> = tried
            .iter()
            .filter(|asked| asked.is_check())
            .map(|asked| asked.at())
            .collect();
        assert_eq!(checks, vec![si(&value)], "exactly one check, the midpoint");
        assert_eq!(
            tried.last(),
            Some(&Asked::Check(si(&value))),
            "the check is the last trial"
        );
        assert!(
            tried[..tried.len() - 1]
                .iter()
                .all(|asked| matches!(asked, Asked::Try(_))),
            "every other trial halves: {tried:?}"
        );
    }

    /// The listed values come in any order.
    #[test]
    fn the_listed_values_are_sorted_first() {
        let (answer, _) = found(&[12.0, 2.0, 13.0, 7.5, 3.0], None, plain);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, &mm(7.5)));
        assert_stretch(&stretch, mm(3.0), mm(12.0), plain);
    }

    /// A strict and a non-strict bound give the same default: `StrictPlain`
    /// listed 3, 7.5 and 12 mm, its ends not fitting.
    #[test]
    fn a_strict_bound_gives_the_same_default() {
        let strict = |at: f64| at > 3.0 * MM && at < 12.0 * MM;
        let (answer, _) = found(&[3.0, 7.5, 12.0], None, strict);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, &mm(7.5)), "{value:?} is not 7.5 mm");
        assert_stretch(&stretch, mm(3.0), mm(12.0), strict);
    }

    /// The purpose model: 1 mm to 2 mm, listed 0.5, 1 and 3 mm, gives the
    /// midpoint 1.5 mm, which is not listed.
    #[test]
    fn a_midpoint_that_is_not_listed_is_found() {
        let purpose = |at: f64| (1.0 * MM..=2.0 * MM).contains(&at);
        let (answer, _) = found(&[0.5, 1.0, 3.0], None, purpose);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, &mm(1.5)), "{value:?} is not 1.5 mm");
        assert_stretch(&stretch, mm(1.0), mm(2.0), purpose);
    }

    /// `NotFive`: `t != 5mm` in 3 to 12 mm ends a stretch, so the wider is
    /// 5 to 12 mm and the default 8.5 mm (the `!=` fails within 1 µm of
    /// 5 mm, so exactly 8.5005 mm).
    #[test]
    fn a_not_equal_ends_a_stretch() {
        let not_five = |at: f64| plain(at) && (at - 5.0 * MM).abs() > UM;
        let listed = [2.0, 3.0, 4.0, 5.0, 6.0, 8.5, 12.0, 13.0];
        let (answer, _) = found(&listed, None, not_five);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, &mm(8.5)), "{value:?} is not 8.5 mm");
        // The stretch truly starts where the `!=` stops failing, 1 µm above
        // 5 mm, and the end found is within the tolerance of that.
        assert_stretch(&stretch, mm(5.001), mm(12.0), not_five);
    }

    /// `Slot`: a gap from 5 to 9 mm in 3 to 12 mm; the wider stretch is 9
    /// to 12 mm, so 10.5 mm.
    #[test]
    fn the_widest_stretch_is_chosen() {
        let slot = |at: f64| plain(at) && (at <= 5.0 * MM || at >= 9.0 * MM);
        let listed = [2.0, 3.0, 4.0, 5.0, 7.0, 9.0, 10.5, 12.0, 13.0];
        let (answer, _) = found(&listed, None, slot);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, &mm(10.5)), "{value:?} is not 10.5 mm");
        assert_stretch(&stretch, mm(9.0), mm(12.0), slot);
    }

    /// `NotMiddle`: `t != 7.5mm` in 3 to 12 mm leaves two stretches whose
    /// widths agree within twice the tolerance: not unique, both midpoints
    /// shown, lower first.
    #[test]
    fn two_widest_stretches_of_equal_width_are_not_unique() {
        let not_middle = |at: f64| plain(at) && (at - 7.5 * MM).abs() > UM;
        let listed = [2.0, 3.0, 5.25, 7.0, 7.5, 8.0, 9.75, 12.0, 13.0];
        let (answer, _) = found(&listed, None, not_middle);
        let StretchAnswer::TiedMidpoints([first, second]) = answer else {
            panic!("tied midpoints, not {answer:?}");
        };
        assert!(near(&first, &mm(5.25)), "{first:?} is not 5.25 mm");
        assert!(near(&second, &mm(9.75)), "{second:?} is not 9.75 mm");
    }

    /// Each of two tied midpoints is a value the finder would show, so each
    /// is asked as a check, the two last trials, lower first.
    #[test]
    fn each_of_two_tied_midpoints_is_asked_as_a_check() {
        let not_middle = |at: f64| plain(at) && (at - 7.5 * MM).abs() > UM;
        let listed = [2.0, 3.0, 5.25, 7.0, 7.5, 8.0, 9.75, 12.0, 13.0];
        let (answer, tried) = found(&listed, None, not_middle);
        let checks: Vec<Asked> = tried
            .iter()
            .copied()
            .filter(|asked| asked.is_check())
            .collect();
        assert_eq!(checks.len(), 2, "two checks: {tried:?}");
        assert_eq!(
            &tried[tried.len() - 2..],
            &checks[..],
            "the two last trials"
        );
        let (first, second) = (Value::length(checks[0].at()), Value::length(checks[1].at()));
        assert!(near(&first, &mm(5.25)), "{first:?} is not 5.25 mm");
        assert!(near(&second, &mm(9.75)), "{second:?} is not 9.75 mm");
        assert_eq!(
            answer.checked().iter().map(si).collect::<Vec<f64>>(),
            checks.iter().map(|asked| asked.at()).collect::<Vec<f64>>(),
            "the answer claims both checks, in the order asked"
        );
    }

    /// Most room gives a listed value already tried, and a run reaching an
    /// edge of the list gives no value: neither asks for a check.
    #[test]
    fn most_room_and_a_run_to_an_edge_ask_no_check() {
        let asm_k = |at: f64| (10.0 * MM..=100.0 * MM).contains(&at);
        let listed = [5.0, 10.0, 25.0, 40.0, 55.0, 100.0, 105.0];
        let (answer, tried) = found(&listed, Some(&[10.0, 25.0, 40.0]), asm_k);
        assert!(
            matches!(answer, StretchAnswer::MostRoom { .. }),
            "{answer:?}"
        );
        assert!(answer.checked().is_empty(), "most room claims no check");
        assert!(!tried.is_empty(), "the ends are halved");
        assert!(
            tried.iter().all(|asked| !asked.is_check()),
            "most room asks no check: {tried:?}"
        );

        let split_open = |at: f64| at >= 3.0 * MM && (at <= 5.0 * MM || at >= 9.0 * MM);
        let listed = [2.0, 3.0, 4.0, 5.0, 7.0, 9.0, 100.0];
        let (answer, tried) = found(&listed, None, split_open);
        assert!(
            matches!(answer, StretchAnswer::NoneFound { .. }),
            "{answer:?}"
        );
        assert!(
            tried.iter().all(|asked| !asked.is_check()),
            "a run to an edge asks no check: {tried:?}"
        );
    }

    /// `SplitOpen`: a run of fitting values reaching the last listed value
    /// answers "none found", naming the missing bound above and that last
    /// listed value, the edge whose trial showed it (leaf η #11843),
    /// whatever other stretches exist; no trial is asked for.
    #[test]
    fn a_run_reaching_the_last_listed_value_is_none_found_above() {
        let split_open = |at: f64| at >= 3.0 * MM && (at <= 5.0 * MM || at >= 9.0 * MM);
        let listed = [2.0, 3.0, 4.0, 5.0, 7.0, 9.0, 100.0];
        let (answer, tried) = found(&listed, None, split_open);
        assert_eq!(
            answer,
            StretchAnswer::NoneFound {
                missing_bound: Side::Above,
                edge: mm(100.0),
            }
        );
        assert!(tried.is_empty(), "no trial is needed: {tried:?}");
    }

    #[test]
    fn a_run_reaching_the_first_listed_value_is_none_found_below() {
        let at_most_five = |at: f64| at <= 5.0 * MM;
        let (answer, _) = found(&[3.0, 1.0, 7.0], None, at_most_five);
        assert_eq!(
            answer,
            StretchAnswer::NoneFound {
                missing_bound: Side::Below,
                edge: mm(1.0),
            }
        );
    }

    /// A midpoint whose own trial does not fit shows the stretch was not
    /// unbroken: none found, never a value (C1).
    #[test]
    fn a_midpoint_that_does_not_fit_gives_no_value() {
        let gap_unlisted =
            |at: f64| (3.0 * MM..=5.0 * MM).contains(&at) || (10.0 * MM..=12.0 * MM).contains(&at);
        let (answer, tried) = found(&[2.0, 3.0, 12.0, 13.0], None, gap_unlisted);
        let StretchAnswer::MidpointDoesNotFit { midpoint } = answer else {
            panic!("the midpoint does not fit, not {answer:?}");
        };
        assert!(near(&midpoint, &mm(7.5)), "{midpoint:?} is not 7.5 mm");
        assert_eq!(tried.last(), Some(&Asked::Check(si(&midpoint))));
    }

    /// `AsmK` (PROPOSED, Part 5 point 17): where the earlier comparisons
    /// left only some fitting listed values, the one whose smaller distance
    /// to its stretch's ends is largest: 40 mm of 10, 25 and 40 mm in 10 to
    /// 100 mm.
    #[test]
    fn where_only_some_fitting_values_are_left_the_one_with_most_room() {
        let asm_k = |at: f64| (10.0 * MM..=100.0 * MM).contains(&at);
        let listed = [5.0, 10.0, 25.0, 40.0, 55.0, 100.0, 105.0];
        let (answer, _) = found(&listed, Some(&[10.0, 25.0, 40.0]), asm_k);
        let StretchAnswer::MostRoom { value, stretch } = answer else {
            panic!("most room, not {answer:?}");
        };
        assert_eq!(value, mm(40.0), "a listed value already tried");
        assert_stretch(&stretch, mm(10.0), mm(100.0), asm_k);
    }

    /// Two values left with equal room are not unique, both shown.
    #[test]
    fn two_values_left_with_equal_room_are_not_unique() {
        let asm_k = |at: f64| (10.0 * MM..=100.0 * MM).contains(&at);
        let listed = [5.0, 10.0, 25.0, 85.0, 100.0, 105.0];
        let (answer, tried) = found(&listed, Some(&[25.0, 85.0]), asm_k);
        assert_eq!(answer, StretchAnswer::NotUnique([mm(25.0), mm(85.0)]));
        assert!(answer.checked().is_empty(), "listed values claim no check");
        assert!(
            tried.iter().all(|asked| !asked.is_check()),
            "two values left with equal room ask no check: {tried:?}"
        );
    }

    // Reproduces followup:11846:stretch177-default-panic.
    /// `Rivet` of `objective-reading-an-unknown-decided-below-beside-its-own-warns-rivet`:
    /// a real `n` in 10 to 100, listed 5, 10, 55, 100 and 105 as integers,
    /// every fitting one left. They are numbers to the finder like any
    /// other, so the default is the midpoint 55 of the stretch 10 to 100,
    /// each a dimensionless real.
    #[test]
    fn integral_listed_values_of_a_real_unknown_are_numbers_to_the_finder() {
        let rivet = |at: f64| (10.0..=100.0).contains(&at);
        let listed = ints(&[5, 10, 55, 100, 105], rivet);
        let left = [Value::Int(10), Value::Int(55), Value::Int(100)];
        let finder = StretchFinder::new(listed, &left);
        let (answer, _) = drive(finder, dimensionless_real, rivet);
        let (value, stretch) = midpoint(answer);
        assert!(near(&value, &Value::Real(55.0)), "{value:?} is not 55");
        assert_stretch(&stretch, Value::Real(10.0), Value::Real(100.0), rivet);
    }

    /// `AsmK`'s shape with a real unknown listed as integers, only 10, 25
    /// and 40 left: the value with most room is the listed value itself,
    /// already tried, so it is the integer it was listed as, while the
    /// stretch's ends, which the finder halved to, are dimensionless reals.
    #[test]
    fn a_value_left_with_most_room_is_the_listed_integer_itself() {
        let asm_k = |at: f64| (10.0..=100.0).contains(&at);
        let listed = ints(&[5, 10, 25, 40, 55, 100, 105], asm_k);
        let left = [Value::Int(10), Value::Int(25), Value::Int(40)];
        let finder = StretchFinder::new(listed, &left);
        let (answer, _) = drive(finder, dimensionless_real, asm_k);
        let StretchAnswer::MostRoom { value, stretch } = answer else {
            panic!("most room, not {answer:?}");
        };
        assert_eq!(value, Value::Int(40), "a listed value already tried");
        assert_stretch(&stretch, Value::Real(10.0), Value::Real(100.0), asm_k);
    }
}
