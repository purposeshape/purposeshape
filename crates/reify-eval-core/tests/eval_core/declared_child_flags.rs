//! Whether finding a child a body declared depended, read through a view
//! (contract 6). Leo's ruling of 2026-12-16 (esc-11412-1, Q2): it depended
//! exactly when finding the body's own place depended, or an answer the
//! body had already been given when it first declared the child depended;
//! an answer to the request that declares the child is not yet given then.

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId, Outcome,
    Produced, Ref, Step,
};

use crate::probe::{self, Log, Probe, Saw};
use crate::toy::{self, Cell, Contented, Part};

fn builder() -> Builder {
    toy::with_calls()
        .kind::<Probe>()
        .and_then(|builder| builder.kind::<ChildrenThenView>())
        .expect("the kinds of this module have ids of their own")
}

/// A binding to the place `steps` down from the bound node's declarer,
/// any of them a call's step.
fn down(steps: &[Step]) -> Binding {
    Binding::Declarer(steps.to_vec())
}

/// The log of the probe at root/p.
fn probed(core: &mut Core, inputs: Vec<(InputKey, Input)>) -> Log {
    let snapshot = core.snapshot(inputs);
    toy::value_of::<Log>(toy::answer_alone(core, &snapshot, &toy::member("p")))
}

/// Under root "root": n is a cell over the input "n0"; m is a call over
/// the constant 3 whose binding `toy::BESIDE` names n, with site [1]
/// declaring a cell given the sum in the request that also reads n, and
/// site [2] declaring a cell given the sum in a request of its own; p is a
/// probe supposing n to be 5 and reading m/[1], m/[2] and m through its
/// view.
#[test]
fn a_child_declared_in_the_request_that_reads_the_supposed_place_did_not_depend_and_one_declared_after_did()
 {
    let calls = toy::Calls(vec![
        toy::site(&[1], false, 0, Declaration::new(Cell::ID)).reading_beside(),
        toy::site(&[2], false, 0, Declaration::new(Cell::ID)),
    ]);
    let m =
        toy::call([toy::constant(3)], toy::input("calls")).bind(toy::BESIDE, toy::sibling(&["n"]));
    let child = |sites: &[u64]| down(&[Step::named("m"), toy::call_step(sites, None)]);
    let p = probe::probe(
        toy::input("problem"),
        [toy::sibling(&["n"])],
        [child(&[1]), child(&[2]), toy::sibling(&["m"])],
    );
    let [members, root] = toy::root_scope(
        "root",
        toy::members([("n", toy::cell(&["n0"])), ("m", m), ("p", p)]),
    );
    let inputs = vec![
        members,
        root,
        toy::named("n0", 1_i64),
        toy::named("calls", calls),
        toy::named("problem", toy::problem([vec![Part::Int(5)]], 3)),
    ];

    let Log(trials) = probed(&mut builder().build(), inputs);
    let [trial] = trials.as_slice() else {
        panic!("one candidate, one trial: {trials:?}");
    };
    let [first, second, call] = trial.as_slice() else {
        panic!("three constraints, three reads: {trial:?}");
    };
    assert_eq!(
        *first,
        Saw::int(3, false),
        "m/[1] was declared in the request that also read n, before that request's \
         answers were given, and its own work read nothing the view supposes"
    );
    assert_eq!(
        *second,
        Saw::int(3, true),
        "m/[2] was declared after m's run had been given n, which the view supposes"
    );
    assert_eq!(
        *call,
        Saw::int(3 + 5 + 3 + 3, true),
        "m adds its sum, n as the view supposes it and both children's values, and it read n"
    );
}

/// Declares and reads, each in a request of its own, the child "c", a
/// cell over the constant 1, and the child "d", a cell over what its own
/// binding "v" names, passed down. Only then, since a body that has opened
/// a view reads only through its views (O9), it opens a view supposing its
/// unknown "u0" to be 7 and reads the i64 at "w" through it. It answers
/// the sum of the three, or the first of them that is not a value.
struct ChildrenThenView;

impl Kind for ChildrenThenView {
    type Out = i64;
    const ID: KindId = KindId("declared_child_flags.children_then_view");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let c = toy::cell_over([toy::constant(1)]);
        let c = cx.child::<i64>(Step::named("c"), c).await;
        let d = toy::cell_over([Binding::Passed(Ref::binding("v"))]);
        let d = cx.child::<i64>(Step::named("d"), d).await;
        let view = cx.suppose(toy::supposing(&[Part::Int(7)]));
        let w = view.read::<i64>(&Ref::binding("w")).await.outcome;
        let mut sum = 0;
        for read in [c, d, w] {
            match read {
                Outcome::Value(value) => sum += *value,
                other => return Produced::Deterministic(other),
            }
        }
        Produced::Deterministic(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Under root "root": u, t and s are cells over inputs; x declares c and
/// d by its run, d over x's binding v (naming t), then opens a view
/// supposing its u0 (naming u) and reads its w (naming u) through it; p is
/// a probe supposing s to be 9 and reading x/c, x/d and x through its
/// view. Under p's view, x takes in nothing that depended on p's own
/// substitution before it opens its view, so it defers to its answer in
/// the snapshot (contract 6, `Executor::defer`); the children its run
/// declared under p's view before it got there stay declared.
///
/// This pins point 2 of task #12207: the flag of a child a deferring
/// opener declared, read through the view it was met under, is the ruled
/// one (it did not depend). An opener cannot declare a child after its
/// view (O9), so its work under the view declares every child its run
/// declares before it gets to its view and defers; those children are
/// then served as that work declared them, with what it had been given.
#[test]
fn children_a_deferring_opener_declared_before_its_view_did_not_depend_on_the_view_it_was_met_under()
 {
    let x = Declaration::new(ChildrenThenView::ID)
        .bind("u0", toy::sibling(&["u"]))
        .bind("w", toy::sibling(&["u"]))
        .bind("v", toy::sibling(&["t"]));
    let below_x = |name: &str| toy::sibling(&["x", name]);
    let p = probe::probe(
        toy::input("problem"),
        [toy::sibling(&["s"])],
        [below_x("c"), below_x("d"), toy::sibling(&["x"])],
    );
    let [members, root] = toy::root_scope(
        "root",
        toy::members([
            ("u", toy::cell(&["u.in"])),
            ("t", toy::cell(&["t.in"])),
            ("s", toy::cell(&["s.in"])),
            ("x", x),
            ("p", p),
        ]),
    );
    let inputs = vec![
        members,
        root,
        toy::named("u.in", 4_i64),
        toy::named("t.in", 2_i64),
        toy::named("s.in", 0_i64),
        toy::named("problem", toy::problem([vec![Part::Int(9)]], 3)),
    ];

    let Log(trials) = probed(&mut builder().build(), inputs);
    assert_eq!(
        trials,
        vec![vec![
            Saw::int(1, false),
            Saw::int(2, false),
            Saw::int(1 + 2 + 7, false),
        ]],
        "x/c over a constant and x/d over t did not depend, x declared both before it \
         depended on anything, and x answers as in the snapshot"
    );
}
