//! The judge's second stage: clause 1 held against the trial the probe
//! opened as the reference opens one, each comparison's two sides the
//! engine's to the bit; and the two judges, that trial and the literal
//! form on a fresh host, compared on the flat problem's constraints, a
//! difference between them reported under its own heading. A group's part
//! is walked at exactly every combination of its unknowns' lists, each a
//! point the literal form worked out.

use reify_eval_instances::trial_walk::{Measure, Seen as Walked, VerdictSeen};
use reify_eval_instances::{Comparison, ImpliedState, MeasureAnswer, MeasureTree};
use reify_expr::kleene::KBool;

use crate::literal_form::LiteralForm;
use crate::part::Part;
use crate::probe::WalkedPoint;
use crate::reach::Reach;
use crate::solver::{self, same_value};
use crate::trials::Seen;

/// What holding the trial side found: clause 1 broken against the trial,
/// and the two judges differing.
#[derive(Default)]
pub struct TrialSide {
    pub broken: Vec<String>,
    pub judges_differ: Vec<String>,
}

/// Clause 1 at each walked point of `part`, and the two judges compared
/// there; and how the walked points differ from every combination of its
/// unknowns' lists.
pub fn held(part: &Part<'_>, engine: &LiteralForm, reach: &mut Reach) -> TrialSide {
    let mut side = TrialSide {
        broken: walked_as_listed(part, engine),
        judges_differ: Vec::new(),
    };
    for point in part.walked {
        let indices = &point.indices;
        let at = format!("{} at {}", part.describe(), part.describe_indices(indices));
        reach.trial_points += 1;
        for (why, judges) in at_point(part, indices, point, engine, reach) {
            let line = format!("{at}: {why}");
            match judges {
                true => side.judges_differ.push(line),
                false => side.broken.push(line),
            }
        }
    }
    side
}

/// How the probe's walked points of `part` differ from what a group's part
/// is walked at: exactly as many as the product of its unknowns' lists'
/// lengths, each a point the literal form worked out.
fn walked_as_listed(part: &Part<'_>, engine: &LiteralForm) -> Vec<String> {
    if part.short_of_group {
        return Vec::new();
    }
    let listed: usize = part
        .autos
        .iter()
        .map(|&unknown| part.design.unknowns[unknown].values.len())
        .product();
    let mut broken = Vec::new();
    if part.walked.len() != listed {
        broken.push(format!(
            "{}: the probe walked it at {} points, where its unknowns' lists make {listed}",
            part.describe(),
            part.walked.len()
        ));
    }
    for point in part.walked {
        if !engine
            .trials
            .trials
            .iter()
            .any(|trial| part.agrees(trial, &point.indices))
        {
            broken.push(format!(
                "{} at {}: the probe walked it at a point the literal form did not work out",
                part.describe(),
                part.describe_indices(&point.indices)
            ));
        }
    }
    broken
}

/// Each disagreement at one walked point, marked where it is between the
/// two judges rather than between the trial and the flat problem.
fn at_point(
    part: &Part<'_>,
    indices: &[usize],
    point: &WalkedPoint,
    engine: &LiteralForm,
    reach: &mut Reach,
) -> Vec<(String, bool)> {
    let problem = part.problem();
    let values = solver::values_at(problem, &part.point_at(indices));
    let mut found = Vec::new();
    for constraint in problem.constraints() {
        let name = problem
            .constraint_name(&constraint.0)
            .expect("a flat problem names each constraint it holds");
        let path = part.at(&name.typed());
        let named = |why: String| format!("`{path}`: {why}");
        let Some(verdict) = point
            .verdicts
            .iter()
            .map(|walked| &walked.seen)
            .find(|verdict| verdict.constraint == *name)
        else {
            found.push((
                named("the trial's walk read no verdict of it".to_owned()),
                false,
            ));
            continue;
        };
        let read = solver::read(problem, constraint, &values);
        found.extend(
            against_trial(&read, verdict, reach)
                .into_iter()
                .map(|why| (named(why), false)),
        );
        for (trial, measures) in engine.points() {
            if !part.agrees(trial, indices) {
                continue;
            }
            reach.judges_compared += 1;
            let literal = trial.verdicts.get(&path);
            let measure = measures.get(&path);
            found.extend(
                judges_differ(verdict, literal, measure)
                    .into_iter()
                    .map(|why| {
                        (
                            named(format!(
                                "{why} (literal form at {})",
                                part.design.describe(&trial.combination)
                            )),
                            true,
                        )
                    }),
            );
        }
    }
    found
}

