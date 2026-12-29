//! The generator's three-level feature: a root of its own holding a probe
//! (`crate::probe`) over n, a cell over the probe, and a collection
//! counting n whose element is a scope over a nested group of solves
//! (`nested_draws`). Under each trial of the probe the group's outer solve
//! follows the trial, and the solve of each element of its own collection
//! follows the outer solve's trials in turn: a view opened inside two
//! views (contract 6). The solve of the group's scope that reads nothing of
//! the outer unknown follows the probe's trial only, so the outer solve's
//! trials defer it to the probe's: deferred from inside two views. Read
//! straight under the probe's trial, an element's solve takes the outer
//! solve's answer in before its own view. With cycles on, at times the
//! group also holds the pair of solves reading each other's unknowns,
//! which loop under the probe's trial. Every place a view of the feature
//! supposes reads its opener (`requirement`).
//!
//! It draws from a stream of its own, its group from another, and names
//! its inputs apart from every other input, so turning the feature on
//! leaves every other feature's draws as they were. An edit may redraw the
//! probe's problem or make the group's own edit.

use std::collections::BTreeSet;

use reify_eval_core::Step;

use super::design::{
    Inputs, Key, ModelPath, Part, Val, cell, collection, declaration, declarer, index, input,
    members, named, path, probe, problem, root, scope, step,
};
use super::nested_draws::NestedDraws;
use super::rng::XorShift64Star;

/// What the three-level stream's seed is the case seed mixed with: apart
/// from every other feature's stream.
const THREE_LEVEL_STREAM: u64 = 0x3E7E_1EBE_1500_3E7E;

/// What the stream of the three-level group's draws is the case seed mixed
/// with: apart from lambda's group's and every other stream.
const GROUP_STREAM: u64 = 0x6E57_3E7E_6E57_3E7E;

/// What every input the three-level feature makes is named from.
const PREFIX: &str = "three.";

/// What every input of the three-level group is named from: apart from the
/// feature's other inputs.
const GROUP_PREFIX: &str = "three.group.";

/// The root the three-level probe is declared under, apart from the
/// generator's roots.
const THREE_LEVEL_ROOT: &str = "three_levels";

/// The members input of the three-level root.
const AT_ROOT: &str = "three.at_root";

/// Whether `root` is the root the three-level probe is declared under.
pub fn is_three_level_root(root: &str) -> bool {
    root == THREE_LEVEL_ROOT
}

/// Whether the three-level feature drew `key`: its root, or an input it
/// named.
pub fn drew(key: &Key) -> bool {
    match key {
        Key::Named(name) => name.starts_with(PREFIX),
        Key::Root(name) => is_three_level_root(name),
        Key::Limit(_) => false,
    }
}

/// The draws of the three-level feature for one case. It draws nothing
/// until its root is drawn.
pub struct ThreeLevelDraws {
    rng: XorShift64Star,
    named: usize,
    /// The inputs it made, its group's aside, which the generator's other
    /// edits leave.
    inputs: BTreeSet<String>,
    /// The draws of the group each element of the root's collection holds.
    group: NestedDraws,
    /// The probe's problem input and how many constraints it reads, once
    /// the root is drawn.
    problem: Option<(String, u64)>,
}

impl ThreeLevelDraws {
    /// The three-level feature's draws for the case `seed` gives, its group
    /// holding a mutually dependent pair at times if `cycles`.
    pub fn new(seed: u64, cycles: bool) -> Self {
        Self {
            rng: XorShift64Star::new(seed ^ THREE_LEVEL_STREAM),
            named: 0,
            inputs: BTreeSet::new(),
            group: NestedDraws::drawing(seed, cycles, GROUP_STREAM, GROUP_PREFIX),
            problem: None,
        }
    }

    /// Whether `name` is an input these draws made.
    pub fn owns(&self, name: &str) -> bool {
        self.inputs.contains(name) || self.group.owns(name)
    }

    /// The three-level root: pushes to `needed` its declaration, a scope,
    /// and every input its nodes read. It holds the probe over n, reading
    /// in a drawn order elems/[0]/n, the outer solve's unknown,
    /// elems/[0]/elems/[0]/m, an element solve's, elems/[0]/d/k, the
    /// independent solve's, and, when the group holds the pair,
    /// elems/[0]/pair/au; n, a cell over the probe; and elems, a collection
    /// counting n whose element is a scope over the group.
    pub fn root(&mut self, needed: &mut Vec<(Key, Val)>) {
        let group = self.group.members_of_group(needed, None);
        let element = self.input("element", declaration(group.decl), needed);
        let in_group =
            |below: Vec<Step>| declarer([step("elems"), index(0)].into_iter().chain(below));
        let mut constraints = vec![
            in_group(vec![step("n")]),
            in_group(vec![step("elems"), index(0), step("m")]),
            in_group(vec![step("d"), step("k")]),
        ];
        if group.pair {
            constraints.push(in_group(vec![step("pair"), step("au")]));
        }
        self.shuffle(&mut constraints);
        let reads = u64::try_from(constraints.len()).expect("a handful of constraints");
        let problem = self.problem_value(reads);
        let problem = self.input("problem", problem, needed);
        self.problem = Some((problem.clone(), reads));
        let held = members([
            (
                step("probe"),
                probe(input(&problem), [declarer([step("n")])], constraints),
            ),
            (step("n"), cell([declarer([step("probe")])])),
            (
                step("elems"),
                collection(declarer([step("n")]), input(&element)),
            ),
        ]);
        needed.extend([
            (root(THREE_LEVEL_ROOT), declaration(scope(AT_ROOT))),
            (named(AT_ROOT), held),
        ]);
        self.inputs.insert(String::from(AT_ROOT));
    }

