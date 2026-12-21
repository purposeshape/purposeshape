//! Which paths of one trial depended on a substitution, by the meaning of
//! contract 6 alone: a fixed point over what the trial worked out, sharing
//! nothing with the levels the reference interpreter keeps to decide
//! deferral. A path depended when any of these holds:
//!
//! - it is a place the substitution supposes and that exists in the trial;
//! - its declaration depended: for a child a call's run declared, when the
//!   call's declaration did or a place whose answer the run had been given
//!   before it first declared the child did: a place read in the request
//!   that declares the child is not yet given then (Leo's ruling of
//!   2026-12-16, esc-11412-1, Q2); for any other path but a root, when its
//!   parent did, whose answer declared it;
//! - a place its work reached depended, or is the path of the view-opener
//!   whose substitution it is, in progress outside the trial;
//! - the declaration of a declarer whose passed binding it read depended.
//!
//! Seeded with one substitution's places, the rule says what depended on
//! that substitution; seeded with every substitution a nested trial is
//! under, what depended on any of them.

use std::collections::BTreeSet;

use super::design::ModelPath;

/// What one trial worked out, as the rule reads it.
pub trait Trace {
    /// Each path the trial worked out: each it answered and each call it
    /// dropped.
    fn worked_out(&self) -> impl Iterator<Item = &ModelPath>;

    /// The places the work of the node at `path` reached, in order.
    fn places_reached(&self, path: &ModelPath) -> impl Iterator<Item = &ModelPath>;

    /// The declarers of the passed bindings the node at `path` read.
    fn read_through(&self, path: &ModelPath) -> impl Iterator<Item = &ModelPath>;

    /// The call whose run declared the child at `path`, if a run did, and
    /// how many of the places the call's work reached it had been given the
    /// answers of when it first declared it: those its earlier requests
    /// reached.
    fn declaring_run(&self, path: &ModelPath) -> Option<(&ModelPath, usize)>;
}

/// Where dependence on a substitution starts: the places it supposes that
/// exist in the trial, and the paths of the view-openers whose
/// substitutions they are.
#[derive(Debug, Clone, Default)]
pub struct Seeds {
    pub supposed: BTreeSet<ModelPath>,
    pub openers: BTreeSet<ModelPath>,
}

/// Which paths are on: those that depended so far, and the openers.
struct On<'a> {
    depended: &'a BTreeSet<ModelPath>,
    openers: &'a BTreeSet<ModelPath>,
}

impl On<'_> {
    fn holds(&self, path: &ModelPath) -> bool {
        self.depended.contains(path) || self.openers.contains(path)
    }

    /// Whether one direct source depended: a read place or a parent when it
    /// is on, a declaration when it depended.
    fn source<T: Trace>(&self, trace: &T, source: &Source<'_>) -> bool {
        match source {
            Source::Read(place) => self.holds(place),
            Source::Parent(parent) => self.holds(parent),
            Source::Declaration(path) => self.declaration(trace, path),
        }
    }

    /// Whether the declaration of `path` depended: whether one of its
    /// `declaration_sources` did. The rule has this one body; `sources`
    /// and `declaration_sources` below are what it reads, lazily, so the
    /// first source that depended ends the search.
    fn declaration<T: Trace>(&self, trace: &T, path: &ModelPath) -> bool {
        declaration_sources(trace, path).any(|found| self.source(trace, &found))
    }

    /// Whether `path` depends on what is on: whether one of its `sources`
    /// did.
    fn depends<T: Trace>(&self, trace: &T, path: &ModelPath) -> bool {
        sources(trace, path).any(|found| self.source(trace, &found))
    }
}

/// The paths of `trace` that depended on the substitution `seeds` start
/// from.
pub fn depended<T: Trace>(trace: &T, seeds: &Seeds) -> BTreeSet<ModelPath> {
    let mut depended = seeds.supposed.clone();
    let paths: BTreeSet<&ModelPath> = trace.worked_out().collect();
    loop {
        let on = On {
            depended: &depended,
            openers: &seeds.openers,
        };
        let more: Vec<ModelPath> = paths
            .iter()
            .filter(|path| !on.holds(path) && on.depends(trace, path))
            .map(|path| ModelPath::clone(path))
            .collect();
        if more.is_empty() {
            return depended;
        }
        depended.extend(more);
    }
}

