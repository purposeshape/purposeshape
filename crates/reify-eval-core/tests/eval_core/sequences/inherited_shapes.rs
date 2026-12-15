//! The census of what a new snapshot inherits (contract 4.4, 7.1, leaves
//! μ₁ and μ₂), from what the reference interpreter read answering the
//! snapshot edited from and the new one, with no code shared with the core.
//! A node is kept in a snapshot where a live request demanded it, or a
//! demanded answer reads it, directly or through what it reads. Once a
//! request that inherited is answered in full, the census looks for the two
//! shapes the order of confirming turns on, a change that stops at a node
//! answering the same and a reader that leaves a place it read before, and
//! for the two that inheriting a declarer turns on: a node answering alike
//! whose run comes to declare a child it did not, or stops declaring one;
//! and for the one that inheriting a view-opener turns on: a kept solve,
//! something its trials rested on coming to read its unknown (leaf ν).

use std::collections::BTreeSet;

use super::design::{Inputs, Key, ModelPath, ToyKind};
use super::reach::Shape;
use super::reference::{Reached, Reference};
use super::trials_rested_on::{RestedOn, member_came_to_read_the_solve};

/// One of the two snapshots: its inputs, the reference that answers it,
/// and the paths demanded of it. On the snapshot edited from, those are
/// the live requests' the new one inherits from; on the new one, the
/// request's that inherited.
pub struct Side<'a> {
    pub inputs: &'a Inputs,
    pub reference: &'a mut Reference,
    pub demanded: &'a [ModelPath],
}

/// The shapes a request on `later`, which inherited from `earlier`,
/// reached.
pub fn shapes(earlier: Side<'_>, later: Side<'_>) -> BTreeSet<Shape> {
    let changed = changed_keys(earlier.inputs, later.inputs);
    let read_before = read_from(earlier.reference, earlier.demanded);
    let read_after = read_from(later.reference, later.demanded);
    let mut reached = BTreeSet::new();
    let stopped = read_before.intersection(&read_after).any(|node| {
        reads_any(later.reference, node, &changed)
            && answers_alike(earlier.reference, later.reference, node)
    });
    if stopped {
        reached.insert(Shape::InheritedChangeStoppedAtUnchanged);
    }
    let kept = with_demand(read_before, earlier.demanded);
    let answered = with_demand(read_after, later.demanded);
    let left = kept
        .intersection(&answered)
        .any(|node| left_a_place(earlier.reference, later.reference, node));
    if left {
        reached.insert(Shape::InheritedReaderLeftBranch);
    }
    for node in kept.intersection(&answered) {
        if !answers_alike(earlier.reference, later.reference, node) {
            continue;
        }
        let before = earlier.reference.steps_declared_by(node);
        let after = later.reference.steps_declared_by(node);
        if before.iter().any(|step| !after.contains(step)) {
            reached.insert(Shape::InheritedChildDisappeared);
        }
        if after.iter().any(|step| !before.contains(step)) {
            reached.insert(Shape::InheritedChildAppeared);
        }
    }
    let came_to_read = kept
        .intersection(&answered)
        .any(|node| rested_on_came_to_read(earlier.reference, later.reference, node));
    if came_to_read {
        reached.insert(Shape::InheritedSolveRestedOnCameToReadItsUnknown);
    }
    reached
}

/// Whether `node` is a solve whose trials in `earlier` rested on a node
/// that, answered in `later` outside any view, reads the solve, directly or
/// through what it reads, as through the solve's unknown.
fn rested_on_came_to_read(
    earlier: &mut Reference,
    later: &mut Reference,
    node: &ModelPath,
) -> bool {
    let is_solve = earlier
        .answer(node)
        .is_ok_and(|answer| matches!(answer.node, Some(ToyKind::Solve(_))));
    let Some(rested_on) = is_solve.then(|| RestedOn::of(earlier, node)).flatten() else {
        return false;
    };
    member_came_to_read_the_solve(&rested_on, |member| {
        let _judged_by_the_case_check = later.answer(member);
        read_from(later, std::slice::from_ref(member)).contains(node)
    })
}

