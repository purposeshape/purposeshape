//! A core built on a store that already holds results, and the calls that
//! hand a core's results to one (PRD section 13 point 26, 5.2): nothing is
//! seeded into a running core.

use std::any::type_name;
use std::collections::BTreeSet;

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Declaration, Erased, Held, Input, InputKey, Kind, KindId,
    Outcome, OutsideEngine, OutsideFailure, Path, Produced, Ref, Release, Snapshot, Store,
};

use crate::toy::{
    self, Cell, Measure, NegatedCell, Part, Scope, Solution, Solve, Solved, ToyKernel, Watch,
};

/// A root scope `R` of two cells, the second reading the first.
fn scope_of_cells() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("a", 2_i64), toy::named("b", 3_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", toy::cell(&["a"])),
            ("y", toy::cell_over([toy::sibling(&["x"]), toy::input("b")])),
        ]),
    ));
    inputs
}

/// The answers at `R`/x and `R`/y, as i64s, on a fresh snapshot of
/// `scope_of_cells`.
fn cells_of(core: &mut Core) -> Vec<Answer<i64>> {
    let snapshot = core.snapshot(scope_of_cells());
    let paths = [toy::below("R", &["x"]), toy::below("R", &["y"])];
    toy::answers_to(core, &snapshot, &[&paths[0], &paths[1]])
        .into_iter()
        .map(Answer::<Erased>::downcast)
        .collect()
}

fn runs(core: &Core, kinds: &[KindId]) -> u64 {
    kinds
        .iter()
        .map(|kind| core.counters().body_runs(*kind))
        .sum()
}

/// A core that has answered `scope_of_cells`, and its answers.
fn evaluated() -> (Core, Vec<Answer<i64>>) {
    let mut core = toy::with_scope().build();
    let answers = cells_of(&mut core);
    (core, answers)
}

#[test]
fn a_core_built_on_another_core_s_store_answers_without_running_bodies() {
    let (first, answers) = evaluated();

    let mut second = toy::with_scope().on_store(first.into_store()).build();

    assert_eq!(cells_of(&mut second), answers);
    assert_eq!(runs(&second, &[Cell::ID, Scope::ID]), 0);
}

/// The toy cell's body under its id, one version later.
struct NextCell;

impl Kind for NextCell {
    type Out = i64;
    const ID: KindId = Cell::ID;
    const VERSION: u32 = Cell::VERSION + 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        <Cell as Kind>::run(cx).await
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_kind_with_the_same_id_and_a_higher_version_finds_none_of_the_first_kind_s_results() {
    let (first, answers) = evaluated();

    let mut same_version = toy::with_scope()
        .on_store(first.selected_store(|_| true))
        .build();
    assert_eq!(cells_of(&mut same_version), answers);
    assert_eq!(same_version.counters().body_runs(Cell::ID), 0);

    let next = Builder::new()
        .kind::<NextCell>()
        .and_then(|builder| builder.kind::<Scope>())
        .expect("distinct kinds");
    let mut next_version = next.on_store(first.into_store()).build();
    assert_eq!(cells_of(&mut next_version), answers);
    assert_eq!(next_version.counters().body_runs(Cell::ID), 2);
    assert_eq!(next_version.counters().body_runs(Scope::ID), 0);
}

/// A core with the cell kind `C`, scopes, the toy solve and its int
/// unknowns, on `store`.
fn solving<C: Kind>(store: Store) -> Core {
    Builder::new()
        .kind::<C>()
        .and_then(|builder| builder.kind::<Scope>())
        .and_then(|builder| builder.kind::<Solve>())
        .and_then(|builder| builder.kind::<Solved<i64>>())
        .expect("distinct kinds")
        .on_store(store)
        .build()
}

/// The solution at root/solve, a solve over u tried at 1, 2 and 3 whose
/// one constraint is the cell c = u - 2, on a fresh snapshot.
fn solved_over_a_cell(core: &mut Core) -> Solution {
    let mut inputs = vec![toy::named(
        "problem",
        toy::problem([1, 2, 3].map(|u| vec![Part::Int(u)]), 1),
    )];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            (
                "solve",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["u"])],
                    [toy::sibling(&["c"])],
                ),
            ),
            ("u", toy::solved_int(toy::sibling(&["solve"]), 0)),
            (
                "c",
                toy::cell_over([toy::sibling(&["u"]), toy::constant(-2)]),
            ),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    toy::value_of(toy::answer_alone(core, &snapshot, &toy::member("solve")))
}

