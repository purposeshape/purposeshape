//! The judge's first stage: what the engine says of every point of a
//! design's grid, each a fresh host given the source with a literal
//! written in each slot of the owner's unknowns (the sibling check's
//! trials, `trials::worked_out_asking`), and there, in the same load, each
//! constraint's measure (`Host::measure`). A measure that cannot be asked
//! is a failure of the walk of that design. Nothing here reads a flat
//! problem.

use std::collections::HashMap;

use reify_core::InstancePath;
use reify_eval_instances::{Host, Loaded, MeasureAnswer};

use crate::design::Design;
use crate::trials::{Trial, Trials, worked_out_asking};

/// Each constraint's measure at one point.
pub type Measures = HashMap<InstancePath, MeasureAnswer>;

/// Every point of a design worked out by the engine.
pub struct LiteralForm {
    pub trials: Trials,
    /// Each trial's measures, by constraint, parallel to `trials.trials`.
    measures: Vec<Measures>,
}

impl LiteralForm {
    /// Every point of `design`; or why one could not be worked out, or a
    /// measure could not be asked at it.
    pub fn worked_out(design: &Design) -> Result<Self, String> {
        let (trials, asked) = worked_out_asking(design, measured)?;
        let measures = trials
            .trials
            .iter()
            .zip(asked)
            .map(|(trial, measures)| {
                measures.map_err(|why| format!("at {}: {why}", design.describe(&trial.combination)))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { trials, measures })
    }

    /// Each trial with its measures.
    pub fn points(&self) -> impl Iterator<Item = (&Trial, &Measures)> {
        self.trials.trials.iter().zip(&self.measures)
    }

    /// The measures at the point of `trial`, one of its trials.
    ///
    /// # Panics
    ///
    /// If `trial` is not one of its trials.
    pub fn measures_at(&self, trial: &Trial) -> &Measures {
        self.points()
            .find(|(each, _)| each.combination == trial.combination)
            .map(|(_, measures)| measures)
            .expect("a trial of the literal form has its measures")
    }
}

fn measured(
    host: &mut Host,
    loaded: &Loaded,
    constraints: &[InstancePath],
) -> Result<Measures, String> {
    constraints
        .iter()
        .map(|constraint| {
            host.measure(loaded, constraint)
                .map(|answer| (constraint.clone(), answer))
                .map_err(|error| {
                    format!("the measure of `{constraint}` cannot be asked: {error:?}")
                })
        })
        .collect()
}