/// Every input the answers at `demanded` read in `reference`, directly
/// or through what they read.
pub fn inputs_read(reference: &mut Reference, demanded: &[ModelPath]) -> BTreeSet<Key> {
    let places = places_reached(reference, demanded);
    let read = places
        .iter()
        .flat_map(|place| reference.inputs_read_by(place));
    read.cloned().collect()
}

/// `demanded`, and every place the answers there read in `reference`,
/// directly or through what they read.
pub fn places_reached(reference: &mut Reference, demanded: &[ModelPath]) -> BTreeSet<ModelPath> {
    for path in demanded {
        let _judged_by_the_case_check = reference.answer(path);
    }
    with_demand(read_from(reference, demanded), demanded)
}

/// Each of `paths` whose work in `reference` reaches a place, with the
/// first it reaches, in the order of the paths.
pub fn readers(reference: &mut Reference, paths: &[ModelPath]) -> Vec<(ModelPath, ModelPath)> {
    let distinct: BTreeSet<&ModelPath> = paths.iter().collect();
    let mut readers = Vec::new();
    for path in distinct {
        let _judged_by_the_case_check = reference.answer(path);
        if let Some(first) = reference.reached_by(path).first() {
            readers.push((path.clone(), first.path().clone()));
        }
    }
    readers
}

/// The keys whose input differs between `earlier` and `later`, set,
/// changed or removed.
pub fn changed_keys(earlier: &Inputs, later: &Inputs) -> BTreeSet<Key> {
    let keys = earlier.keys().chain(later.keys());
    keys.filter(|key| earlier.get(*key) != later.get(*key))
        .cloned()
        .collect()
}

/// The places `from`'s answers read, directly or through what they read:
/// each reached by at least one read.
fn read_from(reference: &Reference, from: &[ModelPath]) -> BTreeSet<ModelPath> {
    let mut read = BTreeSet::new();
    let mut pending: Vec<&ModelPath> = from.iter().collect();
    while let Some(node) = pending.pop() {
        for place in reference.reached_by(node).iter().map(Reached::path) {
            if read.insert(place.clone()) {
                pending.push(place);
            }
        }
    }
    read
}

fn with_demand(mut places: BTreeSet<ModelPath>, demanded: &[ModelPath]) -> BTreeSet<ModelPath> {
    places.extend(demanded.iter().cloned());
    places
}

/// Whether the node at `node`, or a place it reads directly or through
/// what it reads, reads one of `keys`.
fn reads_any(reference: &Reference, node: &ModelPath, keys: &BTreeSet<Key>) -> bool {
    let mut reaches = read_from(reference, std::slice::from_ref(node));
    reaches.insert(node.clone());
    reaches.iter().any(|place| {
        reference
            .inputs_read_by(place)
            .any(|key| keys.contains(key))
    })
}

/// Whether `node` answers alike in both references.
fn answers_alike(earlier: &mut Reference, later: &mut Reference, node: &ModelPath) -> bool {
    match (earlier.answer(node), later.answer(node)) {
        (Ok(before), Ok(after)) => before == after,
        _ => false,
    }
}

/// Whether the work of `node` in `earlier` reached a place its work in
/// `later` did not.
fn left_a_place(earlier: &Reference, later: &Reference, node: &ModelPath) -> bool {
    let after: BTreeSet<&ModelPath> = later.reached_by(node).iter().map(Reached::path).collect();
    let mut before = earlier.reached_by(node).iter().map(Reached::path);
    before.any(|place| !after.contains(place))
}

mod tests {
    use super::super::case::{Case, HostEvent, Then};
    use super::super::design::*;
    use super::super::reach::{Reach, Shape};
    use super::super::session::{check, toy_core};

