//! The generator's on-trial feature: a root of its own holding a probe
//! (`crate::probe`) whose reads, through a single view, reach what an
//! edited snapshot speaks for (`edited_trials`): an element of a
//! collection counting a supposed n, members of a guard on a supposed f,
//! a supposed place below the guard a trial makes absent, and a supposed
//! value of another type than its node's kind answers. Its unknowns n, f
//! and g/x are places that read their opener (contract 6: a view supposes
//! only such places), cells over the probe, wrong types outside any view.
//! The candidates alternate f, so every problem has a trial with the guard
//! on f absent and one with it present; n is at times a flag, and at
//! times, drawn from a stream of its own so every other draw stays as it
//! was, left absent or unassigned (contract 8), so its trial supposes
//! absent or the failure `toy::unassigned()` at n.
//!
//! It draws from a stream of its own and names its inputs apart from
//! every other input, so turning the feature on leaves every other
//! feature's draws as they were. Its root holds five members and no node
//! more children, so no children setting the generator draws cuts it. An
//! edit may redraw the problem.

use std::collections::BTreeSet;

use super::design::{
    Key, ModelPath, Part, Val, cell, collection, constant, declaration, declarer, guard, index,
    input, int, members, named, passed, path, probe, problem, root, scope, step,
};
use super::rng::XorShift64Star;

/// What the on-trial stream's seed is the case seed mixed with: apart from
/// every other feature's stream.
const ON_TRIAL_STREAM: u64 = 0x0E7A_1A15_EED0_7A1A;

/// What the seed of the stream that draws whether a candidate leaves n
/// absent or unassigned is the case seed mixed with.
const UNASSIGNED_STREAM: u64 = 0x0E7A_0A55_19ED_0E7A;

/// What every input the on-trial feature makes is named from.
const PREFIX: &str = "on_trial.";

/// The root the on-trial probe is declared under, apart from the
/// generator's roots.
const ON_TRIAL_ROOT: &str = "on_trial";

/// The members input of the on-trial root.
const AT_ROOT: &str = "on_trial.at_root";

/// The largest int a candidate part or a constant of the root holds; the
/// least is zero.
const MOST: usize = 3;

/// How many constraints the probe reads: list/[i], g/m and g/x.
const CONSTRAINTS: u64 = 3;

/// Whether `root` is the root the on-trial probe is declared under.
pub fn is_on_trial_root(root: &str) -> bool {
    root == ON_TRIAL_ROOT
}

/// The draws of the on-trial feature for one case. It draws nothing until
/// its root is drawn.
pub struct OnTrialDraws {
    rng: XorShift64Star,
    /// Draws whether, and with which part, a problem's candidate leaves n
    /// absent or unassigned in place of what the main stream drew.
    unassigned: XorShift64Star,
    named: usize,
    /// The inputs it made, which the generator's other edits leave.
    inputs: BTreeSet<String>,
    /// The probe's problem input, once the root is drawn.
    problem: Option<String>,
}

impl OnTrialDraws {
    /// The on-trial feature's draws for the case `seed` gives.
    pub fn new(seed: u64) -> Self {
        Self {
            rng: XorShift64Star::new(seed ^ ON_TRIAL_STREAM),
            unassigned: XorShift64Star::new(seed ^ UNASSIGNED_STREAM),
            named: 0,
            inputs: BTreeSet::new(),
            problem: None,
        }
    }

    /// Whether `name` is an input these draws made.
    pub fn owns(&self, name: &str) -> bool {
        self.inputs.contains(name)
    }

    /// The on-trial root: pushes to `needed` its declaration, a scope, and
    /// every input its nodes read. It holds the probe over n, f and g/x,
    /// reading list/[i], g/m and g/x in a drawn order; n and f, cells over
    /// the probe; g, a guard on f passing the probe down as "opener", over x,
    /// a cell over the opener, and m, a cell over x and a drawn constant;
    /// and list, a collection counting n of cells one less than their
    /// count.
    pub fn root(&mut self, needed: &mut Vec<(Key, Val)>) {
        let opener = || declarer([step("probe")]);
        let over_x = cell([declarer([step("x")]), constant(int(self.int_value()))]);
        let g_members = members([
            (step("x"), cell([passed("opener", [])])),
            (step("m"), over_x),
        ]);
        let mut g = guard(declarer([step("f")]), &self.input("g", g_members, needed));
        g.bindings.insert(String::from("opener"), opener());
        let less_one = cell([passed("count", []), constant(int(-1))]);
        let element = self.input("element", declaration(less_one), needed);
        let past_or_within = index(self.rng.below(MOST + 1) as u64);
        let mut constraints = vec![
            declarer([step("list"), past_or_within]),
            declarer([step("g"), step("m")]),
            declarer([step("g"), step("x")]),
        ];
        self.shuffle(&mut constraints);
        let problem = self.problem_value();
        let problem = self.input("problem", problem, needed);
        self.problem = Some(problem.clone());
        let unknowns = [
            declarer([step("n")]),
            declarer([step("f")]),
            declarer([step("g"), step("x")]),
        ];
        let held = members([
            (step("probe"), probe(input(&problem), unknowns, constraints)),
            (step("n"), cell([opener()])),
            (step("f"), cell([opener()])),
            (step("g"), g),
            (
                step("list"),
                collection(declarer([step("n")]), input(&element)),
            ),
        ]);
        needed.extend([
            (root(ON_TRIAL_ROOT), declaration(scope(AT_ROOT))),
            (named(AT_ROOT), held),
        ]);
        self.inputs.insert(String::from(AT_ROOT));
    }

