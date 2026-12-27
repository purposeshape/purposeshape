//! The boundary scenarios of docs/prds/evaluation-core-one-cheap-look.md
//! section 10 that leaf γ lands (task #11515): a costly step is taken only
//! for a node a demanded path waits on. Each scenario compares every answer
//! told with a fresh core's, then asserts the rule's own promise in the
//! core's counters and in the costly kinds' own tallies (the sections run
//! on them, or the boxes the toy kernel made).
//!
//! Layout: this file holds what the scenarios share, and no test. Its
//! submodules are named after the PRD's headings: facing_a_kind.rs
//! (scenarios 1 to 6), facing_a_host.rs (7 to 11) and facing_the_core.rs
//! (12 to 17, and 20 to 22). The costly kinds and the branch builders are the
//! bench's (`adverse_designs::{kinds, branch}`), so that a scenario and
//! the design it is a session of are built from one source.

mod facing_a_host;
mod facing_a_kind;
mod facing_the_core;

use std::collections::BTreeMap;

use reify_eval_core::{Binding, Budget, Builder, Core, Event, Input, InputKey, Kind, KindId, Path};
use reify_eval_core::{Request, Snapshot, Step};

use crate::adverse_designs::kinds::{self, Changing};
use crate::tally::{self, Tallied};
use crate::toy::{self, Cell, GateKeeper, Measure, Members, Scope, Shape, Watch, Work};

/// The path of R's member `name`.
pub fn r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// The bench's kinds, with the toy shape and its measure: a core of these
/// makes boxes on a toy kernel and runs the costly kind on its tally.
pub fn builder() -> Builder {
    kinds::builder()
        .kind::<Shape>()
        .and_then(|builder| builder.kind::<Measure>())
        .expect("the toy shape's kind ids are not the bench's")
}

/// The kinds whose body runs and bodies set aside the scenarios count:
/// every kind `builder` registers, and those of the core of a costly solve
/// that facing_a_kind.rs builds, so that the bodies set aside a scenario
/// reads (`Work::set_aside`, `cheap_parts`) are the core's whole instant
/// count, whatever the kind of a body dropped.
pub const COUNTED: [KindId; 21] = [
    Cell::ID,
    Scope::ID,
    toy::Call::ID,
    toy::Choose::ID,
    toy::Pair::ID,
    Changing::ID,
    kinds::Alike::ID,
    kinds::Element::ID,
    kinds::Elements::ID,
    kinds::Gather::ID,
    kinds::ReadThenBoth::ID,
    kinds::SectionThenRead::ID,
    kinds::FailsAfterOneRead::ID,
    kinds::Fan::ID,
    Shape::ID,
    Measure::ID,
    toy::Solve::ID,
    toy::Solved::<i64>::ID,
    toy::Solved::<bool>::ID,
    toy::Guard::ID,
    toy::Collection::ID,
];

/// A core of `builder`'s kinds on an ungated toy kernel, which `watch`
/// sees, with the tally of the costly kind.
pub fn ungated(builder: Builder, watch: &Watch) -> (Core, Tallied) {
    let mut core = toy::ungated(builder, watch);
    let tally = tally::add::<Changing>(&mut core);
    (core, tally)
}

/// The arms r picks from: arms/[0] reaches the measure m of the shape box
/// through `depth` cells, each over the next; arms/[1] is over the input
/// est. The shape and the measure each do their costly part in a section,
/// so the shape lies `depth` + 2 reads below r.
pub fn arms_over_a_shape(depth: u64) -> Members {
    assert!(depth >= 1, "arms/[0] is a cell");
    let mut way_down = vec![Step::index(0)];
    way_down.extend((1..depth).map(|at| Step::named(format!("via{at}"))));
    way_down.push(Step::named("m"));
    let mut arms = BTreeMap::from([(Step::index(1), toy::cell(&["est"]))]);
    for pair in way_down.windows(2) {
        let over_next = toy::cell_over([Binding::Declarer(vec![pair[1].clone()])]);
        arms.insert(pair[0].clone(), over_next);
    }
    arms.insert(Step::named("m"), toy::measure(toy::sibling(&["box"])));
    arms.insert(Step::named("box"), toy::shape("side"));
    Members(arms)
}