#[test]
fn a_solve_whose_trials_ran_a_kind_now_one_version_on_is_not_found_in_the_store_handed_over() {
    let at = |u| Solution(vec![Part::Int(u)]);
    let solves = |core: &Core| core.counters().body_runs(Solve::ID);

    let mut first = solving::<Cell>(Store::default());
    assert_eq!(solved_over_a_cell(&mut first), at(2), "u - 2 >= 0 at 2");

    let mut same_version = solving::<Cell>(first.selected_store(|_| true));
    assert_eq!(solved_over_a_cell(&mut same_version), at(2));
    assert_eq!(
        solves(&same_version),
        0,
        "every kind is at the version the solve was stored under"
    );

    let mut fresh = solving::<NegatedCell>(Store::default());
    assert_eq!(solved_over_a_cell(&mut fresh), at(1), "2 - u >= 0 at 1");

    let mut next_version = solving::<NegatedCell>(first.into_store());
    assert_eq!(
        solved_over_a_cell(&mut next_version),
        at(1),
        "the trials ran the cell, now one version on, so the stored solve is not found"
    );
    assert_eq!(solves(&next_version), 1);

    let mut next_again = solving::<NegatedCell>(next_version.selected_store(|_| true));
    assert_eq!(solved_over_a_cell(&mut next_again), at(1));
    assert_eq!(
        solves(&next_again),
        0,
        "the solve stored under the cell one version on is found under it"
    );

    let mut first_again = solving::<Cell>(next_version.into_store());
    assert_eq!(solved_over_a_cell(&mut first_again), at(2));
    assert_eq!(
        solves(&first_again),
        0,
        "the solve stored under the first version is still found under it"
    );
}

#[test]
fn selected_store_keeps_only_the_results_keep_selects() {
    let (first, answers) = evaluated();
    let mut seen = Vec::new();

    let cells_only = first.selected_store(|result| {
        seen.push(result.kind());
        result.kind() == Cell::ID
    });
    let mut second = toy::with_scope().on_store(cells_only).build();

    assert_eq!(cells_of(&mut second), answers);
    assert_eq!(second.counters().body_runs(Scope::ID), 1);
    assert_eq!(second.counters().body_runs(Cell::ID), 0);
    assert_eq!(
        seen.len(),
        3,
        "the scope's result and each cell's: {seen:?}"
    );
    assert_eq!(
        seen.into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([Cell::ID, Scope::ID])
    );
}

#[test]
fn selected_store_leaves_the_core_as_it_was() {
    let (mut first, answers) = evaluated();
    let runs_before = runs(&first, &[Cell::ID, Scope::ID]);

    let _ = first.selected_store(|_| false);

    assert_eq!(cells_of(&mut first), answers);
    assert_eq!(runs(&first, &[Cell::ID, Scope::ID]), runs_before);
}