/// Whether the declaration of `path` depended on the substitution,
/// `depended` being what depended on it in `trace` and `seeds` where it
/// started.
pub fn declaration_depended<T: Trace>(
    trace: &T,
    depended: &BTreeSet<ModelPath>,
    seeds: &Seeds,
    path: &ModelPath,
) -> bool {
    let on = On {
        depended,
        openers: &seeds.openers,
    };
    on.declaration(trace, path)
}

/// One thing a path depends on directly. `depended` and
/// `declaration_depended` read the rule through these, so the rule is
/// stated once, here and in `sources` and `declaration_sources`.
#[derive(Debug, Clone, PartialEq)]
pub enum Source<'t> {
    /// A place the path's work reached, or one the run that declared it
    /// reached before declaring it: its answer, read.
    Read(&'t ModelPath),
    /// The parent whose answer declared the path.
    Parent(ModelPath),
    /// A path whose declaration alone the path depends on: the call whose
    /// run declared it, or a declarer it read a passed binding through.
    Declaration(&'t ModelPath),
}

/// What the path at `path` of `trace` depends on directly: its
/// declaration's sources, each place its work reached, and the declaration
/// of each declarer it read a passed binding through. A path depended on a
/// substitution, by `depended`, exactly when one of these did, because
/// `depended` asks these. Yielded in that order, each when it is reached.
pub fn sources<'t, T: Trace>(trace: &'t T, path: &ModelPath) -> impl Iterator<Item = Source<'t>> {
    declaration_sources(trace, path)
        .chain(trace.places_reached(path).map(Source::Read))
        .chain(trace.read_through(path).map(Source::Declaration))
}

/// What the declaration of `path` depends on directly: the call whose run
/// declared it and the places that run reached before declaring it, or
/// else its parent; nothing for a root. The parent is worked out only when
/// it is reached.
pub fn declaration_sources<'t, T: Trace>(
    trace: &'t T,
    path: &ModelPath,
) -> impl Iterator<Item = Source<'t>> {
    let run = trace.declaring_run(path);
    let by_run = run.into_iter().flat_map(move |(call, reached_before)| {
        std::iter::once(Source::Declaration(call)).chain(
            trace
                .places_reached(call)
                .take(reached_before)
                .map(Source::Read),
        )
    });
    let by_parent = run
        .is_none()
        .then_some(path)
        .into_iter()
        .filter_map(ModelPath::parent)
        .map(|(parent, _)| Source::Parent(parent));
    by_run.chain(by_parent)
}

/// Whether a call's run declared the child at `path` in the same request
/// as a read whose answer depended, `depended` being what depended in
/// `trace`: the places the call's work reached after those it had been
/// given the answers of when it first declared the child, up to the child
/// itself, are that request's reads. False where no run declared it, or
/// the call's work never reached it.
pub fn declared_beside_a_read_that_depended<T: Trace>(
    trace: &T,
    depended: &BTreeSet<ModelPath>,
    path: &ModelPath,
) -> bool {
    let Some((call, given_before)) = trace.declaring_run(path) else {
        return false;
    };
    let request: Vec<&ModelPath> = trace.places_reached(call).skip(given_before).collect();
    let Some(child) = request.iter().position(|place| *place == path) else {
        return false;
    };
    request[..child]
        .iter()
        .any(|place| depended.contains(*place))
}

mod tests {
    use std::collections::BTreeSet;

    use super::super::design::*;
    use super::super::reference::{Reference, Trial};
    use super::{declaration_depended, declared_beside_a_read_that_depended, depended};
    use crate::toy;

    /// The path `steps` down from the root r, each step named.
    fn at(steps: &[&str]) -> ModelPath {
        path("r", steps.iter().map(|name| step(name)))
    }