/// `r` picks arms/[detailed] from `arms`, detailed over the input d, as
/// R's members, beside the inputs `named`.
pub fn picking(arms: Members, named: Vec<(InputKey, Input)>) -> Vec<(InputKey, Input)> {
    let mut inputs = named;
    inputs.push(toy::named("arms.members", arms));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("detailed", toy::cell(&["d"])),
            ("arms", toy::scope("arms.members")),
            (
                "r",
                toy::picker(toy::sibling(&["detailed"]), toy::sibling(&["arms"])),
            ),
        ]),
    ));
    inputs
}

/// The branch over a shape whose measure is `depth` cells below r, with
/// d = 0, a side of 2 and est = 3.
pub fn branch_over_a_shape(depth: u64) -> Vec<(InputKey, Input)> {
    let named = vec![
        toy::named("d", 0_i64),
        toy::named("side", 2_i64),
        toy::named("est", 3_i64),
    ];
    picking(arms_over_a_shape(depth), named)
}

/// The edit that turns r away from the branch and changes the shape's
/// side: d := 1, side := 3.
pub fn leaving_the_shape() -> Vec<(InputKey, Input)> {
    vec![toy::named("d", 1_i64), toy::named("side", 3_i64)]
}

/// What a session of one edit under r gave: what r was told on the edited
/// snapshot (nothing where its request ended), what a fresh core tells,
/// the work for the edited snapshot, the sections run on the costly kind's
/// tally for it, the side of each box made in the whole session, in
/// order, and the edited snapshot's events.
pub struct Edited {
    pub told: Vec<i64>,
    pub fresh: Vec<i64>,
    pub work: Work,
    pub tallied: u64,
    pub sides: Vec<i64>,
    pub events: Vec<Event>,
}

/// Answers r on a first snapshot of `inputs`, and then, its request still
/// live, on one edited by `change` under `budget`, on an ungated kernel of
/// `builder`'s kinds.
pub fn edit_under_r(
    builder: fn() -> Builder,
    inputs: &[(InputKey, Input)],
    change: &[(InputKey, Input)],
    budget: Budget,
) -> Edited {
    let watch = Watch::default();
    let (mut core, tally) = ungated(builder(), &watch);
    let at = [r("r")];
    let s1 = core.snapshot(inputs.to_vec());
    let first = core.evaluate(&s1, toy::demand(&at), Budget::unlimited());
    core.run();
    core.take_events();
    let before = Work::of(&core, &COUNTED);
    let tallied = tally.sections();
    let s2 = toy::edited(&s1, change.to_vec());
    let second = core.evaluate(&s2, toy::demand(&at), budget);
    core.run();
    let events = core.take_events();
    let ended = (events.iter()).any(|event| matches!(event, Event::Ended { .. }));
    let told = match ended {
        true => Vec::new(),
        false => toy::told_i64(&events, &second, &at),
    };
    let work = Work::of(&core, &COUNTED).since(&before);
    let tallied = tally.sections() - tallied;
    let fresh = fresh(builder, toy::with_changed(inputs, change), &at);
    core.end(first);
    core.end(second);
    core.drain();
    Edited {
        told,
        fresh,
        work,
        tallied,
        sides: watch.sides_in_order(),
        events,
    }
}

/// What a fresh core of `builder`'s kinds, on an ungated kernel with the
/// costly kind's tally, answers at `paths` on a snapshot of `inputs`.
pub fn fresh(builder: fn() -> Builder, inputs: Vec<(InputKey, Input)>, paths: &[Path]) -> Vec<i64> {
    let (mut fresh, _) = ungated(builder(), &Watch::default());
    let snapshot = fresh.snapshot(inputs);
    let request = fresh.evaluate(&snapshot, toy::demand(paths), Budget::unlimited());
    fresh.run();
    let told = toy::told_i64(&fresh.take_events(), &request, paths);
    fresh.end(request);
    fresh.drain();
    told
}

