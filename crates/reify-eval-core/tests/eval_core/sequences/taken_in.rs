//! What a view-opener took in before its first view: "decided when it
//! opens its first view, by what it has taken in: its declaration and
//! every read before that view" (contract 6). Read off the reference's
//! trace of the reference the opener ran in, not off the reference's
//! levels, so it shares no rule with the core: a backward walk from the
//! opener over what declared each node and what each node's work reached,
//! collecting each view-opener it meets and walking no further past one.
//! An opener's reads through its views are filed in its trials, so what
//! its own work reached here is what it read before its view.

use std::collections::BTreeSet;

use super::dependence::Trace;
use super::design::{ModelPath, ToyKind};
use super::reference::Reference;

/// The view-openers (solves and probes) whose answers the view-opener at
/// `opener`, which ran in `reference`, took in before its first view.
pub fn taken_in(reference: &Reference, opener: &ModelPath) -> BTreeSet<ModelPath> {
    let mut walk = Walk {
        reference,
        seen: BTreeSet::from([opener.clone()]),
        met: BTreeSet::new(),
    };
    walk.work(opener);
    walk.met
}

/// A backward walk over the trace of `reference`: the nodes it has seen,
/// and the view-openers it met.
struct Walk<'r> {
    reference: &'r Reference,
    seen: BTreeSet<ModelPath>,
    met: BTreeSet<ModelPath>,
}

impl<'r> Walk<'r> {
    /// Walks back from the node at `path`: a view-opener is met there and
    /// the walk goes no further; any other node, back over its work.
    fn node(&mut self, path: &ModelPath) {
        if !self.seen.insert(path.clone()) {
            return;
        }
        let declared = self.reference.declared(path).map(|decl| decl.kind);
        if matches!(declared, Some(ToyKind::Solve(_) | ToyKind::Probe)) {
            self.met.insert(path.clone());
            return;
        }
        self.work(path);
    }

    /// Walks back over what the node at `path` worked from: its
    /// declaration, the places its work reached, and the declarations of
    /// the declarers its passed bindings were read through.
    fn work(&mut self, path: &ModelPath) {
        let reference: &'r Reference = self.reference;
        self.declaration(path);
        for place in reference.places_reached(path) {
            self.node(place);
        }
        for declarer in reference.read_through(path) {
            self.declaration(declarer);
        }
    }

    /// Walks back over what declared the node at `path`: the run of the
    /// call that declared it, up to that declaration, or else its parent,
    /// whose answer declared it.
    fn declaration(&mut self, path: &ModelPath) {
        let reference: &'r Reference = self.reference;
        match reference.declaring_run(path) {
            Some((call, reached_before)) => {
                self.declaration(call);
                for place in reference.places_reached(call).take(reached_before) {
                    self.node(place);
                }
            }
            None => {
                if let Some((parent, _)) = path.parent() {
                    self.node(&parent);
                }
            }
        }
    }
}

mod tests {
    use std::collections::BTreeSet;

    use super::super::design::{index, step};
    use super::super::reference::Reference;
    use super::super::under_probe::{group_inputs, group_members, p, s2, s3, three_views};
    use super::super::under_r::{at, probed, r};
    use super::taken_in;

    #[test]
    fn at_top_level_an_element_s_solve_took_in_the_outer_solve_and_the_others_nothing() {
        let mut reference = Reference::new(r(group_members(false), group_inputs(false)));
        let element = at(&["elems"]).child(index(0));
        for asked in [at(&["solve"]), element.child(step("m")), at(&["d", "k"])] {
            reference.answer(&asked).expect("the design is valid");
        }
        assert_eq!(
            taken_in(&reference, &element.child(step("inner"))),
            BTreeSet::from([at(&["solve"])]),
            "its collection's count reads the outer solve's solved part"
        );
        assert_eq!(taken_in(&reference, &at(&["d", "inner"])), BTreeSet::new());
        assert_eq!(taken_in(&reference, &at(&["solve"])), BTreeSet::new());
    }

    #[test]
    fn under_the_probe_s_trial_s3_took_in_s2_and_the_probe_took_in_nothing() {
        let reference = probed(&three_views(false), &p());
        let trials = reference.trials(&p());
        let first = trials.first().expect("the probe ran a trial");
        assert_eq!(taken_in(first.reference(), &s3()), BTreeSet::from([s2()]));
        assert_eq!(taken_in(&reference, &p()), BTreeSet::new());
    }
}