    /// Once the root is drawn, mostly the probe, to add to a demand.
    pub fn demand(&mut self) -> Option<ModelPath> {
        if self.problem.is_none() || !self.rng.chance(3, 4) {
            return None;
        }
        Some(path(ON_TRIAL_ROOT, [step("probe")]))
    }

    /// Once the root is drawn, at times a redrawn problem to add to an
    /// edit.
    pub fn edit(&mut self) -> Option<(Key, Option<Val>)> {
        let name = self.problem.clone()?;
        if !self.rng.chance(1, 3) {
            return None;
        }
        Some((named(&name), Some(self.problem_value())))
    }

    /// Two or three candidates of n, f and x: n an int from zero to
    /// `MOST`, at times a flag; f alternating from a drawn start; x an int
    /// from zero to `MOST`. Few, since the reference answers every
    /// demanded probe in every candidate of every case the shrinker tries.
    /// At times one candidate's n, drawn by its own stream, is left absent
    /// or unassigned instead.
    fn problem_value(&mut self) -> Val {
        let count = 2 + self.rng.below(2);
        let first = self.rng.chance(1, 2);
        let mut candidates: Vec<Vec<Part>> = (0..count)
            .map(|at| {
                let n = match self.rng.chance(1, 4) {
                    true => Part::Flag(self.rng.chance(1, 2)),
                    false => Part::Int(self.int_value()),
                };
                let f = Part::Flag(first ^ (at % 2 == 1));
                vec![n, f, Part::Int(self.int_value())]
            })
            .collect();
        if self.unassigned.chance(1, 2) {
            let at = self.unassigned.below(count);
            candidates[at][0] = *self.unassigned.choose(&[Part::Absent, Part::Unassigned]);
        }
        problem(candidates, CONSTRAINTS)
    }

    /// One of the ints from zero to `MOST`.
    fn int_value(&mut self) -> i64 {
        self.rng.below(MOST + 1) as i64
    }

    /// Shuffles `items` with the on-trial stream.
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for at in (1..items.len()).rev() {
            items.swap(at, self.rng.below(at + 1));
        }
    }

    /// A new input of the on-trial feature's own naming, set to `value`.
    fn input(&mut self, prefix: &str, value: Val, needed: &mut Vec<(Key, Val)>) -> String {
        self.named += 1;
        let name = format!("{PREFIX}{prefix}{}", self.named);
        needed.push((named(&name), value));
        self.inputs.insert(name.clone());
        name
    }
}

mod tests {
    use std::any::type_name;
    use std::collections::BTreeSet;

    use reify_eval_core::Failure;

    use super::super::case::HostEvent;
    use super::super::design::{
        Bind, Decl, Inputs, Key, ModelPath, Part, Val, named, path, root, step,
    };
    use super::super::expected::Expect;
    use super::super::generator::{Features, GATE_EVENTS, gate_cases, generate};
    use super::super::reference::{Reference, first_invalid};
    use super::{AT_ROOT, ON_TRIAL_ROOT, PREFIX, is_on_trial_root};
    use crate::probe::Log;

    /// The probe of the on-trial root.
    fn the_probe() -> ModelPath {
        path(ON_TRIAL_ROOT, [step("probe")])
    }

    #[test]
    fn every_gate_case_declares_the_on_trial_root_and_unbudgeted_evaluations_demand_its_probe() {
        let mut demanding = 0;
        for (seed, case) in gate_cases() {
            assert!(
                case.inputs.contains_key(&root(ON_TRIAL_ROOT)),
                "seed {seed}: no on-trial root"
            );
            let demands = |event: &HostEvent| {
                let mut unbudgeted = event.evaluated().into_iter().filter(|o| o.budget.is_none());
                unbudgeted.any(|opening| opening.demanded().contains(&the_probe()))
            };
            demanding += usize::from(case.events.iter().any(demands));
        }
        assert!(
            demanding > 0,
            "no gate case demands the on-trial probe in an unbudgeted Evaluate"
        );
    }

