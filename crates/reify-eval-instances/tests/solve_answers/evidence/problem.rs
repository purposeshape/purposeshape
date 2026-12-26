//! The problem side of a part as the contract states it: each unknown's
//! listed values, and each used term's writer, sense, dimension and the
//! part's unknowns its objective reads directly. The relation gives what
//! the owner's objective reads directly; for an objective held below it
//! gives nothing here, so that list is empty.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{HostAnswer, UnknownName};
use reify_eval_source::Sense as WrittenSense;

use crate::definition::{Listed, Sense, Sort, Term};
use crate::design::Literal;
use crate::evidence::read::Unjudged;
use crate::relation::Relations;
use crate::tolerance;
use crate::trials::TermAt;

/// A used term, with what the case and the trials say of it.
pub struct UsedTerm<'t> {
    pub at: &'t TermAt,
    pub writer: &'t InstancePath,
    pub owner: &'t InstancePath,
    /// The sense of the owner's own objective, as the case states it.
    pub goal_sense: Option<Sense>,
    /// The dimension of a value it took, as an opaque key.
    pub dimension: String,
}

/// The contract's `Term` for `used`, its direct readers as positions
/// among `part`; or why its sense cannot be read.
pub fn term(
    relations: &mut Relations,
    used: &UsedTerm,
    part: &[UnknownName],
) -> Result<Term, Unjudged> {
    let (sense, read_directly_by) = if used.at.instance == *used.owner {
        let reads = relations
            .owner_relation()
            .and_then(|relation| relation.objectives.get(used.at.objective).cloned())
            .map(|objective| objective.reads_directly.unknowns)
            .unwrap_or_default();
        let by = (0..part.len())
            .filter(|&p| reads.contains(&part[p]))
            .collect();
        let sense = used
            .goal_sense
            .ok_or_else(|| format!("the case states no sense for `{}`'s goal", used.owner))?;
        (sense, by)
    } else {
        (sense_below(relations, used.at)?, Vec::new())
    };
    Ok(Term {
        writer: used
            .writer
            .steps()
            .iter()
            .map(|step| format!("{step:?}"))
            .collect(),
        sense,
        dimension: used.dimension.clone(),
        read_directly_by,
    })
}

/// The sense of an objective held below the owner, as its holder's
/// problem in the `auto` form gives it.
fn sense_below(relations: &mut Relations, at: &TermAt) -> Result<Sense, Unjudged> {
    let problem = at
        .instance
        .then(PathStep::Problem)
        .unwrap_or_else(|error| panic!("`{}` has a problem: {error}", at.instance));
    let (host, loaded) = relations.host();
    let answer = host.answer(loaded, &problem);
    let sense = match &answer {
        Ok(HostAnswer::Problem(problem)) => problem.objectives.get(at.objective).map(|o| o.sense),
        _ => None,
    };
    match sense {
        Some(WrittenSense::Minimize) => Ok(Sense::Minimize),
        Some(WrittenSense::Maximize) => Ok(Sense::Maximize),
        None => Err(format!(
            "objective {} of `{}` has no sense in `{problem}`: {answer:?}",
            at.objective, at.instance
        )),
    }
}

/// The contract's `Listed` for one unknown's values: real where every
/// value is a length or a plain real, with the largest tolerance (`tolerance::of`) of any
/// of them; discrete otherwise.
pub fn listed(values: &[Literal]) -> Listed {
    let reals: Vec<f64> = values
        .iter()
        .filter_map(|value| match value {
            Literal::Mm(millimetres) => Some(millimetres * 0.001),
            Literal::Real(real) => Some(*real),
            _ => None,
        })
        .collect();
    if reals.len() == values.len() && !reals.is_empty() {
        let tolerance = values
            .iter()
            .filter_map(|value| tolerance::of(&value.value()))
            .fold(0.0, f64::max);
        return Listed {
            sort: Sort::Real,
            len: values.len(),
            reals,
            tolerance,
        };
    }
    Listed {
        sort: Sort::Discrete,
        len: values.len(),
        reals: Vec::new(),
        tolerance: 0.0,
    }
}