    /// A binding to the place `steps` down from the declarer, each named.
    fn read(steps: &[&str]) -> Bind {
        declarer(steps.iter().map(|name| step(name)))
    }

    fn set<const N: usize>(paths: [ModelPath; N]) -> BTreeSet<ModelPath> {
        paths.into_iter().collect()
    }

    /// The root r, a scope over "r.m" holding `held`, with `others`.
    fn under_r<'a>(
        held: impl IntoIterator<Item = (&'a str, Decl)>,
        others: impl IntoIterator<Item = (Key, Val)>,
    ) -> Inputs {
        let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
        let mut all = inputs([(root("r"), declaration(scope("r.m"))), (named("r.m"), held)]);
        all.extend(others);
        all
    }

    /// A problem of the one candidate `parts`, with `constraints`
    /// constraints.
    fn one_candidate(parts: &[i64], constraints: u64) -> Val {
        problem(
            [parts.iter().map(|part| Part::Int(*part)).collect()],
            constraints,
        )
    }

    /// What depended on the trial's own substitution.
    fn own(trial: &Trial) -> BTreeSet<ModelPath> {
        depended(trial.reference(), &trial.own_seeds())
    }

    /// What depended on any substitution the trial is under, its own or
    /// one of a trial it is inside.
    fn any(trial: &Trial) -> BTreeSet<ModelPath> {
        depended(trial.reference(), &trial.any_seeds())
    }

    /// What depended on its own substitution in each trial the solve at r/s
    /// ran on `inputs`.
    fn own_per_trial(inputs: Inputs) -> Vec<BTreeSet<ModelPath>> {
        let solve = at(&["s"]);
        let mut reference = Reference::new(inputs);
        reference.answer(&solve).expect("the design is valid");
        reference.trials(&solve).iter().map(own).collect()
    }

    #[test]
    fn an_unknown_that_exists_depended_and_one_below_a_false_guard_did_not() {
        let inputs = under_r(
            [
                (
                    "s",
                    solve(
                        input("problem"),
                        [read(&["n"]), read(&["g", "x"])],
                        [read(&["k"]), read(&["kx"])],
                    ),
                ),
                ("n", solved_int(read(&["s"]), 0)),
                ("g", guard(constant(flag(false)), "g.m")),
                ("k", cell([read(&["n"])])),
                ("kx", cell([read(&["g", "x"])])),
            ],
            [
                (named("g.m"), members([(step("x"), cell([]))])),
                (named("problem"), one_candidate(&[1, 2], 2)),
            ],
        );
        assert_eq!(
            own_per_trial(inputs),
            vec![set([at(&["n"]), at(&["k"])])],
            "g/x is supposed but not declared in the trial, so neither it nor kx, which reads \
             it, depended"
        );
    }

    #[test]
    fn a_child_a_call_declared_before_its_run_depended_did_not_depend() {
        let mut over_n = call([input("t")], input("sites"));
        over_n.bindings.insert(String::from("x"), read(&["n"]));
        let child = |site: u64| at(&["call"]).child(call_step(&[site], None));
        let inputs = under_r(
            [
                ("s", solve(input("problem"), [read(&["n"])], [read(&["k"])])),
                ("n", solved_int(read(&["s"]), 0)),
                ("call", over_n),
                (
                    "k",
                    cell([
                        read(&["call"]),
                        declarer([step("call"), call_step(&[1], None)]),
                    ]),
                ),
            ],
            [
                (named("t"), int(0)),
                (
                    named("sites"),
                    calls_value([
                        site(&[1], false, 0, cell([])),
                        site(
                            &[2],
                            false,
                            0,
                            decl(ToyKind::Cell, [("1", passed("x", []))]),
                        ),
                        site(&[3], false, 0, cell([])),
                    ]),
                ),
                (named("problem"), one_candidate(&[1], 1)),
            ],
        );
        let solve = at(&["s"]);
        let mut reference = Reference::new(inputs);
        reference.answer(&solve).expect("the design is valid");
        let [trial] = reference.trials(&solve) else {
            panic!("one trial")
        };
        let own = own(trial);
        assert_eq!(
            own,
            set([at(&["n"]), at(&["call"]), child(2), child(3), at(&["k"])]),
            "[2] read n through the call's x; [3] was declared after the run read [2]"
        );
        assert!(
            !own.contains(&child(1)),
            "[1] was declared before the run depended, not because its call depended later"
        );
        let declaration_on_trial = |site: u64| {
            declaration_depended(trial.reference(), &own, &trial.own_seeds(), &child(site))
        };
        assert_eq!(
            [1, 2, 3].map(declaration_on_trial),
            [false, false, true],
            "the run first depended once it had reached [1] and [2], so only [3] was declared \
             after it did"
        );
        let beside =
            |site: u64| declared_beside_a_read_that_depended(trial.reference(), &own, &child(site));
        assert_eq!(
            [1, 2, 3].map(beside),
            [false, false, false],
            "each child was declared in a request of its own, [3] after a read that depended"
        );
    }

