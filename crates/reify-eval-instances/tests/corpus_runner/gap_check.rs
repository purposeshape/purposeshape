//! Whether a `gap` or an `affected_by` row is met (PRD solve-on-the-core
//! 5.3; shared rule 9: the leaf that builds an answer writes its
//! comparison; leaf γ₂ #11837). Neither is one answer's, as
//! `relation_check` compares `counts` and `ties` apart.
//!
//! An `affected_by` row on a place is met by the relation of the instance
//! holding the place, which that instance's `problem` carries: the unknowns
//! that can affect the place, as paths from the row's root, are the row's,
//! as sets. A place the relation does not list is a miss naming it. Every
//! such row in the corpus is at a root, so the comparison composes nothing
//! upward. A place below a root that an input reaches is a miss naming
//! that input, never a row met by default.
//!
//! A `gap` row on a constraint is met by where the host finds the verdict's
//! gap starts (`Host::gap`): the places, as paths from the root, are the
//! row's, as sets.

use reify_core::{InstancePath, PathElement, PathStep};
use reify_eval_instances::affect::Place;
use reify_eval_instances::{DemandError, GapAnswer, HostAnswer};

use crate::evaluate_step::Answers;
use crate::relation_check::{joined, listed, problem_of};
use crate::relation_forms::Gap;

/// The `problem` path an `affected_by` row at `path` reads: that of the
/// instance holding its place; none where `path` names no place a gap can
/// start at.
pub fn problem_path(path: &InstancePath) -> Option<InstancePath> {
    held(path).map(|(instance, _)| problem_of(&instance))
}

/// How the relation misses the `affected_by` row at `path`, which names
/// `unknowns`; none where it meets it.
pub fn affected_by_mismatch(
    path: &InstancePath,
    unknowns: &[InstancePath],
    answers: &Answers,
) -> Option<String> {
    let Some((instance, steps)) = held(path) else {
        return Some(format!("`{path}` names no place where a gap can start"));
    };
    let problem = problem_of(&instance);
    let relation = match answers.get(&problem) {
        Some(Ok(HostAnswer::Problem(answer))) => &answer.relation,
        other => return Some(format!("`{problem}` answered {other:?}")),
    };
    let Some(listed_place) = relation
        .places
        .iter()
        .find(|held| place_is(&held.place, &steps))
    else {
        return Some(format!(
            "the relation of `{problem}` lists no place `{path}`"
        ));
    };
    let affected_by = &listed_place.affected_by;
    if !affected_by.inputs.is_empty() {
        return Some(format!(
            "`{path}` is affected through its instance's inputs {:?}, which this comparison does \
             not compose upward",
            affected_by.inputs
        ));
    }
    let found: Vec<InstancePath> = affected_by
        .unknowns
        .iter()
        .map(|unknown| joined(&instance, &unknown.typed()))
        .collect();
    (!same_set(&found, unknowns)).then(|| {
        format!(
            "the relation of `{problem}` has `{path}` affected by {}, not {}",
            listed(&found),
            listed(unknowns)
        )
    })
}

/// How the host's `answer` to where the gap of the verdict at `path`
/// starts misses the `gap` row `gap`; none where it meets it.
pub fn gap_mismatch(
    path: &InstancePath,
    gap: &Gap,
    answer: &Result<Option<GapAnswer>, DemandError>,
) -> Option<String> {
    let Ok(Some(found)) = answer else {
        return Some(format!(
            "expected the gap of `{path}` to start at {}, answered {answer:?}",
            listed(&gap.starts_at)
        ));
    };
    let root = InstancePath::from_steps(path.root().clone(), Vec::new())
        .unwrap_or_else(|error| panic!("`{path}`'s root is a path: {error}"));
    let starts: Vec<InstancePath> = found
        .starts_at
        .iter()
        .map(|steps| joined(&root, steps))
        .collect();
    (!same_set(&starts, &gap.starts_at)).then(|| {
        format!(
            "the gap of `{path}` starts at {}, not {}",
            listed(&starts),
            listed(&gap.starts_at)
        )
    })
}

/// The instance holding the place `path` names, and the place's steps
/// below it: a member, an unknown with no name or a constraint, one step;
/// an element of a list collection read by index, a forall block's
/// constraint about one element, or a constraint written in braces, two; and
/// such a block's written in braces, three.
fn held(path: &InstancePath) -> Option<(InstancePath, Vec<PathStep>)> {
    let steps = path.steps();
    let below = match steps {
        [
            ..,
            PathStep::Braces,
            PathStep::Constraint(_),
            PathStep::Element(_),
        ] => 3,
        [.., PathStep::Braces, PathStep::Constraint(_)]
        | [.., PathStep::Constraint(_), PathStep::Element(_)]
        | [
            ..,
            PathStep::Member(_),
            PathStep::Element(PathElement::Index(_)),
        ] => 2,
        [
            ..,
            PathStep::Member(_) | PathStep::Constraint(_) | PathStep::Auto(_),
        ] => 1,
        _ => return None,
    };
    let (instance, place) = steps.split_at(steps.len() - below);
    let instance = InstancePath::from_steps(path.root().clone(), instance.to_vec()).ok()?;
    Some((instance, place.to_vec()))
}

/// Whether the relation's `place` is the one at `steps` below its instance:
/// a forall block's verdict on a keyed entry is that entry's place, and on
/// any other element the block's.
fn place_is(place: &Place, steps: &[PathStep]) -> bool {
    match (place, steps) {
        (Place::Member(name), [PathStep::Member(at)]) => name == at,
        (Place::Element(name), [PathStep::Member(at), PathStep::Element(_)]) => name == at,
        (
            Place::Constraint(name),
            [
                block @ ..,
                PathStep::Element(PathElement::Index(_) | PathElement::SetMember(_)),
            ],
        ) => name.typed() == block,
        (Place::Constraint(name), steps) => name.typed() == steps,
        (Place::Auto(site), [PathStep::Auto(at)]) => site == at,
        _ => false,
    }
}

/// Whether `a` and `b` hold the same paths, each once.
fn same_set(a: &[InstancePath], b: &[InstancePath]) -> bool {
    once_each(a) && once_each(b) && a.len() == b.len() && a.iter().all(|path| b.contains(path))
}

/// Whether no path is in `paths` twice.
fn once_each(paths: &[InstancePath]) -> bool {
    paths
        .iter()
        .enumerate()
        .all(|(i, path)| !paths[..i].contains(path))
}