    /// The declaration of the on-trial probe in `snapshot`.
    fn probe_decl(snapshot: &Inputs) -> &Decl {
        let Some(Val::Members(held)) = snapshot.get(&named(AT_ROOT)) else {
            panic!("the on-trial root's members are an input")
        };
        &held[&step("probe")]
    }

    /// Every problem of the probe tries f false and f true, so that each
    /// case has a trial with the guard on f absent and one with it present;
    /// and each unknown is a place that reads the probe, its opener
    /// (contract 6): outside any view, a cell over the probe's log, read as
    /// an int.
    #[test]
    fn every_problem_of_the_on_trial_probe_tries_f_both_ways_over_unknowns_that_read_it() {
        let reads_the_probe = Expect::Failure(Failure::WrongType {
            expected: type_name::<i64>(),
            found: type_name::<Log>(),
        });
        for (seed, case) in gate_cases() {
            for snapshot in case.snapshots() {
                let probe = probe_decl(&snapshot);
                let Some(Bind::Input(problem)) = probe.bindings.get("problem") else {
                    panic!("seed {seed}: the problem is an input")
                };
                let Some(Val::Problem(problem)) = snapshot.get(&named(problem)) else {
                    panic!("seed {seed}: the problem input holds a problem")
                };
                let flags: BTreeSet<Part> = problem
                    .candidates
                    .iter()
                    .map(|candidate| candidate[1])
                    .collect();
                assert_eq!(
                    flags,
                    BTreeSet::from([Part::Flag(false), Part::Flag(true)]),
                    "seed {seed}: {problem:?}"
                );
                let unlimited: Inputs = snapshot
                    .iter()
                    .filter(|(key, _)| !matches!(key, Key::Limit(_)))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                let mut reference = Reference::new(unlimited);
                for unknown in ["u0", "u1", "u2"] {
                    let Some(Bind::Declarer(steps)) = probe.bindings.get(unknown) else {
                        panic!("seed {seed}: the unknown {unknown} is a place")
                    };
                    let place = path(ON_TRIAL_ROOT, steps.iter().cloned());
                    let answered = reference.answer(&place).expect("the design is valid");
                    assert_eq!(answered.outcome, reads_the_probe, "seed {seed}: {place:?}");
                }
            }
        }
    }

    /// The on-trial feature draws from a stream of its own, under a root of
    /// its own, so a case drawn with it on, its draws taken out, is the
    /// case drawn with it off: turning it on shifts no other feature's
    /// draws.
    #[test]
    fn with_on_trial_on_the_other_features_draw_as_they_do_with_it_off() {
        let off = Features {
            on_trial: false,
            ..Features::every()
        };
        let drawn = |key: &Key| match key {
            Key::Named(name) => name.starts_with(PREFIX),
            Key::Root(name) => is_on_trial_root(name),
            Key::Limit(_) => false,
        };
        for (seed, case) in gate_cases() {
            let under_root = |path: &ModelPath| is_on_trial_root(&path.root);
            assert_eq!(
                case.without(drawn, under_root),
                generate(seed, off, GATE_EVENTS),
                "seed {seed}"
            );
        }
    }

    /// Some snapshot of a gate case tries a candidate whose n, part 0, is
    /// left absent, and some one whose n is left unassigned.
    #[test]
    fn some_gate_problem_of_the_on_trial_probe_leaves_n_absent_and_some_unassigned() {
        let mut ns = BTreeSet::new();
        for (seed, case) in gate_cases() {
            for snapshot in case.snapshots() {
                let probe = probe_decl(&snapshot);
                let Some(Bind::Input(problem)) = probe.bindings.get("problem") else {
                    panic!("seed {seed}: the problem is an input")
                };
                let Some(Val::Problem(problem)) = snapshot.get(&named(problem)) else {
                    panic!("seed {seed}: the problem input holds a problem")
                };
                ns.extend(problem.candidates.iter().map(|candidate| candidate[0]));
            }
        }
        assert!(ns.contains(&Part::Absent), "{ns:?}");
        assert!(ns.contains(&Part::Unassigned), "{ns:?}");
    }

    #[test]
    fn the_reference_finds_every_gate_case_valid() {
        for (seed, case) in gate_cases() {
            assert_eq!(first_invalid(&case), None, "seed {seed}");
        }
    }
}