    /// The module's rule for a child's declaration where the run reads a
    /// place in the request that declares the child.
    #[test]
    fn a_child_declared_in_the_request_of_a_read_that_depended_did_not_depend() {
        let mut over_n = call([input("t")], input("sites"));
        over_n
            .bindings
            .insert(String::from(toy::BESIDE), read(&["n"]));
        let child = |site: u64| at(&["call"]).child(call_step(&[site], None));
        let inputs = under_r(
            [
                ("s", solve(input("problem"), [read(&["n"])], [read(&["k"])])),
                ("n", solved_int(read(&["s"]), 0)),
                ("call", over_n),
                (
                    "k",
                    cell([
                        read(&["call"]),
                        declarer([step("call"), call_step(&[1], None)]),
                    ]),
                ),
            ],
            [
                (named("t"), int(0)),
                (
                    named("sites"),
                    calls_value([
                        site(&[1], false, 0, cell([])).reading_beside(),
                        site(&[2], false, 0, cell([])),
                    ]),
                ),
                (named("problem"), one_candidate(&[1], 1)),
            ],
        );
        let solve = at(&["s"]);
        let mut reference = Reference::new(inputs);
        reference.answer(&solve).expect("the design is valid");
        let [trial] = reference.trials(&solve) else {
            panic!("one trial")
        };
        let own = own(trial);
        assert_eq!(
            own,
            set([at(&["n"]), at(&["call"]), child(2), at(&["k"])]),
            "the call read n in [1]'s request, so it depended and [2] was declared after"
        );
        assert!(
            !own.contains(&child(1)),
            "[1] was declared in the request that read n; an answer to that request was not \
             yet given"
        );
        let declaration_on_trial = |site: u64| {
            declaration_depended(trial.reference(), &own, &trial.own_seeds(), &child(site))
        };
        assert_eq!([1, 2].map(declaration_on_trial), [false, true]);
        let beside =
            |site: u64| declared_beside_a_read_that_depended(trial.reference(), &own, &child(site));
        assert_eq!(
            [1, 2].map(beside),
            [true, false],
            "[1] was declared in the request that read n; [2] in a request of its own, after it"
        );
    }

    #[test]
    fn a_member_reading_a_passed_argument_on_the_trial_depended_and_its_scope_did_not() {
        let mut sub = scope("sub.m");
        sub.bindings.insert(String::from("arg"), read(&["n"]));
        let inputs = under_r(
            [
                (
                    "s",
                    solve(input("problem"), [read(&["n"])], [read(&["sub", "m"])]),
                ),
                ("n", solved_int(read(&["s"]), 0)),
                ("sub", sub),
            ],
            [
                (
                    named("sub.m"),
                    members([(step("m"), cell([passed("arg", [])]))]),
                ),
                (named("problem"), one_candidate(&[1], 1)),
            ],
        );
        assert_eq!(
            own_per_trial(inputs),
            vec![set([at(&["n"]), at(&["sub", "m"])])]
        );
    }