/// R's members: x over the input g; box, a shape of side "side", its
/// measure m, and top over [m, x]; c over the input a; detailed over the
/// input d; arms; and p, which picks arms/[detailed]. arms/[0] is over
/// arms/m2, the measure of arms/box2, a shape of side "side2"; arms/[1] is
/// over est. So a new snapshot that asks for top, c and p inherits both
/// shapes, each under an entry its demand keeps. The two sides differ, so
/// that each shape is a box of its own and passes the gate by itself.
pub fn two_branches() -> Vec<(InputKey, Input)> {
    let arms = Members(BTreeMap::from([
        (Step::index(0), toy::cell_over([toy::sibling(&["m2"])])),
        (Step::named("m2"), toy::measure(toy::sibling(&["box2"]))),
        (Step::named("box2"), toy::shape("side2")),
        (Step::index(1), toy::cell(&["est"])),
    ]));
    let mut inputs = vec![
        toy::named("g", 30_i64),
        toy::named("side", 2_i64),
        toy::named("side2", 5_i64),
        toy::named("a", 1_i64),
        toy::named("d", 0_i64),
        toy::named("est", 3_i64),
        toy::named("arms.members", arms),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", toy::cell(&["g"])),
            ("box", toy::shape("side")),
            ("m", toy::measure(toy::sibling(&["box"]))),
            (
                "top",
                toy::cell_over([toy::sibling(&["m"]), toy::sibling(&["x"])]),
            ),
            ("c", toy::cell(&["a"])),
            ("detailed", toy::cell(&["d"])),
            ("arms", toy::scope("arms.members")),
            (
                "p",
                toy::picker(toy::sibling(&["detailed"]), toy::sibling(&["arms"])),
            ),
        ]),
    ));
    inputs
}

/// The edit of `two_branches`: both sides and g change, and p turns away
/// from the branch over box2.
pub fn two_branches_change() -> Vec<(InputKey, Input)> {
    vec![
        toy::named("g", 31_i64),
        toy::named("side", 3_i64),
        toy::named("side2", 4_i64),
        toy::named("d", 1_i64),
    ]
}

/// R/arms/m2, the measure under the branch p picks from.
pub fn m2() -> Path {
    toy::below("R", &["arms", "m2"])
}

/// Opens the gate for `boxes` boxes, held there now or made later (only
/// the making of a box passes the gate), and runs the core until it is idle; the events of those turns.
pub fn run_through(core: &mut Core, keeper: &GateKeeper, boxes: usize) -> Vec<Event> {
    for _ in 0..boxes {
        keeper.open();
    }
    core.run();
    core.take_events()
}

/// `two_branches` on a gated core, its first snapshot answered at top, c
/// and p with that request left live, and the snapshot edited by
/// `two_branches_change`. Nothing is asked of the edited snapshot yet.
pub fn two_branches_edited(watch: &Watch) -> (Core, GateKeeper, Request, Snapshot) {
    let (mut core, keeper) = toy::gated(builder(), watch);
    let s1 = core.snapshot(two_branches());
    let all = [r("top"), r("c"), r("p")];
    let first = core.evaluate(&s1, toy::demand(&all), Budget::unlimited());
    run_through(&mut core, &keeper, 2);
    let s2 = toy::edited(&s1, two_branches_change());
    (core, keeper, first, s2)
}

/// What a fresh core answers at `paths` on `two_branches` with each of
/// `changes` applied in turn.
pub fn two_branches_fresh(changes: &[&[(InputKey, Input)]], paths: &[Path]) -> Vec<i64> {
    let inputs = (changes.iter()).fold(two_branches(), |inputs, change| {
        toy::with_changed(&inputs, change)
    });
    fresh(builder, inputs, paths)
}

/// What became of the bodies a confirmation started for a node no demanded
/// path waited on, read off `work` once the matter is settled: `run_twice`
/// cheap parts run twice and `nobody_came_for` that nobody came for
/// (contract 2.4, in the wide reading Leo chose as Q7), with `set_aside`
/// bodies dropped for want of a demanded path at the instant (section 8 of
/// docs/prds/evaluation-core-one-cheap-look.md). `at` names the case.
pub fn cheap_parts(work: &Work, run_twice: u64, nobody_came_for: u64, set_aside: u64, at: &str) {
    let read = (work.run_twice, work.nobody_came_for, work.set_aside());
    assert_eq!(
        read,
        (run_twice, nobody_came_for, set_aside),
        "{at}: (cheap parts run twice, nobody came for, bodies set aside): {work:?}"
    );
}

/// The last answer `request` was told at each of `paths`, as an i64.
pub fn last_told(events: &[Event], request: &Request, paths: &[Path]) -> Vec<i64> {
    let told = toy::answers(events, request.id());
    paths
        .iter()
        .map(|path| {
            let last = told.iter().rev().find(|(at, _)| at == path);
            let (_, answer) = last.unwrap_or_else(|| panic!("an answer at {path:?}"));
            toy::value_of::<i64>(answer.clone())
        })
        .collect()
}
