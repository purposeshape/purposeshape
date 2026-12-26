//! The judge's first stage: what the engine says of every point of a
//! design's grid, each a fresh host given the source with a literal
//! written in each slot of the owner's unknowns (the sibling check's
//! trials, `trials::worked_out_asking`), and there, in the same load, each
//! constraint's measure (`Host::measure`). Nothing here reads a flat
//! problem.

use std::collections::HashMap;

use reify_core::InstancePath;
use reify_eval_instances::{Host, Loaded, MeasureAnswer};

use crate::design::Design;
use crate::trials::{Trial, Trials, worked_out_asking};

/// Every point of a design worked out by the engine.
pub struct LiteralForm {
    pub trials: Trials,
    /// Each trial's measures, by constraint, parallel to `trials.trials`.
    measures: Vec<HashMap<InstancePath, MeasureAnswer>>,
}

impl LiteralForm {
    /// Every point of `design`; or why one could not be worked out.
    pub fn worked_out(design: &Design) -> Result<Self, String> {
        let (trials, measures) = worked_out_asking(design, measured)?;
        Ok(Self { trials, measures })
    }

    /// Each trial with its measures.
    pub fn points(&self) -> impl Iterator<Item = (&Trial, &HashMap<InstancePath, MeasureAnswer>)> {
        self.trials.trials.iter().zip(&self.measures)
    }
}

fn measured(
    host: &mut Host,
    loaded: &Loaded,
    constraints: &[InstancePath],
) -> HashMap<InstancePath, MeasureAnswer> {
    constraints
        .iter()
        .filter_map(|constraint| {
            let answer = host.measure(loaded, constraint).ok()?;
            Some((constraint.clone(), answer))
        })
        .collect()
}