    #[test]
    fn both_nodes_of_a_ring_through_the_unknown_depended_whichever_is_read_first() {
        for first in [["a", "b"], ["b", "a"]] {
            let inputs = under_r(
                [
                    (
                        "s",
                        solve(
                            input("problem"),
                            [read(&["n"])],
                            first.map(|name| read(&[name])),
                        ),
                    ),
                    ("n", solved_int(read(&["s"]), 0)),
                    ("a", cell([read(&["n"]), read(&["b"])])),
                    ("b", cell([read(&["a"])])),
                ],
                [(named("problem"), one_candidate(&[1], 2))],
            );
            assert_eq!(
                own_per_trial(inputs),
                vec![set([at(&["n"]), at(&["a"]), at(&["b"])])],
                "{first:?} read first"
            );
        }
    }

    #[test]
    fn a_constraint_of_an_inner_trial_reading_only_the_outer_unknown_depended_only_on_the_outer_substitution()
     {
        let mut element = scope("elem.m");
        element
            .bindings
            .insert(String::from("arg"), passed("count", []));
        let q = |steps: &[&str]| {
            let mut path = at(&["elems"]).child(index(0));
            path.steps.extend(steps.iter().map(|name| step(name)));
            path
        };
        let inputs = under_r(
            [
                (
                    "s",
                    solve(
                        input("problem"),
                        [read(&["n"])],
                        [declarer([step("elems"), index(0), step("k")])],
                    ),
                ),
                ("n", solved_int(read(&["s"]), 0)),
                ("elems", collection(read(&["n"]), input("elem"))),
            ],
            [
                (named("elem"), declaration(element)),
                (
                    named("elem.m"),
                    members([
                        (
                            step("q"),
                            solve(input("q.problem"), [read(&["k"])], [read(&["c"])]),
                        ),
                        (step("k"), solved_int(read(&["q"]), 0)),
                        (step("c"), cell([passed("arg", [])])),
                    ]),
                ),
                (named("problem"), one_candidate(&[1], 1)),
                (named("q.problem"), one_candidate(&[5], 1)),
            ],
        );
        let solve = at(&["s"]);
        let mut reference = Reference::new(inputs);
        reference.answer(&solve).expect("the design is valid");
        let [outer] = reference.trials(&solve) else {
            panic!("one outer trial")
        };
        let [inner] = outer.reference().trials(&q(&["q"])) else {
            panic!("q follows the outer trial, opening one trial inside it")
        };
        let constraint = q(&["c"]);
        assert!(
            any(inner).contains(&constraint),
            "c read n, which the outer trial supposes"
        );
        assert!(
            !own(inner).contains(&constraint),
            "c read nothing q's own trial supposes"
        );
    }

    #[test]
    fn a_solve_the_trial_deferred_did_not_depend_on_it() {
        let inputs = under_r(
            [
                ("s", solve(input("problem"), [read(&["n"])], [read(&["c"])])),
                ("n", solved_int(read(&["s"]), 0)),
                ("c", cell([read(&["n"]), read(&["d", "k"])])),
                ("d", scope("d.m")),
            ],
            [
                (
                    named("d.m"),
                    members([
                        (step("k"), solved_int(read(&["ds"]), 0)),
                        (
                            step("ds"),
                            solve(input("dp"), [read(&["k"])], [read(&["dc"])]),
                        ),
                        (step("dc"), cell([read(&["k"])])),
                    ]),
                ),
                (named("problem"), one_candidate(&[1], 1)),
                (named("dp"), one_candidate(&[5], 1)),
            ],
        );
        let solve = at(&["s"]);
        let mut reference = Reference::new(inputs);
        reference.answer(&solve).expect("the design is valid");
        let [trial] = reference.trials(&solve) else {
            panic!("one trial")
        };
        let deferred: Vec<&ModelPath> = trial.deferrals().iter().map(|at| &at.path).collect();
        assert_eq!(deferred, [&at(&["d", "ds"])], "the trial deferred d/ds");
        assert_eq!(
            own(trial),
            set([at(&["n"]), at(&["c"])]),
            "d/ds and d/k answer as in the snapshot"
        );
    }
}
