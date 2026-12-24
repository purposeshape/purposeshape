//! An outside engine's version in the key (proposed contract 5.1, 5.3):
//! a section a body asks for on a resource is a step of the body's key
//! that holds the outside engine the resource states, so a result is
//! found only on a core whose resource states the same engine. Each test
//! answers on a first core whose `Versioned` states version "1", each
//! place in its own request run to rest, then asks again on a second core
//! built on that core's store, and compares with a fresh core on an empty
//! store.

use std::any::type_name;

use reify_eval_core::{
    Answer, Builder, Core, Erased, Input, InputKey, Kind, OutsideFailure, Path, Read, Snapshot,
    Store,
};

use crate::toy::{self, Cell};
use crate::versioned::{self, EngineCell, Versioned};

/// `root { e = engine_cell[x], c = cell[x] }`, at x = `x`.
fn design(x: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("x", x)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("e", versioned::engine_cell_over([toy::input("x")])),
            ("c", toy::cell(&["x"])),
        ]),
    ));
    inputs
}

fn builder() -> Builder {
    toy::with_scope()
        .kind::<EngineCell>()
        .expect("the engine cell's id is its own")
}

/// A core on `store` whose `Versioned` states the engine `name` at
/// `version`.
fn stating(store: Store, name: &str, version: &str) -> Core {
    let mut core = builder().on_store(store).build();
    versioned::add_versioned_named(&mut core, name, version);
    core
}

/// A core on `store` whose `Versioned` states `versioned::ENGINE` at
/// `version`.
fn at_version(store: Store, version: &str) -> Core {
    stating(store, versioned::ENGINE, version)
}

/// The answer at member `at` of `design(x)`, asked alone on a fresh
/// snapshot.
fn answer(core: &mut Core, x: i64, at: &str) -> Answer<Erased> {
    let snapshot = core.snapshot(design(x));
    answer_alone(core, &snapshot, &toy::member(at))
}

/// The answer at `at` to a fresh request for it alone on `snapshot`, run
/// until no section is running.
fn answer_alone(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Answer<Erased> {
    let (request, events) = toy::evaluate_to_rest(core, snapshot, &[at]);
    toy::the_answer(&events, &request, at)
}

fn value(answer: Answer<Erased>) -> i64 {
    toy::value_of(answer)
}

/// A core at version "1" that has answered `at` of `design(x)`.
fn first(x: i64, at: &str) -> (Core, i64) {
    let mut core = at_version(Store::default(), "1");
    let answered = value(answer(&mut core, x, at));
    (core, answered)
}

fn engine_cell_runs(core: &Core) -> u64 {
    core.counters().body_runs(EngineCell::ID)
}

#[test]
fn a_kind_that_ran_a_section_finds_nothing_on_a_core_whose_resource_states_another_engine_version()
{
    let (first, answered) = first(3, "e");
    assert_eq!(answered, 3, "version 1 gives the value");

    let mut fresh = at_version(Store::default(), "2");
    assert_eq!(
        value(answer(&mut fresh, 3, "e")),
        -3,
        "version 2 negates it"
    );

    let mut second = at_version(first.into_store(), "2");
    assert_eq!(
        value(answer(&mut second, 3, "e")),
        -3,
        "the stored result was computed by version 1, so it is not found"
    );
    assert_eq!(engine_cell_runs(&second), 1);
    assert_eq!(second.counters().sections(), 1);
}

#[test]
fn a_kind_that_ran_a_section_finds_nothing_on_a_core_whose_resource_states_another_engine_name() {
    let (first, answered) = first(3, "e");
    assert_eq!(answered, 3);

    let mut second = stating(first.into_store(), "toy.versioned.other", "1");
    assert_eq!(value(answer(&mut second, 3, "e")), 3);
    assert_eq!(
        engine_cell_runs(&second),
        1,
        "the stored result was computed by another engine, so it is not found"
    );
    assert_eq!(second.counters().sections(), 1);
}

#[test]
fn a_kind_that_ran_a_section_is_found_on_a_core_whose_resource_states_the_same_engine() {
    let (first, answered) = first(3, "e");
    assert_eq!(answered, 3);

    let mut second = at_version(first.into_store(), "1");
    assert_eq!(value(answer(&mut second, 3, "e")), 3);
    assert_eq!(engine_cell_runs(&second), 0);
    assert_eq!(second.counters().sections(), 0);
}

#[test]
fn a_kind_that_ran_no_section_is_found_on_a_core_whose_resource_states_another_engine_version() {
    let (first, answered) = first(3, "c");
    assert_eq!(answered, 3);

    let mut second = at_version(first.into_store(), "2");
    assert_eq!(value(answer(&mut second, 3, "c")), 3);
    assert_eq!(
        second.counters().body_runs(Cell::ID),
        0,
        "the cell asked for no section, so no engine is in its key"
    );
}

#[test]
fn a_run_of_an_engine_cell_that_took_its_branch_with_no_section_is_found_on_a_core_whose_resource_states_another_engine_version()
 {
    let (first, answered) = first(0, "e");
    assert_eq!(answered, 0);
    assert_eq!(first.counters().sections(), 0);

    let mut second = at_version(first.into_store(), "2");
    assert_eq!(value(answer(&mut second, 0, "e")), 0);
    assert_eq!(
        engine_cell_runs(&second),
        0,
        "this run asked for no section, so no engine is in its key"
    );
}

#[test]
fn a_kind_that_ran_a_section_finds_nothing_on_a_core_without_that_resource() {
    let (first, answered) = first(3, "e");
    assert_eq!(answered, 3);

    let mut second = builder().on_store(first.into_store()).build();
    let missing = OutsideFailure::NoResource {
        resource: type_name::<Versioned>(),
    };
    assert_eq!(
        toy::pending(answer(&mut second, 3, "e")),
        missing,
        "a fresh run fails outside the inputs, so the stored result is not found"
    );
    assert_eq!(engine_cell_runs(&second), 1);
}

/// Ruling 3.4: an answer read the places its body asked for, and a
/// section step is no place.
#[test]
fn core_reads_lists_no_section_step() {
    let snapshot_reads = |core: &mut Core| {
        let snapshot = core.snapshot(design(3));
        let e = toy::member("e");
        assert_eq!(value(answer_alone(core, &snapshot, &e)), 3);
        core.reads(&snapshot, &e)
    };
    let x = [Read::Input(InputKey::named("x"))];

    let mut ran = at_version(Store::default(), "1");
    assert_eq!(snapshot_reads(&mut ran), x);
    assert_eq!(ran.counters().sections(), 1);

    let mut found = at_version(ran.into_store(), "1");
    assert_eq!(snapshot_reads(&mut found), x);
    assert_eq!(engine_cell_runs(&found), 0, "the second core found it");
}
