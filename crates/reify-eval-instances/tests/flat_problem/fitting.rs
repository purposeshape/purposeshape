//! Which points of the grid clause 3 holds to the bounds: those that fit.
//! A point fits where every constraint the flat problem holds is satisfied
//! in the literal form, or is one the trial the probe walked the part at
//! there leaves out: undetermined, or of undetermined presence, with a gap
//! no start of which the walk says the part can affect
//! (`Walked::part_can_affect`). That is the solve's acceptance's rule for
//! that one kind of verdict (reify-eval-solve `acceptance.rs`, "left
//! out"), taken from the walk's own answers; the inner decision at a start,
//! structure reads and failed verdicts are not judged, so a point they
//! would turn down is still held to the bounds, which only makes the claim
//! stronger. A part short of its group is walked by no trial: there, every
//! constraint must be satisfied.
//!
//! Each point carries each numeric auto's value as a number in SI (an
//! `Int` as itself and as a number, a `Real` as its number); an `Int` or
//! scalar auto whose value gives none is a broken claim.

use reify_core::Type;
use reify_eval_instances::ConstraintName;
use reify_eval_instances::trial_walk::Seen as Walked;
use reify_ir::Value;

use crate::part::Part;
use crate::probe::WalkedPoint;
use crate::reach::Reach;
use crate::trials::{Seen, Trial, Trials};

/// A point of the grid read against the bounds.
pub struct Point<'t> {
    pub trial: &'t Trial,
    pub fits: bool,
    /// Each auto's value as a number in SI; none for an auto that is not
    /// numeric, or whose value gives none.
    pub numbers: Vec<Option<f64>>,
    /// Each `Int` auto's value; none for any other.
    pub integers: Vec<Option<i64>>,
}

impl Point<'_> {
    /// The point in words, of the part `part`.
    pub fn described(&self, part: &Part<'_>) -> String {
        format!(
            "{} at {}",
            part.describe(),
            part.design.describe(&self.trial.combination)
        )
    }
}

/// Every point of `trials` read for `part`, the pairs that fit through a
/// constraint the trial leaves out counted in `reach`; and each numeric
/// auto whose value gives no number there, in the design's words.
pub fn points<'t>(
    part: &Part<'_>,
    trials: &'t Trials,
    reach: &mut Reach,
) -> (Vec<Point<'t>>, Vec<String>) {
    let mut broken = Vec::new();
    let autos = part.problem().autos();
    let points = trials
        .trials
        .iter()
        .map(|trial| {
            let values = part.point(trial);
            let mut numbers = Vec::new();
            let mut integers = Vec::new();
            for (auto, value) in values.iter().enumerate() {
                let (number, integer) = match (&autos[auto].param_type, value) {
                    (Type::Int, Value::Int(n)) => (Some(*n as f64), Some(*n)),
                    (Type::Scalar { .. }, Value::Scalar { si_value, .. }) => {
                        (Some(*si_value), None)
                    }
                    (Type::Scalar { dimension }, Value::Real(real))
                        if dimension.is_dimensionless() =>
                    {
                        (Some(*real), None)
                    }
                    (Type::Int | Type::Scalar { .. }, other) => {
                        broken.push(format!(
                            "{} at {}: `{}` of type {:?} is given {other}, which is no number of \
                             its type",
                            part.describe(),
                            part.design.describe(&trial.combination),
                            part.design.unknowns[part.autos[auto]].slot,
                            autos[auto].param_type
                        ));
                        (None, None)
                    }
                    _ => (None, None),
                };
                numbers.push(number);
                integers.push(integer);
            }
            Point {
                trial,
                fits: fits(part, trial, reach),
                numbers,
                integers,
            }
        })
        .collect();
    (points, broken)
}

/// The autos of an integer or scalar type, the only ones a bound is
/// claimed of.
pub fn numeric_autos(part: &Part<'_>) -> Vec<usize> {
    let autos = part.problem().autos();
    (0..autos.len())
        .filter(|&auto| matches!(autos[auto].param_type, Type::Int | Type::Scalar { .. }))
        .collect()
}

/// Whether `trial` fits: every constraint the flat problem holds satisfied
/// there, or left out by the trial the probe walked the part at there;
/// where it fits, each constraint so left out counted.
fn fits(part: &Part<'_>, trial: &Trial, reach: &mut Reach) -> bool {
    let walked = part.walked_at(trial);
    let mut left_out = 0;
    for name in part.flat.plain() {
        if trial.verdicts.get(&part.at(&name.typed())) == Some(&Seen::Satisfied) {
            continue;
        }
        if walked.is_some_and(|point| left_out_by_the_trial(point, name)) {
            left_out += 1;
            continue;
        }
        return false;
    }
    reach.left_out_by_the_trial += left_out;
    true
}

/// Whether the acceptance leaves out the verdict of `constraint` that the
/// trial `point` read: undetermined, or of undetermined presence, with a
/// gap no start of which the part can affect.
fn left_out_by_the_trial(point: &WalkedPoint, constraint: &ConstraintName) -> bool {
    point.verdicts.iter().any(|verdict| {
        verdict.seen.constraint == *constraint
            && matches!(
                verdict.seen.seen,
                Walked::Undetermined { .. } | Walked::PresenceUndetermined(_)
            )
            && verdict.part_can_affect_its_gap == Some(false)
    })
}