/// How the trial's `verdict` of a constraint differs from the solver's
/// reading `read` of it.
fn against_trial(read: &solver::Read, verdict: &VerdictSeen, reach: &mut Reach) -> Vec<String> {
    if verdict.seen == Walked::Absent {
        return vec!["the flat problem holds a constraint the trial reads absent".to_owned()];
    }
    let mut broken = Vec::new();
    if (verdict.seen == Walked::Satisfied) != read.accepted {
        broken.push(format!(
            "the trial reads it {:?}; the solver accepts it: {}",
            verdict.seen, read.accepted
        ));
    }
    let Some(Measure::Of(tree)) = &verdict.measure else {
        return broken;
    };
    let Some(ours) = &read.comparisons else {
        broken.push(
            "the trial measures it, but a leaf of the flat constraint is no comparison".to_owned(),
        );
        return broken;
    };
    let theirs = tree.comparisons();
    if ours.len() != theirs.len() {
        broken.push(format!(
            "the flat constraint has {} comparisons, the trial's measure {}",
            ours.len(),
            theirs.len()
        ));
        return broken;
    }
    for (index, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        reach.trial_sides += 1;
        if !same_sides(ours, theirs) {
            broken.push(format!(
                "comparison {index} is {:?} of {} and {} by the solver's arithmetic, {:?} of {} \
                 and {} under the trial",
                ours.op, ours.left, ours.right, theirs.op, theirs.left, theirs.right
            ));
        }
    }
    if (tree.state() == KBool::True) != read.accepted {
        broken.push(format!(
            "the trial's measure implies {:?}; the solver accepts it: {}",
            tree.state(),
            read.accepted
        ));
    }
    broken
}

fn same_sides(one: &Comparison, other: &Comparison) -> bool {
    one.op == other.op && same_value(&one.left, &other.left) && same_value(&one.right, &other.right)
}

/// How the trial's `verdict` differs from the literal form's state
/// `literal` and measure `measure` of the same constraint at the same
/// point.
fn judges_differ(
    verdict: &VerdictSeen,
    literal: Option<&Seen>,
    measure: Option<&MeasureAnswer>,
) -> Vec<String> {
    let mut differ = Vec::new();
    let state = state_of(&verdict.seen);
    if literal != Some(&state) {
        differ.push(format!(
            "the trial reads it {:?}, the literal form {literal:?}",
            verdict.seen
        ));
    }
    let tree = match &verdict.measure {
        Some(Measure::Of(tree)) => Some(tree),
        _ => None,
    };
    match (tree, measure) {
        (
            Some(tree),
            Some(MeasureAnswer::Measure {
                differences,
                implies,
            }),
        ) => {
            differ.extend(measures_differ(tree, differences, *implies));
        }
        (None, Some(MeasureAnswer::Measure { .. })) => {
            differ.push("the literal form measures it, the trial does not".to_owned());
        }
        (Some(_), _) => differ.push(format!(
            "the trial measures it, the literal form answers {measure:?}"
        )),
        (None, _) => {}
    }
    differ
}

fn measures_differ(
    tree: &MeasureTree,
    differences: &[reify_ir::Value],
    implies: ImpliedState,
) -> Vec<String> {
    let theirs: Vec<reify_ir::Value> = tree.comparisons().iter().map(|c| c.difference()).collect();
    let mut differ = Vec::new();
    if theirs.len() != differences.len()
        || theirs
            .iter()
            .zip(differences)
            .any(|(one, other)| !same_value(one, other))
    {
        differ.push(format!(
            "the trial's differences are {}, the literal form's {}",
            listed(&theirs),
            listed(differences)
        ));
    }
    let implied = match tree.state() {
        KBool::True => ImpliedState::Satisfied,
        KBool::False => ImpliedState::Violated,
        KBool::Undef => ImpliedState::Undetermined,
    };
    if implied != implies {
        differ.push(format!(
            "the trial's measure implies {implied:?}, the literal form's {implies:?}"
        ));
    }
    differ
}

fn listed(values: &[reify_ir::Value]) -> String {
    let each: Vec<String> = values.iter().map(ToString::to_string).collect();
    format!("[{}]", each.join(", "))
}

/// The trial's state of a verdict in the literal form's words.
fn state_of(seen: &Walked) -> Seen {
    match seen {
        Walked::Satisfied => Seen::Satisfied,
        Walked::Violated => Seen::Violated,
        Walked::Undetermined { .. } => Seen::Undetermined,
        Walked::Absent => Seen::Absent,
        Walked::PresenceUndetermined(_) => Seen::PresenceUndetermined,
        Walked::Failed(failed) => Seen::Other(format!("{failed:?}")),
    }
}