/// The i64 at root/f, a measure of root/m, which `shape` makes a shape of
/// side 2, on a fresh snapshot, run until no section is.
fn measured(core: &mut Core, shape: fn(&str) -> Declaration) -> i64 {
    let mut inputs = vec![toy::named("side", 2_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("m", shape("side")),
            ("f", toy::measure(toy::sibling(&["m"]))),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let f = toy::member("f");
    let request = core.evaluate(&snapshot, toy::demand([&f]), Budget::unlimited());
    core.run();
    toy::value_of(toy::the_answer(&core.take_events(), &request, &f))
}

/// The measure bodies a second core runs answering `measured`, built on
/// the measures alone of a first core that answered it, each core on a
/// toy kernel of its own.
fn measures_run_after_remaking(shape: fn(&str) -> Declaration) -> u64 {
    let mut first = toy::ungated(toy::with_every_kind(), &Watch::default());
    assert_eq!(measured(&mut first, shape), 8);
    let measures = first.selected_store(|result| result.kind() == Measure::ID);
    let mut second = toy::ungated(toy::with_every_kind().on_store(measures), &Watch::default());
    assert_eq!(measured(&mut second, shape), 8);
    second.counters().body_runs(Measure::ID)
}

#[test]
fn seeded_reader_of_nondet_result_not_found_after_remake() {
    assert_eq!(
        measures_run_after_remaking(toy::nondet_shape),
        1,
        "the shape made again has a new nonce, so the measure stored under the first one's \
         content is not found"
    );
    assert_eq!(
        measures_run_after_remaking(toy::shape),
        0,
        "a deterministic shape made again has its first content, so the stored measure is found"
    );
}

/// Shapes s, of side 2, and t, of side 3, each in its non-deterministic
/// mode, and f, a measure of s, as members of root.
fn two_shapes_and_a_measure() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("two", 2_i64), toy::named("three", 3_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("s", toy::nondet_shape("two")),
            ("t", toy::nondet_shape("three")),
            ("f", toy::measure(toy::sibling(&["s"]))),
        ]),
    ));
    inputs
}

