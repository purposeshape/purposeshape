//! An outside engine's version in the key (contract 5.1, 5.3): a section a
//! body asks for on a resource is a step of the body's key that holds the
//! outside engine the resource states, so a result is found only on a core
//! whose resource states the same engine. Each test answers on a first core
//! whose `Versioned` states version "1", each place in its own request run
//! to rest, then asks again on a second core built on that core's store,
//! and compares with a fresh core on an empty store.

use std::any::type_name;

use reify_eval_core::{
    Answer, Builder, Core, Cx, Declaration, Erased, Hash128, Input, InputKey, Kind, KindId,
    Outcome, OutsideEngine, OutsideFailure, Path, Produced, Read, Ref, ResourceDeath, Section,
    Snapshot, Store, Substitution,
};

use crate::toy::{self, Cell, Contented, Part, Scope, Solution, Solve, Solved};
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
    answer_alone_at_rest(core, &snapshot, &toy::member(at))
}

/// The answer at `at` to a fresh request for it alone on `snapshot`, run
/// until no section is running (`toy::evaluate_to_rest`), the request
/// left live. Unlike `toy::answer_alone`, which runs to idle and asserts
/// the core is idle.
fn answer_alone_at_rest(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Answer<Erased> {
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

/// Contract 5.5: a make that panics leaves the resource dead, stating no
/// engine, so a lookup misses past the section step and the body runs.
#[test]
fn a_kind_that_ran_a_section_finds_nothing_on_a_core_whose_resource_make_panicked() {
    let (first, answered) = first(3, "e");
    assert_eq!(answered, 3);

    let mut second = builder().on_store(first.into_store()).build();
    second.add_resource(|| -> (Versioned, OutsideEngine) { panic!("the engine could not load") });
    let dead = OutsideFailure::ResourceDead {
        resource: type_name::<Versioned>(),
        death: ResourceDeath::MakePanicked {
            message: String::from("the engine could not load"),
        },
    };
    assert_eq!(
        toy::pending(answer(&mut second, 3, "e")),
        dead,
        "the resource states no engine, so the stored result is not found and the body meets the \
         dead resource"
    );
    assert_eq!(engine_cell_runs(&second), 1);
}

/// Runs a section on `Versioned` that panics, killing it.
struct KillsVersioned;

impl Kind for KillsVersioned {
    type Out = i64;
    const ID: KindId = KindId("engines.kills_versioned");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let made = cx
            .exclusive(|_: &mut Versioned, _: &Section<Versioned>| -> i64 {
                panic!("the versioned engine broke")
            })
            .await;
        Produced::Deterministic(Outcome::of(made))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A resource that stated its engine and then died still states it, so
/// a stored result behind a section on it is found with no body run, as
/// built: what a section's step holds is the engine the resource stated
/// when it was added, and a death after that does not change it.
#[test]
fn a_kind_that_ran_a_section_is_found_on_a_core_whose_resource_stated_the_same_engine_and_then_died()
 {
    let (first, answered) = first(3, "e");
    assert_eq!(answered, 3);

    let mut second = builder()
        .kind::<KillsVersioned>()
        .expect("a kind of the test's own")
        .on_store(first.into_store())
        .build();
    versioned::add_versioned(&mut second, "1");
    let killer = toy::at("killer");
    let snapshot = second.snapshot([toy::root("killer", Declaration::new(KillsVersioned::ID))]);
    match toy::pending(answer_alone_at_rest(&mut second, &snapshot, &killer)) {
        OutsideFailure::SectionPanicked { resource, .. } => {
            assert_eq!(resource, type_name::<Versioned>());
        }
        other => panic!("expected the killing section to panic, got {other:?}"),
    }

    let dead = OutsideFailure::ResourceDead {
        resource: type_name::<Versioned>(),
        death: ResourceDeath::SectionPanicked {
            message: String::from("the versioned engine broke"),
        },
    };
    assert_eq!(
        toy::pending(answer(&mut second, 4, "e")),
        dead,
        "the resource is dead before the lookup: a section on it fails"
    );
    assert_eq!(engine_cell_runs(&second), 1);

    assert_eq!(value(answer(&mut second, 3, "e")), 3);
    assert_eq!(
        engine_cell_runs(&second),
        1,
        "the dead resource still states version 1, so the stored result is found"
    );
}

/// Ruling 3.4: an answer read the places its body asked for, and a
/// section step is no place.
#[test]
fn core_reads_lists_no_section_step() {
    let snapshot_reads = |core: &mut Core| {
        let snapshot = core.snapshot(design(3));
        let e = toy::member("e");
        assert_eq!(value(answer_alone_at_rest(core, &snapshot, &e)), 3);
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

/// A core with the engine cell, scopes, the toy solve and its int
/// unknowns, on `store`, its `Versioned` stating `versioned::ENGINE` at
/// `version`.
fn solving_at(store: Store, version: &str) -> Core {
    let mut core = Builder::new()
        .kind::<EngineCell>()
        .and_then(|builder| builder.kind::<Scope>())
        .and_then(|builder| builder.kind::<Solve>())
        .and_then(|builder| builder.kind::<Solved<i64>>())
        .expect("distinct kinds")
        .on_store(store)
        .build();
    versioned::add_versioned(&mut core, version);
    core
}

/// The solution at root/solve, a solve over u tried at 1, 2 and 3, on a
/// fresh snapshot. Its one constraint is the engine cell c = u - 2, as
/// `through_c` says, or u itself. c runs its section under the trials at
/// 1 and 3, where its value is not 0: at version "1" the solve holds at 2,
/// and at version "2", which negates c there, at 1. Directly, no kind
/// runs under a trial, and the solve holds at 1 at either version.
fn solved(core: &mut Core, through_c: bool) -> Solution {
    let constraint = match through_c {
        true => toy::sibling(&["c"]),
        false => toy::sibling(&["u"]),
    };
    let mut inputs = vec![toy::named(
        "problem",
        toy::problem([1, 2, 3].map(|u| vec![Part::Int(u)]), 1),
    )];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            (
                "solve",
                toy::solve(toy::input("problem"), [toy::sibling(&["u"])], [constraint]),
            ),
            ("u", toy::solved_int(toy::sibling(&["solve"]), 0)),
            (
                "c",
                versioned::engine_cell_over([toy::sibling(&["u"]), toy::constant(-2)]),
            ),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    toy::value_of(answer_alone_at_rest(core, &snapshot, &toy::member("solve")))
}

/// The solution of one int, `u`.
fn solved_at(u: i64) -> Solution {
    Solution(vec![Part::Int(u)])
}

fn solve_runs(core: &Core) -> u64 {
    core.counters().body_runs(Solve::ID)
}

#[test]
fn a_solve_whose_trials_ran_a_section_is_not_found_on_a_core_whose_resource_states_another_engine_version()
 {
    let mut first = solving_at(Store::default(), "1");
    assert_eq!(solved(&mut first, true), solved_at(2), "u - 2 >= 0 at 2");

    let mut fresh = solving_at(Store::default(), "2");
    assert_eq!(
        solved(&mut fresh, true),
        solved_at(1),
        "version 2 negates c at 1: 2 - u >= 0 at 1"
    );

    let mut second = solving_at(first.into_store(), "2");
    assert_eq!(
        solved(&mut second, true),
        solved_at(1),
        "the trials ran sections on version 1, so the stored solve is not found"
    );
    assert_eq!(solve_runs(&second), 1);
}

#[test]
fn a_solve_whose_trials_ran_no_section_is_found_on_a_core_whose_resource_states_another_engine_version()
 {
    let mut first = solving_at(Store::default(), "1");
    assert_eq!(solved(&mut first, false), solved_at(1));

    let mut second = solving_at(first.into_store(), "2");
    assert_eq!(solved(&mut second, false), solved_at(1));
    assert_eq!(
        solve_runs(&second),
        0,
        "no section ran under the trials, so no engine is in the record"
    );
}

/// B runs the solve again on A's store under version "2"; C, also at
/// "2", finds what B stored. Were the record of B's trials filed where
/// A's is, its engines left out of what names it, C would find A's.
#[test]
fn a_solve_rerun_under_another_engine_version_is_found_again_under_that_version() {
    let mut a = solving_at(Store::default(), "1");
    assert_eq!(solved(&mut a, true), solved_at(2));

    let mut b = solving_at(a.into_store(), "2");
    assert_eq!(solved(&mut b, true), solved_at(1));
    assert_eq!(
        solve_runs(&b),
        1,
        "the solve stored under version 1 is not found"
    );

    let mut c = solving_at(b.into_store(), "2");
    assert_eq!(
        solved(&mut c, true),
        solved_at(1),
        "as a fresh core at 2 gives"
    );
    assert_eq!(
        solve_runs(&c),
        0,
        "the solve stored under version 2 is found under it"
    );
}

/// A view-opener that runs a section after its first read through a
/// view: it opens a view supposing u to be 5, reads k through it, then
/// answers what the `Versioned` engine makes of what it read.
struct SupposeThenCompute;

impl Kind for SupposeThenCompute {
    type Out = i64;
    const ID: KindId = KindId("engines.suppose_then_compute");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let view = cx.suppose(Substitution::of([(Ref::binding("u"), toy::supposed(5))]));
        let read = match view.read::<i64>(&Ref::binding("k")).await.outcome {
            Outcome::Value(read) => *read,
            other => return Produced::Deterministic(other),
        };
        let computed = cx
            .exclusive(move |engine: &mut Versioned, _: &Section<Versioned>| engine.compute(read))
            .await;
        Produced::Deterministic(Outcome::of(computed))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A core with the toy cell, scopes and `SupposeThenCompute`, on `store`,
/// its `Versioned` stating `versioned::ENGINE` at `version`.
fn opening_at(store: Store, version: &str) -> Core {
    let mut core = toy::with_scope()
        .kind::<SupposeThenCompute>()
        .expect("a kind of the test's own")
        .on_store(store)
        .build();
    versioned::add_versioned(&mut core, version);
    core
}

/// The i64 at root/opener, a `SupposeThenCompute` over the cells u = x
/// and k = u, at x = 1, on a fresh snapshot: k is 5 under its view.
fn opened(core: &mut Core) -> i64 {
    let mut inputs = vec![toy::named("x", 1_i64)];
    let opener = Declaration::new(SupposeThenCompute::ID)
        .bind("u", toy::sibling(&["u"]))
        .bind("k", toy::sibling(&["k"]));
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("opener", opener),
            ("u", toy::cell(&["x"])),
            ("k", toy::cell_over([toy::sibling(&["u"])])),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    value(answer_alone_at_rest(
        core,
        &snapshot,
        &toy::member("opener"),
    ))
}

fn opener_runs(core: &Core) -> u64 {
    core.counters().body_runs(SupposeThenCompute::ID)
}

#[test]
fn a_view_opener_that_ran_a_section_after_its_first_read_through_a_view_is_not_found_on_a_core_whose_resource_states_another_engine_version()
 {
    let mut first = opening_at(Store::default(), "1");
    assert_eq!(opened(&mut first), 5, "version 1 gives what k read");

    let mut fresh = opening_at(Store::default(), "2");
    assert_eq!(opened(&mut fresh), -5, "version 2 negates it");

    let mut second = opening_at(first.into_store(), "2");
    assert_eq!(
        opened(&mut second),
        -5,
        "the opener's own section ran on version 1 after its first read through a view, so its \
         record does not apply"
    );
    assert_eq!(opener_runs(&second), 1);
}

#[test]
fn a_view_opener_that_ran_a_section_after_its_first_read_through_a_view_is_found_on_a_core_whose_resource_states_the_same_engine()
 {
    let mut first = opening_at(Store::default(), "1");
    assert_eq!(opened(&mut first), 5);

    let mut second = opening_at(first.into_store(), "1");
    assert_eq!(opened(&mut second), 5);
    assert_eq!(opener_runs(&second), 0, "its record applies");
}
