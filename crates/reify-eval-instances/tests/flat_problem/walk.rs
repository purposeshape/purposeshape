//! One case walked: the probe's parts, the engine's points, and the three
//! clauses held of each part at every point, clause 1 against both judges.

use reify_eval_instances::flat_problem::FlatFailed;

use crate::case::Case;
use crate::literal_form::LiteralForm;
use crate::part::Part;
use crate::probe::{PartBuilt, probed};
use crate::reach::Reach;
use crate::{accounted, bounds_hold, same_measure, trial_side};

/// What walking one case found.
pub struct Walked {
    pub design: String,
    /// The case could not be walked: a fault of the design or of the
    /// crates, never a verdict on the flat problem.
    pub fault: Option<String>,
    /// Each claim broken, in the design's words.
    pub broken: Vec<String>,
    /// Each difference between the trial and the literal form: not this
    /// check's property, but a failure all the same.
    pub judges_differ: Vec<String>,
    pub reach: Reach,
}

pub fn walked(case: &Case) -> Walked {
    let mut walked = Walked {
        design: case.design.name.clone(),
        fault: None,
        broken: Vec::new(),
        judges_differ: Vec::new(),
        reach: Reach::default(),
    };
    let built = probed(&case.design)
        .and_then(|report| LiteralForm::worked_out(&case.design).map(|engine| (report, engine)));
    let (report, engine) = match built {
        Ok(built) => built,
        Err(why) => {
            walked.fault = Some(why);
            return walked;
        }
    };
    let mut reported: Vec<Vec<&'static str>> = Vec::new();
    for built in &report.parts {
        match part_walked(case, built, &engine, &mut walked.reach) {
            Ok(part) => {
                reported.push(part.slots);
                walked.broken.extend(part.broken);
                walked.judges_differ.extend(part.judges_differ);
            }
            Err(why) => walked.broken.push(why),
        }
    }
    for stated in case.stated_parts() {
        if !reported
            .iter()
            .any(|slots| crate::case::same_slots(slots, &stated.part))
        {
            walked.broken.push(format!(
                "the design states the part {:?}, which the probe did not build",
                stated.part
            ));
        }
    }
    walked
}

/// One part walked: its slots, each claim it breaks, and each difference
/// between the two judges.
struct PartWalked {
    slots: Vec<&'static str>,
    broken: Vec<String>,
    judges_differ: Vec<String>,
}

/// The part `built` walked; or why it could not be read.
fn part_walked(
    case: &Case,
    built: &PartBuilt,
    engine: &LiteralForm,
    reach: &mut Reach,
) -> Result<PartWalked, String> {
    let flat = match &built.flat {
        Ok(flat) => flat,
        Err(failed) => return Err(failed_part(built, failed)),
    };
    let part = Part::of(&case.design, built, flat)
        .map_err(|why| format!("the part {:?}: {why}", built.unknowns))?;
    reach.parts += 1;
    reach.short_of_group += usize::from(part.short_of_group);
    reach.parts_of_three += usize::from(part.autos.len() == 3);
    reach.dependent_cells += part.problem().dependent_cells().len();
    reach.value_places += part.problem().values().iter().count();
    reach.functions += part.problem().functions().len();
    let slots = part.slots();
    let stated = case.of_part(&slots);
    let mut broken = same_measure::held(&part, engine, reach);
    broken.extend(accounted::lost(&part, engine, reach));
    broken.extend(accounted::as_stated(&part, stated.as_ref(), reach));
    broken.extend(bounds_hold::held(&part, &engine.trials, reach));
    let trial = trial_side::held(&part, engine, reach);
    broken.extend(trial.broken);
    Ok(PartWalked {
        slots,
        broken,
        judges_differ: trial.judges_differ,
    })
}

fn failed_part(built: &PartBuilt, failed: &FlatFailed) -> String {
    let unknowns: Vec<_> = built.unknowns.iter().map(|name| name.typed()).collect();
    match failed {
        FlatFailed::Unresolved { .. } | FlatFailed::ClashingFunctions { .. } => {
            format!("the part {unknowns:?}: the module's own defect: {failed:?}")
        }
        FlatFailed::Read(_) | FlatFailed::Untyped { .. } => {
            format!(
                "the part {unknowns:?}: no flat problem, which the design does not state: {failed:?}"
            )
        }
    }
}
