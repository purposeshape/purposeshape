//! The limit chain (PRD 12.1 rule 3, leaf ξ₃): five host events drawn
//! after every other event of a case, so that a snapshot inherits across a
//! changed limit setting from one whose live request keeps a path the
//! change moves across that setting, and then across the change back
//! (contract 7.6). Each chain changes one setting, chosen from the latest
//! snapshot's reference so that it cuts a place the demand reaches: a
//! children failure on an ancestor would otherwise mask the depth failure
//! the census looks for.

use std::collections::BTreeSet;

use reify_eval_core::{Failure, Limit};

use super::case::{HostEvent, Then};
use super::design::{Inputs, Key, ModelPath, Val, bound};
use super::expected::{Expect, Expected};
use super::inherited_shapes::places_reached;
use super::reference::Reference;
use super::rng::XorShift64Star;

/// The chain on the latest snapshot `latest`, of `inputs`, whose
/// evaluations demand `demand`, the solve of a sibling instance among it:
/// an Evaluate of `demand` left live; an Edit from it lowering one setting
/// by one, so that a place it reaches comes to fail it; on that edit an
/// Evaluate of `demand` and that place, left live; an Edit from it raising
/// the setting to one the place passes, other than the latest snapshot's,
/// since equal inputs make that snapshot again, whose open index inherits
/// nothing; and on it an Evaluate of the same, left or ended.
pub fn draw(
    rng: &mut XorShift64Star,
    latest: usize,
    inputs: &Inputs,
    demand: Vec<ModelPath>,
) -> Vec<HostEvent> {
    let mut reference = Reference::new(inputs.clone());
    let cut = cut(rng, &mut reference, &demand);
    let (limit, place, passed) = match &cut {
        Some(Cut {
            limit,
            place,
            passed,
        }) => (*limit, Some(place.clone()), *passed),
        None => (Limit::Depth, None, 0),
    };
    let key = Key::Limit(limit);
    let setting = match inputs.get(&key) {
        Some(Val::Bound(setting)) => Some(*setting),
        _ => None,
    };
    let (lowered, raised) = match (&cut, setting) {
        (Some(_), Some(setting)) => (passed - 1, setting + 1),
        (Some(_), None) => (passed - 1, passed),
        (None, setting) => {
            let above = setting.map_or(64, |setting| setting + 1);
            (above, above + 1)
        }
    };
    let with_place: Vec<ModelPath> = demand.iter().cloned().chain(place).collect();
    let evaluate = |on, paths: &[ModelPath], then| HostEvent::Evaluate {
        on,
        paths: paths.to_vec(),
        budget: None,
        then,
    };
    let set = |from, setting| HostEvent::Edit {
        from,
        changes: vec![(key.clone(), Some(bound(setting)))],
    };
    let then = *rng.choose(&[Then::Leave, Then::End]);
    vec![
        evaluate(latest, &demand, Then::Leave),
        set(latest, lowered),
        evaluate(latest + 1, &with_place, Then::Leave),
        set(latest + 1, raised),
        evaluate(latest + 2, &with_place, then),
    ]
}

/// A setting to lower and the place that lowering it by one cuts: under
/// `limit`'s current setting, `place` passes with `passed` and fails with
/// one less.
struct Cut {
    limit: Limit,
    place: ModelPath,
    passed: u64,
}

/// The cut the chain makes, drawn between the depth and the children
/// setting where both have one: the deepest place `demand` reaches that
/// declares a node, below its root; or the node it reaches with the most
/// children, at least one, whose answer is no limit failure.
fn cut(rng: &mut XorShift64Star, reference: &mut Reference, demand: &[ModelPath]) -> Option<Cut> {
    let reached = places_reached(reference, demand);
    let deepest = deepest(reference, &reached);
    let fullest = fullest(reference, &reached);
    match (deepest, fullest) {
        (Some(deep), Some(full)) => Some(if rng.chance(1, 2) { deep } else { full }),
        (deep, full) => deep.or(full),
    }
}

/// How many steps below its root `path` is.
fn depth(path: &ModelPath) -> u64 {
    u64::try_from(path.steps.len()).expect("a path's depth fits in a u64")
}

/// The deepest of `reached` that declares a node, below its root: the
/// first in order among those as deep.
fn deepest(reference: &Reference, reached: &BTreeSet<ModelPath>) -> Option<Cut> {
    let declaring = reached
        .iter()
        .filter(|place| reference.declares_node(place) && depth(place) >= 1);
    let place = declaring.rev().max_by_key(|place| depth(place))?;
    Some(Cut {
        limit: Limit::Depth,
        passed: depth(place),
        place: place.clone(),
    })
}

/// The node among `reached` that declares the most children, at least
/// one, its answer no limit failure: the first in order among those that
/// declare as many.
fn fullest(reference: &mut Reference, reached: &BTreeSet<ModelPath>) -> Option<Cut> {
    let mut fullest: Option<(&ModelPath, u64)> = None;
    for place in reached {
        if !reference.declares_node(place) || is_limit_failure(reference.answer(place)) {
            continue;
        }
        let children = reference.children_declared(place);
        if children >= 1 && fullest.is_none_or(|(_, most)| children > most) {
            fullest = Some((place, children));
        }
    }
    let (place, children) = fullest?;
    Some(Cut {
        limit: Limit::ChildrenPerNode,
        place: place.clone(),
        passed: children,
    })
}

/// Whether `answer` is a failure a limit setting gives.
fn is_limit_failure<E>(answer: Result<Expected, E>) -> bool {
    matches!(
        answer,
        Ok(Expected {
            outcome: Expect::Failure(Failure::TooDeep { .. } | Failure::TooManyChildren { .. }),
            ..
        })
    )
}
