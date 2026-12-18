//! The limit chain (PRD 12.1 rule 3, leaf ξ₃): five host events drawn
//! after every other event of a case, so that a snapshot inherits across a
//! changed limit setting from one whose live request keeps a path the
//! change moves across that setting, and then across the change back
//! (contract 7.6). Each chain changes one setting, chosen so that lowering
//! it by one cuts a node the generator's drawn paths reach within the
//! latest snapshot's settings.
//!
//! The choice does not move with the solve or the warm feature, so that
//! turning either on leaves the chain as it was: it is searched among the
//! places the drawn paths reach, which no solve or warm node reads, in a
//! reference without the children setting, and a node's children are
//! compared with that setting with a solve group and a warm pair left out,
//! members more of the level they are drawn at.

use reify_eval_core::Limit;

use super::case::{HostEvent, Then};
use super::design::{Inputs, Key, ModelPath, Val, bound};
use super::expected::{Expect, Expected, Out};
use super::inherited_shapes::places_reached;
use super::reference::Reference;
use super::rng::XorShift64Star;
use super::slow_draws::is_slow_step;
use super::solve_draws::is_group_step;
use super::warm_draws::is_warm_step;

/// The chain on the latest snapshot `latest`, of `inputs`, whose
/// evaluations demand the generator's `drawn` paths and `instance_solve`,
/// the solve of a sibling instance: an Evaluate of them left live; an Edit
/// from it lowering one setting, by one where that cuts a node they reach;
/// on that edit an Evaluate of them and that node, left live; an Edit from
/// it raising the setting to one the node passes, other than the latest
/// snapshot's, since equal inputs make that snapshot again, whose open
/// index inherits nothing; and on it an Evaluate of the same, left or
/// ended.
pub fn draw(
    rng: &mut XorShift64Star,
    latest: usize,
    inputs: &Inputs,
    drawn: Vec<ModelPath>,
    instance_solve: Option<ModelPath>,
) -> Vec<HostEvent> {
    let change = match cut(rng, inputs, &drawn) {
        Some(cut) => cut.change(inputs),
        None => uncut(inputs),
    };
    let key = Key::Limit(change.limit);
    let demand: Vec<ModelPath> = drawn.into_iter().chain(instance_solve).collect();
    let with_place: Vec<ModelPath> = demand.iter().cloned().chain(change.place).collect();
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
        set(latest, change.lowered),
        evaluate(latest + 1, &with_place, Then::Leave),
        set(latest + 1, change.raised),
        evaluate(latest + 2, &with_place, then),
    ]
}

/// The setting the chain lowers and then raises, and the node lowering it
/// cuts, if any.
struct Change {
    limit: Limit,
    lowered: u64,
    raised: u64,
    place: Option<ModelPath>,
}

/// A setting to lower and the node that lowering it by one cuts: within
/// `limit`'s current setting, `place` passes with `passed`, at least one,
/// and fails with one less.
struct Cut {
    limit: Limit,
    place: ModelPath,
    passed: u64,
}

impl Cut {
    /// The setting lowered to one less than the node passes with, then
    /// raised to one more than it was, or, where there was none, to what
    /// the node passes with.
    fn change(self, inputs: &Inputs) -> Change {
        let raised = setting(inputs, self.limit).map_or(self.passed, |setting| setting + 1);
        Change {
            limit: self.limit,
            lowered: self.passed - 1,
            raised,
            place: Some(self.place),
        }
    }
}

/// Where no node is cut: the depth setting lowered by one, or, where there
/// is none, set to 0, which moves no node the drawn paths reach within it,
/// as none of those is below its root; then raised to one more than it
/// was, or to 1.
fn uncut(inputs: &Inputs) -> Change {
    let (lowered, raised) = match setting(inputs, Limit::Depth) {
        Some(setting) => {
            let lowered = setting.checked_sub(1);
            let lowered = lowered.expect("the generator draws no depth setting below 1");
            (lowered, setting + 1)
        }
        None => (0, 1),
    };
    Change {
        limit: Limit::Depth,
        lowered,
        raised,
        place: None,
    }
}

/// The current setting of `limit` in `inputs`, if any.
fn setting(inputs: &Inputs, limit: Limit) -> Option<u64> {
    match inputs.get(&Key::Limit(limit)) {
        Some(Val::Bound(setting)) => Some(*setting),
        _ => None,
    }
}

/// The cut the chain makes, drawn between the depth and the children
/// setting where both have one: the deepest node `drawn` reaches below its
/// root, within the depth setting; or the node it reaches with the most
/// children, at least one and within the children setting.
fn cut(rng: &mut XorShift64Star, inputs: &Inputs, drawn: &[ModelPath]) -> Option<Cut> {
    let mut reference = without_children_setting(inputs);
    let reached = places_reached(&mut reference, drawn);
    let nodes: Vec<&ModelPath> = reached
        .iter()
        .filter(|place| reference.declares_node(place))
        .collect();
    let children_setting = setting(inputs, Limit::ChildrenPerNode);
    match (
        deepest(&nodes),
        fullest(&mut reference, &nodes, children_setting),
    ) {
        (Some(deep), Some(full)) => Some(if rng.chance(1, 2) { deep } else { full }),
        (deep, full) => deep.or(full),
    }
}

/// A reference for `inputs` with the children setting removed: with solve
/// on, a solve group, one member more of the level it is drawn at, could
/// fail that level there and cut what it holds, moving the cut.
fn without_children_setting(inputs: &Inputs) -> Reference {
    let mut without = inputs.clone();
    without.remove(&Key::Limit(Limit::ChildrenPerNode));
    Reference::new(without)
}

/// How many steps below its root `path` is.
fn depth(path: &ModelPath) -> u64 {
    u64::try_from(path.steps.len()).expect("a path's depth fits in a u64")
}

/// The deepest of `nodes` below its root: the first in order among those
/// as deep.
fn deepest(nodes: &[&ModelPath]) -> Option<Cut> {
    let below_root = nodes.iter().filter(|place| depth(place) >= 1);
    let place = below_root.rev().max_by_key(|place| depth(place))?;
    Some(Cut {
        limit: Limit::Depth,
        passed: depth(place),
        place: (*place).clone(),
    })
}

/// The node among `nodes` that declares the most children, at least one
/// and no more than `setting` allows: the first in order among those that
/// declare as many.
fn fullest(reference: &mut Reference, nodes: &[&ModelPath], setting: Option<u64>) -> Option<Cut> {
    let mut fullest: Option<(&ModelPath, u64)> = None;
    for &place in nodes {
        let children = children(reference, place);
        let within = setting.is_none_or(|setting| children <= setting);
        if children >= 1 && within && fullest.is_none_or(|(_, most)| children > most) {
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

/// How many children the node at `place` declares in `reference`, a solve
/// group, a warm pair and slow draws among its members left out.
fn children(reference: &mut Reference, place: &ModelPath) -> u64 {
    let groups = match reference.answer(place) {
        Ok(Expected {
            outcome: Expect::Value(Out::Members(members)),
            ..
        }) => members
            .keys()
            .filter(|at| is_group_step(at) || is_warm_step(at) || is_slow_step(at))
            .count(),
        _ => 0,
    };
    let groups = u64::try_from(groups).expect("a count of members fits in a u64");
    reference.children_declared(place) - groups
}