    /// Once the root is drawn, mostly the probe, to add to a demand.
    pub fn demand(&mut self) -> Option<ModelPath> {
        if self.problem.is_none() || !self.rng.chance(3, 4) {
            return None;
        }
        Some(path(THREE_LEVEL_ROOT, [step("probe")]))
    }

    /// Once the root is drawn, at times a change to add to an edit of
    /// `current`: a redrawn problem of the probe, or the group's own edit.
    pub fn edit(&mut self, current: &Inputs) -> Option<(Key, Option<Val>)> {
        let (name, reads) = self.problem.clone()?;
        if self.rng.chance(1, 2) {
            return self.group.edit(current);
        }
        if !self.rng.chance(1, 3) {
            return None;
        }
        Some((named(&name), Some(self.problem_value(reads))))
    }

    /// Two or three candidates of n, mostly one or two, at times none, each
    /// trial reading `reads` constraints. Few, since the reference answers
    /// every trial nested in each.
    fn problem_value(&mut self, reads: u64) -> Val {
        let count = 2 + self.rng.below(2);
        let candidates: Vec<Vec<Part>> = (0..count)
            .map(|_| {
                let n = match self.rng.chance(1, 6) {
                    true => 0,
                    false => 1 + self.rng.below(2) as i64,
                };
                vec![Part::Int(n)]
            })
            .collect();
        problem(candidates, reads)
    }

    /// Shuffles `items` with the three-level stream.
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for at in (1..items.len()).rev() {
            items.swap(at, self.rng.below(at + 1));
        }
    }

    /// A new input of the three-level feature's own naming, set to `value`.
    fn input(&mut self, prefix: &str, value: Val, needed: &mut Vec<(Key, Val)>) -> String {
        self.named += 1;
        let name = format!("{PREFIX}{prefix}{}", self.named);
        needed.push((named(&name), value));
        self.inputs.insert(name.clone());
        name
    }
}

mod tests {
    use super::super::case::HostEvent;
    use super::super::design::{Key, ModelPath, path, root, step};
    use super::super::generator::{Features, GATE_EVENTS, gate_cases, generate};
    use super::super::reference::{Reference, Trial, first_invalid};
    use super::super::requirement::obeys;
    use super::{THREE_LEVEL_ROOT, drew, is_three_level_root};

    /// The probe of the three-level root.
    fn the_probe() -> ModelPath {
        path(THREE_LEVEL_ROOT, [step("probe")])
    }

    #[test]
    fn every_gate_case_declares_the_three_level_root_and_unbudgeted_evaluations_demand_its_probe() {
        let mut demanding = 0;
        for (seed, case) in gate_cases() {
            assert!(
                case.inputs.contains_key(&root(THREE_LEVEL_ROOT)),
                "seed {seed}: no three-level root"
            );
            let demands = |event: &HostEvent| {
                let mut unbudgeted = event.evaluated().into_iter().filter(|o| o.budget.is_none());
                unbudgeted.any(|opening| opening.demanded().contains(&the_probe()))
            };
            demanding += usize::from(case.events.iter().any(demands));
        }
        assert!(
            demanding > 0,
            "no gate case demands the three-level probe in an unbudgeted Evaluate"
        );
    }

    /// Calls `each` with every trial the view-opener at `opener` ran in
    /// `reference`, and every trial nested in one at any depth, each with
    /// its opener and how many views deep it is, `depth` being the first
    /// trials'.
    fn each_nested_trial(
        reference: &Reference,
        opener: &ModelPath,
        depth: usize,
        each: &mut dyn FnMut(&ModelPath, &Trial, usize),
    ) {
        for trial in reference.trials(opener) {
            each(opener, trial, depth);
            for (inner, _) in trial.reference().openers_tried() {
                each_nested_trial(trial.reference(), inner, depth + 1, each);
            }
        }
    }

    #[test]
    fn every_trial_under_the_probe_obeys_the_requirement_on_kinds_and_some_is_three_views_deep() {
        let mut deepest = 0;
        for (seed, case) in gate_cases() {
            for (at, snapshot) in case.snapshots().into_iter().enumerate() {
                let mut reference = Reference::new(snapshot);
                reference.answer(&the_probe()).expect("the case is valid");
                let mut check = |opener: &ModelPath, trial: &Trial, depth: usize| {
                    assert!(
                        obeys(trial, opener),
                        "seed {seed}, snapshot {at}: a trial of {opener:?}, {depth} views deep"
                    );
                    deepest = deepest.max(depth);
                };
                each_nested_trial(&reference, &the_probe(), 1, &mut check);
            }
        }
        assert!(
            deepest >= 3,
            "no gate case reaches a trial three views deep under the probe"
        );
    }

    /// The three-level feature draws from streams of its own, under a root
    /// of its own, so a case drawn with it on, its draws taken out, is the
    /// case drawn with it off: turning it on shifts no other feature's
    /// draws.
    #[test]
    fn with_three_levels_on_the_other_features_draw_as_they_do_with_it_off() {
        let off = Features {
            three_levels: false,
            ..Features::every()
        };
        for (seed, case) in gate_cases() {
            let under_root = |path: &ModelPath| is_three_level_root(&path.root);
            assert_eq!(
                case.without(|key: &Key| drew(key), under_root),
                generate(seed, off, GATE_EVENTS),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn the_reference_finds_every_gate_case_valid() {
        for (seed, case) in gate_cases() {
            assert_eq!(first_invalid(&case), None, "seed {seed}");
        }
    }
}