/// The answer at `at` to a request for it alone on `snapshot`, run until
/// no section is, the request then ended.
fn run_alone(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Answer<Erased> {
    let request = core.evaluate(snapshot, toy::demand([at]), Budget::unlimited());
    core.run();
    let answer = toy::the_answer(&core.take_events(), &request, at);
    core.end(request);
    answer
}

/// A shape holds a box inside the kernel that made it, so a core handed
/// that shape reaches the box only through a kernel in the same world
/// (task 10571's note of 2026-11-30, item 2). The second core makes t
/// before it measures s, so a kernel of its own would hand t the handle s
/// holds and measure 27.
#[test]
fn a_seeded_shape_is_measured_on_a_kernel_in_the_world_that_made_it() {
    let world = toy::World::default();
    let mut first = toy::ungated_in(toy::with_every_kind(), &Watch::default(), &world);
    let on_first = first.snapshot(two_shapes_and_a_measure());
    run_alone(&mut first, &on_first, &toy::member("s"));

    let seeded = toy::with_every_kind().on_store(first.selected_store(|_| true));
    let mut second = toy::ungated_in(seeded, &Watch::default(), &world);
    let on_second = second.snapshot(two_shapes_and_a_measure());
    run_alone(&mut second, &on_second, &toy::member("t"));
    let f = run_alone(&mut second, &on_second, &toy::member("f"));

    assert_eq!(toy::value_of::<i64>(f), 8);
    assert_eq!(
        second.counters().body_runs(toy::NondetShape::ID),
        1,
        "s is found in the store handed over, and only t is made"
    );
}

/// The model of task 10571's note of 2026-11-30, item 2: a core handed a
/// shape another core made, whose own kernel is in a world of its own and
/// so does not reach the shape's box. It makes t before it measures s, so
/// its kernel hands t the handle s holds, and measuring s answered 27, t's
/// volume through s's handle number. The section that uses s's box on a
/// kernel outside the reach of the kernel that made it panics instead,
/// naming both cores.
#[test]
fn a_seeded_shape_measured_on_a_kernel_in_a_world_of_its_own_panics_naming_both_cores() {
    let mut first = toy::ungated(toy::with_every_kind(), &Watch::default());
    let on_first = first.snapshot(two_shapes_and_a_measure());
    run_alone(&mut first, &on_first, &toy::member("s"));

    let seeded = toy::with_every_kind().on_store(first.selected_store(|_| true));
    let mut second = toy::ungated(seeded, &Watch::default());
    let on_second = second.snapshot(two_shapes_and_a_measure());
    run_alone(&mut second, &on_second, &toy::member("t"));
    let f = run_alone(&mut second, &on_second, &toy::member("f"));

    assert_section_panicked_naming_two_cores(toy::pending(f), type_name::<ToyKernel>());
    assert_eq!(
        second.counters().body_runs(toy::NondetShape::ID),
        1,
        "s is found in the store handed over, and only t is made"
    );
}

/// A resource each core adds alone (`Core::add_resource`).
struct Strand;

/// A numbered thing held in a `Strand`.
#[derive(Debug)]
struct Bead(u32);

impl Release<Strand> for Bead {
    fn release(self, _: &mut Strand) {}
}

/// Holds bead 7 in the core's strand.
struct MakeBead;

impl Kind for MakeBead {
    type Out = Held<Strand, Bead>;
    const ID: KindId = KindId("toy.make_bead");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Self::Out> {
        let bead = cx
            .exclusive(|_: &mut Strand, section| section.hold(Bead(7)))
            .await;
        Produced::Deterministic(Outcome::of(bead))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Answers the number of the bead at "bead", read in a section on the
/// core's strand.
struct BeadNumber;

impl Kind for BeadNumber {
    type Out = i64;
    const ID: KindId = KindId("toy.bead_number");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let bead = match cx.read::<Held<Strand, Bead>>(&Ref::binding("bead")).await {
            Outcome::Value(bead) => bead,
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
        };
        let number = cx
            .exclusive(move |_: &mut Strand, _| i64::from(bead.0))
            .await;
        Produced::Deterministic(Outcome::of(number))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn with_beads() -> Builder {
    toy::with_scope()
        .kind::<MakeBead>()
        .and_then(|builder| builder.kind::<BeadNumber>())
        .expect("distinct kinds")
}

/// A bead, and its number, as members of root.
fn a_bead_and_its_number() -> [(InputKey, Input); 2] {
    toy::root_scope(
        "root",
        toy::members([
            ("bead", Declaration::new(MakeBead::ID)),
            (
                "number",
                Declaration::new(BeadNumber::ID).bind("bead", toy::sibling(&["bead"])),
            ),
        ]),
    )
}

/// Each resource `Core::add_resource` adds is in a reach of its own, so a
/// bead held in the first core's strand is refused on the second core's,
/// though both are strands: the section that reads it there panics,
/// naming both cores.
#[test]
fn a_seeded_thing_read_on_a_resource_of_its_type_added_alone_panics_naming_both_cores() {
    let mut first = with_beads().build();
    first.add_resource(|| (Strand, OutsideEngine::none()));
    let on_first = first.snapshot(a_bead_and_its_number());
    let number = run_alone(&mut first, &on_first, &toy::member("number"));
    assert_eq!(
        toy::value_of::<i64>(number),
        7,
        "the bead's own strand reads it"
    );

    let beads = first.selected_store(|result| result.kind() == MakeBead::ID);
    let mut second = with_beads().on_store(beads).build();
    second.add_resource(|| (Strand, OutsideEngine::none()));
    let on_second = second.snapshot(a_bead_and_its_number());
    let number = run_alone(&mut second, &on_second, &toy::member("number"));

    assert_section_panicked_naming_two_cores(toy::pending(number), type_name::<Strand>());
    assert_eq!(
        second.counters().body_runs(MakeBead::ID),
        0,
        "the bead is found in the store handed over"
    );
}

/// `failure` is a panic in a section on `resource`, naming two different
/// cores.
fn assert_section_panicked_naming_two_cores(failure: OutsideFailure, resource: &str) {
    match failure {
        OutsideFailure::SectionPanicked {
            resource: panicked_on,
            message,
        } => {
            assert_eq!(panicked_on, resource);
            let cores = cores_named(&message);
            assert_eq!(cores.len(), 2, "two cores named: {message}");
            assert_ne!(cores[0], cores[1], "two different cores named: {message}");
        }
        other => panic!("expected a section panic, got {other:?}"),
    }
}

/// The number of each `core <n>` a message names, in order.
fn cores_named(message: &str) -> Vec<u64> {
    let words: Vec<&str> = message.split_whitespace().collect();
    words
        .windows(2)
        .filter(|pair| pair[0] == "core")
        .filter_map(|pair| {
            pair[1]
                .trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse()
                .ok()
        })
        .collect()
}
