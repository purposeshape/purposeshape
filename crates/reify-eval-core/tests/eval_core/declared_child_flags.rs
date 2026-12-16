//! Whether finding a child a body declared depended, read through a view
//! (contract 6). Leo's ruling of 2026-12-16 (esc-11412-1, Q2): it depended
//! exactly when finding the body's own place depended, or an answer the
//! body had already been given when it first declared the child depended;
//! an answer to the request that declares the child is not yet given then.

use reify_eval_core::{Binding, Builder, Core, Declaration, Input, InputKey, Kind, Step};

use crate::probe::{self, Log, Probe, Saw};
use crate::toy::{self, Cell, Part};

fn builder() -> Builder {
    toy::with_calls()
        .kind::<Probe>()
        .expect("the probe's kind id is its own")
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