    /// Root scope "r": h, the input g divided by 100; p, h plus the input
    /// "own"; c, a collection of two cells over "x" and "y"; "detailed", a
    /// cell over the input d; and the picker q, reading the element of c at
    /// what "detailed" answers. With g = 30 and d = 0, h is 0 and q reads
    /// c/[0].
    fn design() -> Inputs {
        let r = |steps: &[&str]| declarer(steps.iter().map(|name| step(name)));
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("h"), divided(cell([input("g")]), input("hundred"))),
                    (step("p"), cell([r(&["h"]), input("own")])),
                    (step("c"), collection(input("two"), input("element"))),
                    (step("detailed"), cell([input("d")])),
                    (step("q"), picker(r(&["detailed"]), r(&["c"]))),
                ]),
            ),
            (named("element"), declaration(cell([input("x")]))),
            (named("g"), int(30)),
            (named("hundred"), int(100)),
            (named("own"), int(1)),
            (named("two"), int(2)),
            (named("d"), int(0)),
            (named("x"), int(5)),
        ])
    }

    fn r(steps: &[&str]) -> ModelPath {
        path("r", steps.iter().map(|name| step(name)))
    }

    /// p and q demanded and left `then`, the edit `changes`, and p and q
    /// demanded on the edit.
    fn left_then_edited(then: Then, changes: Vec<(Key, Option<Val>)>) -> Reach {
        let demand = || vec![r(&["p"]), r(&["q"])];
        let case = Case {
            inputs: design(),
            events: vec![
                HostEvent::Evaluate {
                    on: 0,
                    paths: demand(),
                    budget: None,
                    then,
                },
                HostEvent::Edit { from: 0, changes },
                HostEvent::Evaluate {
                    on: 1,
                    paths: demand(),
                    budget: None,
                    then: Then::End,
                },
            ],
        };
        check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"))
    }

    /// g goes to 31, which leaves h at 0, and d to 1, so q reads c/[1].
    fn g_and_d() -> Vec<(Key, Option<Val>)> {
        vec![(named("g"), Some(int(31))), (named("d"), Some(int(1)))]
    }

    #[test]
    fn an_edit_of_a_snapshot_with_a_live_answered_request_inherits_and_reaches_both_shapes() {
        let reach = left_then_edited(Then::Leave, g_and_d());
        let shapes = [
            Shape::Inherited,
            Shape::InheritedChangeStoppedAtUnchanged,
            Shape::InheritedReaderLeftBranch,
        ];
        for shape in shapes {
            assert_eq!(reach.count(shape), 1, "{shape:?}: {reach:?}");
        }
        assert!(reach.count(Shape::AnswerRederived) > 0, "{reach:?}");
    }

    #[test]
    fn an_edit_of_a_snapshot_whose_request_ended_inherits_nothing() {
        let reach = left_then_edited(Then::End, g_and_d());
        let shapes = [
            Shape::Inherited,
            Shape::InheritedChangeStoppedAtUnchanged,
            Shape::InheritedReaderLeftBranch,
        ];
        for shape in shapes {
            assert_eq!(reach.count(shape), 0, "{shape:?}: {reach:?}");
        }
    }

    #[test]
    fn an_edit_of_a_limit_setting_inherits() {
        let mut changes = g_and_d();
        changes.push((depth_limit(), Some(bound(5))));
        let reach = left_then_edited(Then::Leave, changes);
        assert_eq!(reach.count(Shape::Inherited), 1, "{reach:?}");
    }

    /// G0 at seed 126 of REIFY_EVAL_CORE_SEQUENCES=2000, shrunk: the
    /// first request on snapshot 2, given a budget of 8 paths, inherits
    /// what the live request on snapshot 1 keeps, so it resolves fewer
    /// paths than a fresh reference needs and is answered within the
    /// budget. The budget check must judge it as a request that shares its
    /// resolutions, not as one that must be ended.
    #[rustfmt::skip]
    #[test]
    fn g0_case_from_seed_126() {
        let case = Case {
            inputs: inputs([
            ]),
            events: vec![
                HostEvent::Edit { from: 0, changes: vec![(root("r0"), Some(declaration(scope("s18")))), (named("s18"), Some(members([(step("m2"), cell([declarer([step("m1"), index(0)])])), (step("m4"), cell([declarer([step("m3")])]))])))] },
                HostEvent::Evaluate { on: 1, paths: vec![path("r0", [])], budget: None, then: Then::Leave },
                HostEvent::Edit { from: 1, changes: vec![(named("pk6"), Some(calls_value([])))] },
                HostEvent::Evaluate { on: 2, paths: vec![path("r0", [step("m4")]), path("r0", []), path("r0", [step("m2"), reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("nest".into())), step("elems"), index(0)])], budget: Some(8), then: Then::End },
            ],
        };
        if let Err(mismatch) = check(&case, &toy_core) { panic!("{mismatch}") }
    }

    /// Root scope "r" whose member k is a call over the input a, declaring
    /// its children while the input flag reads true: at its one site [1],
    /// a cell over the call's sum divided by the input big, so the child
    /// adds 0 and k answers a either way.
    fn a_call_on_a_flag(holds: bool) -> Inputs {
        let child = divided(cell([]), input("big"));
        let k = when(call([input("a")], input("calls")), input("flag"));
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (named("r.m"), members([(step("k"), k)])),
            (named("calls"), calls_value([site(&[1], false, 0, child)])),
            (named("a"), int(3)),
            (named("big"), int(1000)),
            (named("flag"), flag(holds)),
        ])
    }

    /// k demanded on `a_call_on_a_flag(holds)` and left live, the edit
    /// `changes`, and k demanded on the edit.
    fn flag_flipped_from(holds: bool, changes: Vec<(Key, Option<Val>)>) -> Reach {
        let demand = || vec![r(&["k"])];
        let case = Case {
            inputs: a_call_on_a_flag(holds),
            events: vec![
                HostEvent::Evaluate {
                    on: 0,
                    paths: demand(),
                    budget: None,
                    then: Then::Leave,
                },
                HostEvent::Edit { from: 0, changes },
                HostEvent::Evaluate {
                    on: 1,
                    paths: demand(),
                    budget: None,
                    then: Then::End,
                },
            ],
        };
        check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"))
    }

    /// The edit that sets flag to `to`.
    fn flag_set(to: bool) -> (Key, Option<Val>) {
        (named("flag"), Some(flag(to)))
    }

    #[test]
    fn a_declarer_answering_alike_that_stops_declaring_a_child_reaches_disappeared() {
        let reach = flag_flipped_from(true, vec![flag_set(false)]);
        assert_eq!(reach.count(Shape::Inherited), 1, "{reach:?}");
        assert_eq!(
            reach.count(Shape::InheritedChildDisappeared),
            1,
            "{reach:?}"
        );
        assert_eq!(reach.count(Shape::InheritedChildAppeared), 0, "{reach:?}");
    }

    #[test]
    fn a_declarer_answering_alike_that_comes_to_declare_a_child_reaches_appeared() {
        let reach = flag_flipped_from(false, vec![flag_set(true)]);
        assert_eq!(reach.count(Shape::Inherited), 1, "{reach:?}");
        assert_eq!(reach.count(Shape::InheritedChildAppeared), 1, "{reach:?}");
        assert_eq!(
            reach.count(Shape::InheritedChildDisappeared),
            0,
            "{reach:?}"
        );
    }

    #[test]
    fn a_declarer_whose_answer_changes_reaches_neither_child_shape() {
        for from in [true, false] {
            let changes = vec![flag_set(!from), (named("a"), Some(int(4)))];
            let reach = flag_flipped_from(from, changes);
            assert_eq!(reach.count(Shape::Inherited), 1, "{reach:?}");
            let shapes = [
                Shape::InheritedChildDisappeared,
                Shape::InheritedChildAppeared,
            ];
            for shape in shapes {
                assert_eq!(reach.count(shape), 0, "{shape:?} from {from}: {reach:?}");
            }
        }
    }

    /// Root scope "r" over the solve s of the int unknown x, tried at 0 to
    /// 5 against two constraints: c1, x plus the input least, and the
    /// member z of the guard "watched" on the input cond, which passes it
    /// x: z is x less 3. While cond reads false, z is absent and reads no
    /// unknown, so a trial rests on it without depending.
    fn a_solve_watching(cond: bool, least: i64) -> Inputs {
        let read = |steps: &[&str]| declarer(steps.iter().map(|name| step(name)));
        let mut watched = guard(input("cond"), "held");
        watched.bindings.insert(String::from("n"), read(&["x"]));
        let constraints = [read(&["c1"]), read(&["watched", "z"])];
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (
                        step("s"),
                        solve(input("problem"), [read(&["x"])], constraints),
                    ),
                    (step("x"), solved_int(read(&["s"]), 0)),
                    (step("c1"), cell([read(&["x"]), input("least")])),
                    (step("watched"), watched),
                ]),
            ),
            (
                named("held"),
                members([(step("z"), cell([passed("n", []), constant(int(-3))]))]),
            ),
            (
                named("problem"),
                problem((0..=5).map(|n| vec![Part::Int(n)]), 2),
            ),
            (named("cond"), flag(cond)),
            (named("least"), int(least)),
        ])
    }

    /// s demanded on `a_solve_watching(false, -2)`, where x is 2, and left
    /// `then`, the edit `changes`, and s demanded on the edit.
    fn solve_edited(then: Then, changes: Vec<(Key, Option<Val>)>) -> Reach {
        let demand = || vec![r(&["s"])];
        let case = Case {
            inputs: a_solve_watching(false, -2),
            events: vec![
                HostEvent::Evaluate {
                    on: 0,
                    paths: demand(),
                    budget: None,
                    then,
                },
                HostEvent::Edit { from: 0, changes },
                HostEvent::Evaluate {
                    on: 1,
                    paths: demand(),
                    budget: None,
                    then: Then::End,
                },
            ],
        };
        check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"))
    }

    /// cond goes to true: z, which s's trials rested on, reads x, and x is
    /// 3.
    #[test]
    fn a_kept_solve_whose_rested_on_member_comes_to_read_its_unknown_reaches_its_shape() {
        let reach = solve_edited(Then::Leave, vec![(named("cond"), Some(flag(true)))]);
        assert_eq!(reach.count(Shape::Inherited), 1, "{reach:?}");
        let shape = Shape::InheritedSolveRestedOnCameToReadItsUnknown;
        assert_eq!(reach.count(shape), 1, "{reach:?}");
    }

    /// least goes to -1, so x is 1, and z stays absent.
    #[test]
    fn a_kept_solve_none_of_whose_rested_on_members_comes_to_read_its_unknown_does_not() {
        let reach = solve_edited(Then::Leave, vec![(named("least"), Some(int(-1)))]);
        assert_eq!(reach.count(Shape::Inherited), 1, "{reach:?}");
        let shape = Shape::InheritedSolveRestedOnCameToReadItsUnknown;
        assert_eq!(reach.count(shape), 0, "{reach:?}");
    }

    #[test]
    fn a_solve_whose_request_ended_before_the_edit_does_not_reach_the_unknown_shape() {
        let reach = solve_edited(Then::End, vec![(named("cond"), Some(flag(true)))]);
        assert_eq!(reach.count(Shape::Inherited), 0, "{reach:?}");
        let shape = Shape::InheritedSolveRestedOnCameToReadItsUnknown;
        assert_eq!(reach.count(shape), 0, "{reach:?}");
    }

    /// g goes to 250, which moves h to 2: the change does not stop at h,
    /// and q reads what it read before.
    #[test]
    fn an_edit_that_changes_every_answer_it_reaches_inherits_and_reaches_neither_shape() {
        let reach = left_then_edited(Then::Leave, vec![(named("g"), Some(int(250)))]);
        assert_eq!(reach.count(Shape::Inherited), 1, "{reach:?}");
        let shapes = [
            Shape::InheritedChangeStoppedAtUnchanged,
            Shape::InheritedReaderLeftBranch,
        ];
        for shape in shapes {
            assert_eq!(reach.count(shape), 0, "{shape:?}: {reach:?}");
        }
    }
}
