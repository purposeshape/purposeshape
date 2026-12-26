//! Clause 1, the same measure: at every point, each constraint the flat
//! problem holds, evaluated by the solver's own arithmetic, gives what the
//! engine gives it under a trial of that point. Its verdict is satisfied
//! exactly where the solver accepts it; where the engine gives it a
//! measure, the flat constraint has as many comparisons and each
//! difference is the engine's to the bit, and the state the measure
//! implies is satisfied exactly where the solver accepts; where its verdict
//! is satisfied or violated, its measure is one, or "none" (no combination
//! of numeric comparisons); and the engine never reads it absent, where the
//! flat problem would enforce what the engine does not.

use std::collections::HashMap;

use reify_core::InstancePath;
use reify_eval_instances::{ImpliedState, MeasureAnswer};
use reify_ir::Value;

use crate::literal_form::LiteralForm;
use crate::part::Part;
use crate::reach::Reach;
use crate::solver::{self, same_value};
use crate::trials::{Seen, Trial};

/// Each disagreement at every point of `engine`, in the design's words;
/// what was compared counted in `reach`.
pub fn held(part: &Part<'_>, engine: &LiteralForm, reach: &mut Reach) -> Vec<String> {
    let mut broken = Vec::new();
    for (trial, measures) in engine.points() {
        let at = format!(
            "{} at {}",
            part.describe(),
            part.design.describe(&trial.combination)
        );
        broken.extend(
            at_point(part, trial, measures, reach)
                .into_iter()
                .map(|why| format!("{at}: {why}")),
        );
    }
    broken
}

fn at_point(
    part: &Part<'_>,
    trial: &Trial,
    measures: &HashMap<InstancePath, MeasureAnswer>,
    reach: &mut Reach,
) -> Vec<String> {
    let problem = part.problem();
    let point = part.point(trial);
    let values = solver::values_at(problem, &point);
    let mut broken: Vec<String> = solver::trial_values_disagree(problem, &point, &values)
        .into_iter()
        .collect();
    for constraint in problem.constraints() {
        let name = problem
            .constraint_name(&constraint.0)
            .expect("a flat problem names each constraint it holds");
        let at = part.at(&name.typed());
        let read = solver::read(problem, constraint, &values);
        let named = |why: String| format!("`{at}`: {why}");
        let Some(seen) = trial.verdicts.get(&at) else {
            broken.push(named("the trial found no such constraint".to_owned()));
            continue;
        };
        if *seen == Seen::Absent {
            broken.push(named(
                "the flat problem holds a constraint the engine reads absent".to_owned(),
            ));
            continue;
        }
        reach.verdicts += 1;
        if (*seen == Seen::Satisfied) != read.accepted {
            broken.push(named(format!(
                "the engine reads it {seen:?}; the solver accepts it: {}",
                read.accepted
            )));
        }
        match measures.get(&at) {
            Some(MeasureAnswer::Measure {
                differences,
                implies,
            }) => broken.extend(
                same_measure(&read, differences, *implies, reach)
                    .into_iter()
                    .map(named),
            ),
            Some(MeasureAnswer::None) => {}
            other if matches!(seen, Seen::Satisfied | Seen::Violated) => broken.push(named(
                format!("the engine reads it {seen:?}, but its measure answers {other:?}"),
            )),
            _ => {}
        }
    }
    broken
}

/// How the solver's reading `read` of a constraint differs from the
/// engine's measure, its `differences` and the state they `implies`.
fn same_measure(
    read: &solver::Read,
    differences: &[Value],
    implies: ImpliedState,
    reach: &mut Reach,
) -> Vec<String> {
    let Some(comparisons) = &read.comparisons else {
        return vec![
            "the engine measures it, but a leaf of the flat constraint is no comparison".to_owned(),
        ];
    };
    if comparisons.len() != differences.len() {
        return vec![format!(
            "the flat constraint has {} comparisons, the engine's measure {}",
            comparisons.len(),
            differences.len()
        )];
    }
    let mut broken = Vec::new();
    for (index, (comparison, engine)) in comparisons.iter().zip(differences).enumerate() {
        reach.comparisons += 1;
        let ours = comparison.difference();
        if !same_value(&ours, engine) {
            broken.push(format!(
                "comparison {index} ({:?} of {} and {}) differs by {ours} by the solver's \
                 arithmetic, {engine} by the engine",
                comparison.op, comparison.left, comparison.right
            ));
        }
    }
    if (implies == ImpliedState::Satisfied) != read.accepted {
        broken.push(format!(
            "the engine's measure implies {implies:?}; the solver accepts it: {}",
            read.accepted
        ));
    }
    broken
}
