//! Clause 3, a bound cuts off no candidate that fits. A point fits the
//! plain constraints where the engine reads every constraint the flat
//! problem holds satisfied there. With no tolerance added: where
//! `derive_domains` refutes the problem, no point fits; each side it gives
//! a numeric auto holds every fitting point (an open side never equal to
//! it), each integer range holds it, and sides that cross, or meet where
//! one is open, or an empty integer range, mean that none fits; and the
//! box contracted by the problem's constraints holds every fitting point,
//! an empty one meaning that none fits. Checked at grid points, so it can
//! refute a bound and cannot prove one for every real number.

use reify_constraints::interval::Interval;
use reify_constraints::{DomainTable, Endpoint, IntRangeRefusal, ParamDomain};
use reify_core::Type;

use crate::part::Part;
use crate::reach::Reach;
use crate::solver;
use crate::trials::{Seen, Trial, Trials};

/// A point of the grid read against the bounds: its trial, whether it
/// fits the plain constraints, and each auto's value in SI, none for an
/// auto that is not numeric.
struct Point<'t> {
    trial: &'t Trial,
    fits: bool,
    si: Vec<Option<f64>>,
}

/// Each bound that cuts off a point that fits, and each "no value fits"
/// that a fitting point refutes, in the design's words.
pub fn held(part: &Part<'_>, trials: &Trials, reach: &mut Reach) -> Vec<String> {
    let points = points(part, trials);
    let first_fitting = points.iter().find(|point| point.fits);
    let refuted = |why: String| {
        first_fitting.map(|point| {
            format!(
                "{}: {why}, yet {} fits every constraint taken",
                part.describe(),
                part.design.describe(&point.trial.combination)
            )
        })
    };
    let problem = part.problem();
    let mut broken = Vec::new();
    let table = match solver::domains(problem) {
        Ok(table) => Some(table),
        Err(refutation) => {
            reach.refuted += 1;
            let by = problem
                .constraint_name(refutation.narrowing())
                .map_or_else(String::new, |name| part.at(&name.typed()).to_string());
            broken.extend(refuted(format!(
                "derive_domains refutes it (narrowing `{by}`)"
            )));
            None
        }
    };
    for auto in numeric_autos(part) {
        let slot = part.design.unknowns[part.autos[auto]].slot;
        if let Some(table) = &table {
            let Some(domain) = table.get(auto) else {
                broken.push(format!(
                    "{}: derive_domains gives `{slot}` no domain",
                    part.describe()
                ));
                continue;
            };
            count_sides(domain, reach);
            if let Some(why) = empty_by_sides(domain) {
                broken.extend(refuted(format!(
                    "the sides of `{slot}` say no value fits: {why}"
                )));
            }
            for point in &points {
                let Some(x) = point.si[auto] else { continue };
                count_position(domain, x, point.fits, reach);
                if point.fits {
                    broken.extend(cut_off(domain, x).into_iter().map(|why| {
                        at_point(part, point, &format!("`{slot}` = {} is {why}", bits(x)))
                    }));
                }
            }
        }
    }
    match solver::contracted(problem) {
        None => broken.extend(refuted("the contraction empties its box".to_owned())),
        Some(bx) => broken.extend(contraction_holds(part, &bx, table.as_ref(), &points, reach)),
    }
    broken
}

fn points<'t>(part: &Part<'_>, trials: &'t Trials) -> Vec<Point<'t>> {
    let numeric: Vec<bool> = part
        .problem()
        .autos()
        .iter()
        .map(|auto| matches!(auto.param_type, Type::Int | Type::Scalar { .. }))
        .collect();
    trials
        .trials
        .iter()
        .map(|trial| Point {
            trial,
            fits: fits(part, trial),
            si: part
                .point(trial)
                .iter()
                .zip(&numeric)
                .map(|(value, numeric)| value.as_f64().filter(|_| *numeric))
                .collect(),
        })
        .collect()
}

/// The autos of an integer or scalar type, the only ones a bound is
/// claimed of.
fn numeric_autos(part: &Part<'_>) -> Vec<usize> {
    let autos = part.problem().autos();
    (0..autos.len())
        .filter(|&auto| matches!(autos[auto].param_type, Type::Int | Type::Scalar { .. }))
        .collect()
}

/// Whether every constraint the flat problem holds is satisfied in `trial`.
fn fits(part: &Part<'_>, trial: &Trial) -> bool {
    part.flat
        .plain()
        .iter()
        .all(|name| trial.verdicts.get(&part.at(&name.typed())) == Some(&Seen::Satisfied))
}

