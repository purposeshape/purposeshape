//! The oracle: what a core on an empty store tells at each compared path
//! of a state of a family, worked out once per state.

use std::collections::BTreeMap;

use reify_eval_core::{Core, OutsideFailure, Path, Store};

use super::family::{Family, Resource, State, shown};
use super::probe::{Probed, Told, asked_in_turn};
use crate::sequences::seen::Seen;

/// What a core on an empty store tells at each compared path of a state,
/// in the order `Family::compared` gives them.
pub struct Fresh {
    /// Each path asked alone of a core of its own: the answers compared.
    pub alone: Vec<Told>,
    /// The paths asked in turn of one core, as a core holding results is
    /// asked: what it took to tell each, which a core holding results is
    /// held against.
    pub in_turn: Vec<Probed>,
}

/// The fresh answers of each state of `family` asked for so far, on cores
/// `make_core` builds.
pub struct FreshAnswers<'a> {
    family: &'a Family,
    make_core: &'a dyn Fn(Store) -> Core,
    paths: Vec<&'a Path>,
    of_state: BTreeMap<State, Fresh>,
}

impl<'a> FreshAnswers<'a> {
    pub fn new(family: &'a Family, make_core: &'a dyn Fn(Store) -> Core) -> Self {
        Self {
            family,
            make_core,
            paths: family.compared().collect(),
            of_state: BTreeMap::new(),
        }
    }

    /// What a core on an empty store tells at each path of `state`.
    pub fn of(&mut self, state: &State) -> &Fresh {
        let Self {
            family,
            make_core,
            paths,
            of_state,
        } = self;
        of_state.entry(state.clone()).or_insert_with(|| {
            let inputs = || family.inputs(state);
            let empty = || make_core(Store::default());
            let told_alone = |path| asked_in_turn(empty(), inputs(), &[path]).remove(0).told;
            let alone: Vec<_> = paths.iter().copied().map(told_alone).collect();
            refuse_a_missing_resource(family, paths, &alone);
            Fresh {
                alone,
                in_turn: asked_in_turn(empty(), inputs(), paths),
            }
        })
    }
}

/// Fails if a core on an empty store answers any of `paths`, as `alone`
/// tells it, pending for want of a resource: the family needs the
/// resource a `Resource` variant names, and without it would hold failure
/// against failure.
fn refuse_a_missing_resource(family: &Family, paths: &[&Path], alone: &[Told]) {
    for (path, told) in paths.iter().zip(alone) {
        if let Some(resource) = missing_resource(told) {
            let needed = match Resource::giving(resource) {
                Some(giving) => format!(
                    "the {} (Family::resource: Resource::{giving:?})",
                    giving.named()
                ),
                None => "a resource no Family::resource gives".to_owned(),
            };
            panic!(
                "{}: a core on an empty store answers {} pending for want of the resource \
                 {resource}; the family needs {needed}",
                family.name,
                shown(path)
            );
        }
    }
}

/// Whether a core `make_core` builds on an empty store answers any
/// compared path of any state of `family`, each asked alone, pending for
/// want of a resource: whether the family needs a resource those cores
/// lack.
pub fn needs_a_resource(family: &Family, make_core: &dyn Fn(Store) -> Core) -> bool {
    family.states().iter().any(|state| {
        family.compared().any(|path| {
            let core = make_core(Store::default());
            let told = asked_in_turn(core, family.inputs(state), &[path])
                .remove(0)
                .told;
            missing_resource(&told).is_some()
        })
    })
}

/// The resource `told` is pending for want of, if it is.
fn missing_resource(told: &Told) -> Option<&'static str> {
    match told {
        Told::Answer(Seen::Pending(OutsideFailure::NoResource { resource })) => Some(resource),
        _ => None,
    }
}