fn at_point(part: &Part<'_>, point: &Point<'_>, why: &str) -> String {
    format!(
        "{} at {}: {why}",
        part.describe(),
        part.design.describe(&point.trial.combination)
    )
}

/// Why `domain`'s sides hold no value: sides that cross, meet where one is
/// open, or an empty integer range; none where they may hold one.
fn empty_by_sides(domain: &ParamDomain) -> Option<String> {
    if domain.int_range() == Err(IntRangeRefusal::Empty) {
        return Some("its integer range is empty".to_owned());
    }
    let (lo, hi) = (domain.lo()?, domain.hi()?);
    let crossing = lo.value() > hi.value();
    let meeting_open = lo.value() == hi.value() && (lo.is_open() || hi.is_open());
    (crossing || meeting_open).then(|| format!("low {} and high {}", side(lo), side(hi)))
}

/// How the sides `domain` gives cut off `x`, a value that fits.
fn cut_off(domain: &ParamDomain, x: f64) -> Vec<String> {
    let mut why = Vec::new();
    if let Some(lo) = domain.lo()
        && (x < lo.value() || (lo.is_open() && x == lo.value()))
    {
        why.push(format!(
            "cut off by the low side {}{}",
            side(lo),
            apart(x, lo.value())
        ));
    }
    if let Some(hi) = domain.hi()
        && (x > hi.value() || (hi.is_open() && x == hi.value()))
    {
        why.push(format!(
            "cut off by the high side {}{}",
            side(hi),
            apart(x, hi.value())
        ));
    }
    if let Ok((a, b)) = domain.int_range()
        && (x < a as f64 || x > b as f64)
    {
        why.push(format!("outside the integer range [{a}, {b}]"));
    }
    why
}

fn count_sides(domain: &ParamDomain, reach: &mut Reach) {
    reach.sides += usize::from(domain.lo().is_some()) + usize::from(domain.hi().is_some());
    reach.int_ranges += usize::from(domain.int_range().is_ok());
}

/// `x`, of a point that fits where `fits`, counted where it lies against
/// `domain`'s sides.
fn count_position(domain: &ParamDomain, x: f64, fits: bool, reach: &mut Reach) {
    let (lo, hi) = (domain.lo(), domain.hi());
    if lo.is_none() && hi.is_none() {
        return;
    }
    let on = lo.into_iter().chain(hi).any(|side| side.value() == x);
    let outside = lo.is_some_and(|lo| x < lo.value()) || hi.is_some_and(|hi| x > hi.value());
    match (fits, on, outside) {
        (true, true, _) => reach.fitting_on_a_side += 1,
        (true, false, false) => reach.fitting_inside += 1,
        (false, _, true) => reach.not_fitting_outside += 1,
        _ => {}
    }
}

/// Each point that fits outside the contracted box `bx`; its finite sides
/// counted, and those of them on a side `table` does not give.
fn contraction_holds(
    part: &Part<'_>,
    bx: &[Interval],
    table: Option<&DomainTable>,
    points: &[Point<'_>],
    reach: &mut Reach,
) -> Vec<String> {
    let mut broken = Vec::new();
    for auto in numeric_autos(part) {
        let interval = bx[auto];
        let derived = table.and_then(|table| table.get(auto));
        for (finite, derived_side) in [
            (interval.lo().is_finite(), derived.and_then(ParamDomain::lo)),
            (interval.hi().is_finite(), derived.and_then(ParamDomain::hi)),
        ] {
            reach.contracted_sides += usize::from(finite);
            reach.contracted_only += usize::from(finite && derived_side.is_none());
        }
        let slot = part.design.unknowns[part.autos[auto]].slot;
        for point in points.iter().filter(|point| point.fits) {
            let Some(x) = point.si[auto] else { continue };
            if !interval.contains(x) {
                let why = format!(
                    "`{slot}` = {} lies outside the contracted box [{}, {}]",
                    bits(x),
                    bits(interval.lo()),
                    bits(interval.hi())
                );
                broken.push(at_point(part, point, &why));
            }
        }
    }
    broken
}

fn side(endpoint: &Endpoint) -> String {
    let kind = if endpoint.is_open() { "open" } else { "closed" };
    format!("{kind} {}", bits(endpoint.value()))
}

/// `x` with its bits, so that a rounding step shows.
fn bits(x: f64) -> String {
    format!("{x:e} ({:#018x})", x.to_bits())
}

/// How many representable steps lie between `x` and the side `at`, where
/// they are of one sign: a rounding step shows as a few.
fn apart(x: f64, at: f64) -> String {
    if x.is_sign_negative() != at.is_sign_negative() {
        return String::new();
    }
    let steps = x.to_bits().abs_diff(at.to_bits());
    format!(", {steps} representable steps away")
}
