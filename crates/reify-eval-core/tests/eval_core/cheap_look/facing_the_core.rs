//! Facing the core itself: scenarios 12 to 17 and 20 to 22 of the PRD's
//! section 10. What the core keeps for a body, what its debug mode
//! re-runs, a ring of waits no demanded path waits on, a body dropped once
//! no demanded path waits on it, a cheap node read from below by a cheap
//! part, a call the core answers again, the node whose turn it is meeting
//! a child a request wants or a node already being worked out, and two
//! snapshots at once.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::sync::Mutex;

use reify_eval_core::{Answer, Event, Failure, KindId, Outcome, Previous, Produced, ReadAnswers};
use reify_eval_core::{Budget, Builder, Core, Cx, Declaration, Hash128, Input, InputKey, Kind};
use reify_eval_core::{Path, Ref, Request, RequestError, Step, Turn};

use super::{picking, r, run_through};
use crate::adverse_designs::bench::{self, Design, Kinds, at, refs};
use crate::adverse_designs::branch::{deep_arms, deep_arms_over, leaving, picker_inputs};
use crate::adverse_designs::branch::{picker_members, src};
use crate::adverse_designs::kinds::{self, Changing};
use crate::logged::{Logging, Runs, start_log};
use crate::tally::{self, Tallied};
use crate::toy::{self, BoxShape, Choose, Contented, GateKeeper, Members, Shape, Watch, Work};

/// What each `Keeping` run read at "src" and was handed as the state kept
/// beside the last result at its path, in the order the runs asked.
static KEPT_SEEN: Mutex<Vec<(i64, Option<i64>)>> = Mutex::new(Vec::new());

/// Reads the i64 at "src", asks `previous` and records what it was handed,
/// keeps src, then works out src / 100 * 1000 in a section on its own
/// tally. Where the last value at its path is that value it returns it
/// again, as a warm kind does; it claims a result deterministic only where
/// `previous` gave nothing. Its answer never depends on what it was
/// handed, so a fresh core's answers compare.
struct Keeping;

impl Kind for Keeping {
    type Out = i64;
    const ID: KindId = KindId("cheap_look.keeping");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let src = match toy::read_int(cx, "src").await {
            Ok(Some(src)) => src,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let given = cx.previous::<i64, i64>();
        let kept = given
            .as_ref()
            .and_then(|given| given.state.as_deref().copied());
        KEPT_SEEN
            .lock()
            .expect("no run panics holding it")
            .push((src, kept));
        cx.keep(src, 8);
        let value = tally::computed::<Self, _>(cx, move || src / 100 * 1000).await;
        match given {
            None => Produced::Deterministic(Outcome::of(value)),
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) if *last == value => Produced::NotDeterministic(Outcome::Value(last)),
            Some(_) => Produced::NotDeterministic(Outcome::of(value)),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }

    /// A value returned again is within tolerance of the cold one where it
    /// is that value.
    fn within_tolerance(again: &i64, cold: &Outcome<i64>, _read: &ReadAnswers<'_>) -> Option<bool> {
        Some(matches!(cold, Outcome::Value(cold) if **cold == *again))
    }
}

/// Reads the i64 at "src", declares the costly child "c" over the constant
/// src and reads it; then, where `SECTION`, works out its answer in a
/// section on its own tally. It answers src plus what the child answers.
struct Declarer<const SECTION: bool>;

impl<const SECTION: bool> Kind for Declarer<SECTION> {
    type Out = i64;
    const ID: KindId = if SECTION {
        KindId("cheap_look.declarer.sectioned")
    } else {
        KindId("cheap_look.declarer")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let src = match toy::read_int(cx, "src").await {
            Ok(Some(src)) => src,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let child = kinds::costly(toy::constant(src));
        let child = match cx.child::<i64>(Step::named("c"), child).await {
            Outcome::Value(child) => *child,
            other => return Produced::Deterministic(other),
        };
        let sum = match SECTION {
            true => tally::computed::<Self, _>(cx, move || src + child).await,
            false => src + child,
        };
        Produced::Deterministic(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Scenario 15's call: reads the bool at "on", and answers 0 where it is
/// false. Otherwise it reads the box at "shape", then declares the costly
/// child "c" over the box's volume and reads it, and answers the volume
/// plus what the child answers. So its body waits for the shape's section
/// before it declares the child, and declaring the child is the moment a
/// request that asked for the child stops waiting on it.
struct OverAShape;

impl Kind for OverAShape {
    type Out = i64;
    const ID: KindId = KindId("cheap_look.over_a_shape");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        match cx.read::<bool>(&Ref::binding("on")).await {
            Outcome::Value(on) if *on => {}
            Outcome::Value(_) => return Produced::Deterministic(Outcome::of(0)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        }
        let volume = match cx.read::<BoxShape>(&Ref::binding("shape")).await {
            Outcome::Value(shape) => shape.volume,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let child = kinds::costly(toy::constant(volume));
        match cx.child::<i64>(Step::named("c"), child).await {
            Outcome::Value(child) => Produced::Deterministic(Outcome::of(volume + *child)),
            other => Produced::Deterministic(other),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The scenarios' builder with `Keeping`, both declarers and
/// `OverAShape`.
fn builder() -> Builder {
    super::builder()
        .kind::<Keeping>()
        .and_then(|builder| builder.kind::<Declarer<false>>())
        .and_then(|builder| builder.kind::<Declarer<true>>())
        .and_then(|builder| builder.kind::<OverAShape>())
        .expect("this module's kind ids are its own")
}

/// The kinds whose body runs and bodies set aside this module counts:
/// every kind `builder` registers, those of `super::COUNTED` and this
/// module's own, so that the bodies set aside a scenario reads
/// (`Work::set_aside`, `super::cheap_parts`) are the core's whole instant
/// count, whatever the kind of a body dropped.
fn counted() -> Vec<KindId> {
    let own = [
        Keeping::ID,
        Declarer::<false>::ID,
        Declarer::<true>::ID,
        OverAShape::ID,
    ];
    super::COUNTED.into_iter().chain(own).collect()
}

/// A core of `builder`'s kinds on an ungated kernel that `watch` sees, with
/// the tallies of the costly kind, `Keeping` and the sectioned declarer.
fn tallied_core(builder: Builder, watch: &Watch) -> (Core, [Tallied; 3]) {
    let (mut core, costly) = super::ungated(builder, watch);
    let keeping = tally::add::<Keeping>(&mut core);
    let declarer = tally::add::<Declarer<true>>(&mut core);
    (core, [costly, keeping, declarer])
}

/// What a fresh core of this module's kinds answers at `paths` on a
/// snapshot of `inputs`.
fn fresh(inputs: Vec<(InputKey, Input)>, paths: &[reify_eval_core::Path]) -> Vec<i64> {
    let (fresh, _) = tallied_core(builder(), &Watch::default());
    tally::fresh_i64(fresh, inputs, paths)
}

/// The runs of `Keeping` recorded at src = `src`. Each test that runs the
/// kind gives it sources of its own, so that tests run at once in one
/// process do not read each other's runs.
fn seen_at(src: i64) -> Vec<(i64, Option<i64>)> {
    let seen = KEPT_SEEN.lock().expect("no run panics holding it");
    seen.iter().filter(|(at, _)| *at == src).copied().collect()
}

/// Scenario 12 (D7). `Keeping` lies two reads below r. Snapshot 1, at src
/// = 200, runs it in full: it is handed nothing and keeps 200. Snapshot 2
/// turns r away and sets src := 500: its cheap part is handed what
/// snapshot 1 kept, keeps 500, and is dropped at its section. Snapshot 3,
/// edited from 2, turns r back: a demanded path comes for it, and its
/// second run is handed what snapshot 1 kept, 200, and nothing the
/// dropped run kept. No section starts for snapshot 2. The dropped run is
/// a cheap part nobody came for on snapshot 2; the second run is snapshot
/// 3's, for its demanded path, and no cheap part runs twice: each
/// snapshot's confirmation keeps its own record.
#[test]
fn a_body_dropped_at_a_costly_step_keeps_nothing_for_its_second_run() {
    let watch = Watch::default();
    let (mut core, [_, keeping, _]) = tallied_core(builder(), &watch);
    let arms = Members(deep_arms_over(
        2,
        Declaration::new(Keeping::ID).bind("src", toy::input("src")),
    ));
    let inputs = picking(
        arms,
        vec![
            toy::named("d", 0_i64),
            toy::named("src", 200_i64),
            toy::named("est", 3_i64),
        ],
    );
    let at = [r("r")];
    let s1 = core.snapshot(inputs.clone());
    let (first, _) = toy::evaluate_to_rest(&mut core, &s1, &refs(&at));
    let before = Work::of(&core, &counted());
    let sections = core.counters().sections();
    let s2 = toy::edited(&s1, [toy::named("d", 1_i64), toy::named("src", 500_i64)]);
    let (second, _) = toy::evaluate_to_rest(&mut core, &s2, &refs(&at));
    let sections = core.counters().sections() - sections;
    let back = [toy::named("d", 0_i64)];
    let s3 = toy::edited(&s2, back.clone());
    let (third, events) = toy::evaluate_to_rest(&mut core, &s3, &refs(&at));
    let told = toy::told_i64(&events, &third, &at);
    let tallied = keeping.sections();
    let seen = seen_at(500);
    let whole = Work::of(&core, &counted()).since(&before);
    super::cheap_parts(&whole, 0, 1, 1, "scenario 12");
    [first, second, third]
        .into_iter()
        .for_each(|request| core.end(request));
    core.drain();
    let last = toy::with_changed(
        &toy::with_changed(
            &inputs,
            &[toy::named("d", 1_i64), toy::named("src", 500_i64)],
        ),
        &back,
    );
    assert_eq!(told, fresh(last, &at), "snapshot 3 as fresh");
    assert_eq!(sections, 0, "no section starts for snapshot 2");
    assert_eq!(
        tallied, 2,
        "snapshots 1 and 3 each run one section on its tally"
    );
    assert_eq!(
        seen,
        [(500, Some(200)), (500, Some(200))],
        "the dropped run and the second run are each handed what snapshot 1 kept"
    );
}

/// The bench's kinds on a core built to re-run every claim of
/// determinism.
fn rerunning_claims() -> Builder {
    kinds::builder().rerun_claims(NonZeroU64::MIN)
}

/// This module's kinds on a core built to re-run every result returned
/// again.
fn rerunning_returned_again() -> Builder {
    builder().rerun_returned_again(NonZeroU64::MIN)
}

/// Scenario 13 (D6, R7), the claims half. On a core built to re-run every
/// body that claims its result deterministic, a costly node lies two
/// reads below a picker that leaves it. No section starts for the branch
/// in a first run, on the core's count or on the costly kind's tally, so
/// none in a re-run, which starts a section only where its first run's
/// record has one (`Rerun::replay`). A run dropped before it finishes
/// takes no place in the sample: every body re-run is one that ran to its
/// end. The costly node's cheap part is one nobody came for.
#[test]
fn a_core_that_re_runs_claims_starts_no_section_for_a_branch_left() {
    let kinds = Kinds {
        builder: rerunning_claims,
        tallied: &kinds::TALLIED,
        counted: &kinds::COUNTED,
    };
    let mut inputs = picker_inputs(deep_arms(2));
    inputs.push(src());
    inputs.extend(bench::r_inputs(picker_members("r")));
    let design = Design {
        inputs,
        first: vec![vec![r("r")]],
        changed: leaving(),
        second: vec![r("r")],
    };
    let (mut core, tallies) = kinds.core();
    let s1 = core.snapshot(design.inputs.clone());
    let (first, _) = toy::evaluate_to_rest(&mut core, &s1, &refs(&design.second));
    let reruns = core.counters().determinism_reruns();
    let cost = bench::measure_from(&mut core, &tallies, &s1, &kinds, at(2), &design);
    let reruns = core.counters().determinism_reruns() - reruns;
    core.end(first);
    super::cheap_parts(&cost.work, 0, 1, 1, "scenario 13, claims");
    assert_eq!(
        cost.work.sections, 0,
        "no section, first run or re-run: {cost:?}"
    );
    assert_eq!(
        cost.tally(Changing::ID),
        0,
        "none on the costly kind's tally"
    );
    let dropped: u64 = (kinds::COUNTED.iter())
        .map(|kind| cost.work.set_aside_of(*kind))
        .sum();
    assert_eq!(
        reruns,
        cost.work.runs() - dropped,
        "every body that ran to its end is re-run, and no body dropped: {cost:?}"
    );
}

/// Scenario 13, the tolerance half (#11889, src/rerun.rs). On a core built
/// to re-run cold every result returned again, `Keeping` lies two reads
/// below a picker that leaves it, and the edit takes src from 3,000 to
/// 3,050, so that a run of it in full would return its last value again
/// and be re-run cold. Its cheap part is dropped at its section: no
/// section starts, and the dropped run takes no place in the sample. It is
/// a cheap part nobody came for.
#[test]
fn a_core_that_re_runs_results_returned_again_re_runs_no_body_dropped_at_a_costly_step() {
    let watch = Watch::default();
    let (mut core, [_, keeping, _]) = tallied_core(rerunning_returned_again(), &watch);
    let arms = Members(deep_arms_over(
        2,
        Declaration::new(Keeping::ID).bind("src", toy::input("src")),
    ));
    let inputs = picking(
        arms,
        vec![
            toy::named("d", 0_i64),
            toy::named("src", 3000_i64),
            toy::named("est", 3_i64),
        ],
    );
    let at = [r("r")];
    let s1 = core.snapshot(inputs.clone());
    let (first, _) = toy::evaluate_to_rest(&mut core, &s1, &refs(&at));
    let reruns = core.counters().tolerance_reruns();
    let tallied = keeping.sections();
    let before = Work::of(&core, &counted());
    let change = [toy::named("d", 1_i64), toy::named("src", 3050_i64)];
    let s2 = toy::edited(&s1, change.clone());
    let (second, events) = toy::evaluate_to_rest(&mut core, &s2, &refs(&at));
    let told = toy::told_i64(&events, &second, &at);
    let reruns = core.counters().tolerance_reruns() - reruns;
    let tallied = keeping.sections() - tallied;
    let work = Work::of(&core, &counted()).since(&before);
    super::cheap_parts(&work, 0, 1, 1, "scenario 13, tolerance");
    [first, second]
        .into_iter()
        .for_each(|request| core.end(request));
    core.drain();
    assert_eq!(told, fresh(toy::with_changed(&inputs, &change), &at));
    assert_eq!(tallied, 0, "no section on its tally, first run or re-run");
    assert_eq!(reruns, 0, "the dropped run takes no place in the sample");
}

/// R's members for scenario 20: arms/[0] is a cell over arms/x, a declarer
/// of `SECTION` over the input src whose child arms/x/c is the costly kind
/// over src; r picks arms/[detailed].
fn a_declarer_under_r<const SECTION: bool>() -> Vec<(InputKey, Input)> {
    let declarer = Declaration::new(Declarer::<SECTION>::ID).bind("src", toy::input("src"));
    let arms = Members(BTreeMap::from([
        (Step::index(0), toy::cell_over([toy::sibling(&["x"])])),
        (Step::named("x"), declarer),
        (Step::index(1), toy::cell(&["est"])),
    ]));
    picking(
        arms,
        vec![
            toy::named("d", 0_i64),
            toy::named("src", 2_i64),
            toy::named("est", 3_i64),
        ],
    )
}

/// Scenario 20's session for the declarer of `SECTION`: snapshot 1 asks
/// for r; snapshot 2 turns r away, sets src := 5, and asks for r and for
/// the declarer's child arms/x/c. The work for snapshot 2, the sections on
/// the costly kind's tally and on the sectioned declarer's, and whether
/// every answer was a fresh core's.
fn declaring_for_a_request<const SECTION: bool>() -> (Work, u64, u64) {
    let watch = Watch::default();
    let (mut core, [costly, _, sectioned]) = tallied_core(builder(), &watch);
    let inputs = a_declarer_under_r::<SECTION>();
    let s1 = core.snapshot(inputs.clone());
    let (first, _) = toy::evaluate_to_rest(&mut core, &s1, &refs(&[r("r")]));
    let before = Work::of(&core, &counted());
    let tallied = (costly.sections(), sectioned.sections());
    let change = [toy::named("d", 1_i64), toy::named("src", 5_i64)];
    let s2 = toy::edited(&s1, change.clone());
    let both = [r("r"), toy::below("R", &["arms", "x", "c"])];
    let (second, events) = toy::evaluate_to_rest(&mut core, &s2, &refs(&both));
    let told = toy::told_i64(&events, &second, &both);
    let work = Work::of(&core, &counted()).since(&before);
    let tallied = (
        costly.sections() - tallied.0,
        sectioned.sections() - tallied.1,
    );
    [first, second]
        .into_iter()
        .for_each(|request| core.end(request));
    core.drain();
    assert_eq!(
        told,
        fresh(toy::with_changed(&inputs, &change), &both),
        "{SECTION}"
    );
    (work, tallied.0, tallied.1)
}

/// Scenario 20. The node whose turn it is, a declarer r has left, declares
/// a child that a request wants and reads it, and the child's body must
/// start. The child's body starts, for the request, and its section runs
/// once; the declarer is not dropped there, and goes on when the child
/// answers: its body runs once. The same declarer with a section of its
/// own after that read: no demanded path waits on it, so its section does
/// not start, while the child's still runs once. A demanded path comes for
/// the declarer as the child it declares is worked out, so where it runs to
/// its end it is no cheap part nobody came for; arms/[0]'s is, run to its
/// end on the declarer's new answer. Where the declarer is set aside at its
/// own section it is one nobody came for, and arms/[0] waits unrun.
#[test]
fn the_node_whose_turn_it_is_declaring_a_child_a_request_wants_goes_on() {
    let (work, costly, _) = declaring_for_a_request::<false>();
    assert_eq!(
        work.runs_of(Changing::ID),
        1,
        "the child's body starts: {work:?}"
    );
    assert_eq!(costly, 1, "the child's section runs once");
    assert_eq!(
        work.runs_of(Declarer::<false>::ID),
        1,
        "the declarer runs once: {work:?}"
    );
    let dropped = work.set_aside_of(Declarer::<false>::ID);
    assert_eq!(dropped, 0, "the declarer is not dropped: {work:?}");
    super::cheap_parts(&work, 0, 1, 0, "scenario 20, no section");
    let (work, costly, sectioned) = declaring_for_a_request::<true>();
    super::cheap_parts(&work, 0, 1, 1, "scenario 20, a section");
    assert_eq!(
        costly, 1,
        "with a section after the read: the child's section once"
    );
    assert_eq!(
        sectioned, 0,
        "the declarer's own section does not start: {work:?}"
    );
}

/// Scenario 21. R's members: box2 a shape of side side2, new its measure,
/// x = if f then new else k, and p = if d then x else est. Snapshot 1, with
/// f false and d true, asks for p: x reads k, and new is never worked out.
/// Snapshot 2 sets f, k and side2, turns p away from x, and asks for p and
/// new: new's body starts for the request and waits at its box, held at
/// the gate. The node whose turn it is, x, reads new, already being worked
/// out for the request, and waits for it as any reader does: nothing is
/// dropped, and each body runs once. x's body, run to its end with p
/// turned away, is a cheap part nobody came for.
#[test]
fn the_node_whose_turn_it_is_reading_a_node_worked_out_for_a_request_waits_for_it() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(builder(), &watch);
    let mut inputs = vec![
        toy::named("f", false),
        toy::named("d", true),
        toy::named("k", 4_i64),
        toy::named("est", 3_i64),
        toy::named("side2", 2_i64),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("box2", toy::shape("side2")),
            ("new", toy::measure(toy::sibling(&["box2"]))),
            (
                "x",
                toy::choose(toy::input("f"), toy::sibling(&["new"]), toy::input("k")),
            ),
            (
                "p",
                toy::choose(toy::input("d"), toy::sibling(&["x"]), toy::input("est")),
            ),
        ]),
    ));
    let s1 = core.snapshot(inputs.clone());
    let first = core.evaluate(&s1, toy::demand(&[r("p")]), Budget::unlimited());
    run_through(&mut core, &keeper, 0);
    let before = Work::of(&core, &counted());
    let change = [
        toy::named("f", true),
        toy::named("k", 5_i64),
        toy::named("side2", 3_i64),
        toy::named("d", false),
    ];
    let s2 = toy::edited(&s1, change.clone());
    let both = [r("p"), r("new")];
    let second = core.evaluate(&s2, toy::demand(&both), Budget::unlimited());
    let events = run_through(&mut core, &keeper, 2);
    let told = toy::told_i64(&events, &second, &both);
    let work = Work::of(&core, &counted()).since(&before);
    [first, second]
        .into_iter()
        .for_each(|request| core.end(request));
    core.drain();
    assert_eq!(told, fresh(toy::with_changed(&inputs, &change), &both));
    assert_eq!(watch.sides_in_order(), [3], "the one box, for the request");
    assert_eq!(work.runs_of(toy::Measure::ID), 1, "new, once: {work:?}");
    assert_eq!(work.runs_of(Choose::ID), 2, "x and p, once each: {work:?}");
    assert_eq!(work.set_aside(), 0, "nothing is dropped: {work:?}");
    super::cheap_parts(&work, 0, 1, 0, "scenario 21");
}

/// Scenario 22's members of R: box a shape of side "side", m its measure,
/// top over m, held a shape of side "held", and c over the input a. The two sides differ, so that each shape is a box of its
/// own and passes the gate by itself.
fn two_shapes_under_a_top() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("held", 5_i64),
        toy::named("a", 1_i64),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("box", toy::shape("side")),
            ("m", toy::measure(toy::sibling(&["box"]))),
            ("top", toy::cell_over([toy::sibling(&["m"])])),
            ("held", toy::shape("held")),
            ("c", toy::cell(&["a"])),
        ]),
    ));
    inputs
}

/// Scenario 22, two snapshots at once. Snapshot 1 asks for top and c, and,
/// once those are at rest, for held, so that box is filed before held and
/// its turn comes first.
/// Snapshot 2 sets both sides and asks for top and held; one turn takes
/// box, whose turn comes first and on which no demanded path waits yet:
/// its cheap part is set aside at its section, and box waits on snapshot
/// 2; held, asked for, starts its section, held at the gate. The host then
/// opens snapshot 3, edited from snapshot 2 (a := 2), and asks it for c.
/// Then the gate opens: held is made, and top, snapshot 2's demanded
/// reader, comes for box down m. top and c are told what a fresh core
/// tells. box's cheap part has run twice on
/// snapshot 2, and nobody came for none: snapshot 3's demand keeps none of
/// snapshot 2's waiting entries, so its walk has none to start. The
/// instant count agrees: the one body set aside is the one run twice.
#[test]
fn two_snapshots_at_once_a_node_waiting_on_the_first_is_run_twice_for_its_reader() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(super::builder(), &watch);
    let inputs = two_shapes_under_a_top();
    let s1 = core.snapshot(inputs.clone());
    let first = core.evaluate(&s1, toy::demand(&[r("top"), r("c")]), Budget::unlimited());
    run_through(&mut core, &keeper, 1);
    let first_held = core.evaluate(&s1, toy::demand(&[r("held")]), Budget::unlimited());
    run_through(&mut core, &keeper, 1);
    let before = Work::of(&core, &super::COUNTED);
    let change = [toy::named("side", 3_i64), toy::named("held", 6_i64)];
    let s2 = toy::edited(&s1, change.clone());
    let on_two = [r("top"), r("held")];
    let second = core.evaluate(&s2, toy::demand(&on_two), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "held's box is held");
    let mut events = core.take_events();
    let waiting = Work::of(&core, &super::COUNTED).since(&before);
    assert_eq!(waiting.set_aside_of(Shape::ID), 1, "box waits: {waiting:?}");
    let third_change = [toy::named("a", 2_i64)];
    let s3 = toy::edited(&s2, third_change.clone());
    let third = core.evaluate(&s3, toy::demand(&[r("c")]), Budget::unlimited());
    events.extend(run_through(&mut core, &keeper, 2));
    let work = Work::of(&core, &super::COUNTED).since(&before);
    let told_second = toy::told_i64(&events, &second, &[r("top")]);
    let told_third = toy::told_i64(&events, &third, &[r("c")]);
    [first, first_held, second, third]
        .into_iter()
        .for_each(|request| core.end(request));
    core.drain();
    let on_s2 = toy::with_changed(&inputs, &change);
    let fresh_second = super::fresh(super::builder, on_s2.clone(), &[r("top")]);
    let on_s3 = toy::with_changed(&on_s2, &third_change);
    let fresh_third = super::fresh(super::builder, on_s3, &[r("c")]);
    assert_eq!(told_second, fresh_second, "snapshot 2");
    assert_eq!(told_third, fresh_third, "snapshot 3");
    super::cheap_parts(&work, 1, 0, 1, "scenario 22");
}

/// R's members for a body a request comes for after it was listed to be
/// dropped: w, a shape of side "sw", and mw its measure, which a walk
/// confirms; b, a shape of side "sb", and a its measure, which only the
/// edited snapshot's request asks for. The sides are 2 and 5, so that each
/// box is one of its own.
fn a_listed_body_s_design() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("sw", 2_i64), toy::named("sb", 5_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("w", toy::shape("sw")),
            ("mw", toy::measure(toy::sibling(&["w"]))),
            ("b", toy::shape("sb")),
            ("a", toy::measure(toy::sibling(&["b"]))),
        ]),
    ));
    inputs
}

/// Q2's drop spares a body a demanded path has come for by the time the
/// work at hand ends (`Executor::drop_unawaited_bodies`). Snapshot 1 asks
/// for mw; a and b are never worked out. Snapshot 2 sets sw := 3 and asks
/// for mw and a. w's own body, the walk's cheap part, waits at its box and
/// runs again once mw comes for it (the rule's stated exception: the one
/// body set aside, and the one cheap part run twice), held at the gate. a
/// is looked up for the request, its lookup reads b, and b's body starts
/// and is held at the gate too. The request's demand is then replaced by
/// mw and b. a is no longer demanded, so b, which only a waited on, is
/// listed to be dropped as the work at hand ends; then the request comes
/// for b, before any turn. The gate is then opened for good, so that a box
/// made again shows. b's body runs on and its box is made once; a's lookup
/// is dropped as work no live request waits on.
#[test]
fn a_body_a_request_comes_for_after_it_was_listed_to_be_dropped_runs_on() {
    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(builder(), &watch);
    let inputs = a_listed_body_s_design();
    let s1 = core.snapshot(inputs.clone());
    let first = core.evaluate(&s1, toy::demand(&[r("mw")]), Budget::unlimited());
    run_through(&mut core, &keeper, 1);
    let before = Work::of(&core, &counted());
    let change = [toy::named("sw", 3_i64)];
    let s2 = toy::edited(&s1, change.clone());
    let second = core.evaluate(&s2, toy::demand(&[r("mw"), r("a")]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(2),
        "w's box and b's are held"
    );
    let asked = [r("mw"), r("b")];
    core.replace_demand(&second, toy::demand(&asked));
    drop(keeper);
    core.run();
    let events = core.take_events();
    let told = toy::told_i64(&events, &second, &[r("mw")]);
    let told_b = toy::answers(&events, second.id())
        .into_iter()
        .rev()
        .find(|(at, _)| *at == r("b"));
    let b_volume = match told_b.map(|(_, answer)| answer.downcast::<BoxShape>()) {
        Some(Answer::Final(Outcome::Value(shape))) => Some(shape.volume),
        _ => None,
    };
    let work = Work::of(&core, &counted()).since(&before);
    [first, second]
        .into_iter()
        .for_each(|request| core.end(request));
    core.drain();
    assert_eq!(told, fresh(toy::with_changed(&inputs, &change), &[r("mw")]));
    assert_eq!(b_volume, Some(125), "b is told its box, of side 5");
    let mut sides = watch.sides_in_order();
    sides.sort_unstable();
    assert_eq!(sides, [2, 3, 5], "w's box at each side, b's once");
    assert_eq!(work.runs_of(Shape::ID), 3, "w twice, b once: {work:?}");
    let set_aside = (work.set_aside_of(Shape::ID), work.set_aside());
    assert_eq!(set_aside, (1, 1), "w's cheap part alone: {work:?}");
    super::cheap_parts(&work, 1, 0, 1, "a body listed and then come for");
}

/// Scenario 15's inputs: R's members are a0, a shape of side "side"; x,
/// an `OverAShape` over the input on and a0; e = if sel then x else est;
/// top over e; and, for a second walk, b3, a shape of side "side3", m3 its
/// measure, and k = if f then m3 else est. The sides are 2 and 5, so that
/// each shape is a box of its own and passes the gate by itself; est is 3
/// and f false.
fn a_call_over_a_shape(on: bool, sel: bool) -> Vec<(InputKey, Input)> {
    let x = Declaration::new(OverAShape::ID)
        .bind("on", toy::input("on"))
        .bind("shape", toy::sibling(&["a0"]));
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("on", on),
        toy::named("sel", sel),
        toy::named("est", 3_i64),
        toy::named("side3", 5_i64),
        toy::named("f", false),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("a0", toy::shape("side")),
            ("x", x),
            (
                "e",
                toy::choose(toy::input("sel"), toy::sibling(&["x"]), toy::input("est")),
            ),
            ("top", toy::cell_over([toy::sibling(&["e"])])),
            ("b3", toy::shape("side3")),
            ("m3", toy::measure(toy::sibling(&["b3"]))),
            (
                "k",
                toy::choose(toy::input("f"), toy::sibling(&["m3"]), toy::input("est")),
            ),
        ]),
    ));
    inputs
}

/// The path of x's child c.
fn x_c() -> reify_eval_core::Path {
    toy::below("R", &["x", "c"])
}

/// A gated core of this module's kinds, which `watch` sees, with the tally
/// of the costly kind.
fn gated_core(watch: &Watch) -> (Core, GateKeeper, Tallied) {
    let (mut core, keeper) = toy::gated(builder(), watch);
    let costly = tally::add::<Changing>(&mut core);
    (core, keeper, costly)
}

/// What scenario 15's session gave: the work from the edit on, the
/// sections on the costly kind's tally, and the side of each box made.
struct Session {
    work: Work,
    costly: u64,
    sides: Vec<i64>,
}

/// Scenario 15's session, the case of Q2. Snapshot 1, with sel false,
/// asks for top and k: e reads est, and x is never worked out; k reads
/// est. Snapshot 2 sets sel and asks for c and for top. c's path waits on
/// x, so x's body starts for the request and waits for a0's section, held
/// at the gate; e's turn comes, and its own body starts, reads x and waits
/// on it. Where `two_walks`, the host then opens snapshot 3, edited from
/// snapshot 1 (f := true), and asks it for m3 and k: m3's body starts for
/// that request and waits for b3's section, held at the gate behind a0's,
/// and k, the entry snapshot 3's walk takes, now reads m3 and waits for
/// it, so snapshot 3 is told nothing yet. So when the gate lets a0's box
/// through, a second walk is going, and it goes on only once b3's box is
/// let through after. a0 is delivered, and x declares c. Every answer told
/// is a fresh core's.
fn dropping_a_body_no_demanded_path_waits_on(two_walks: bool) -> Session {
    let watch = Watch::default();
    let (mut core, keeper, costly) = gated_core(&watch);
    let inputs = a_call_over_a_shape(true, false);
    let s1 = core.snapshot(inputs.clone());
    let on_s1 = [r("top"), r("k")];
    let first = core.evaluate(&s1, toy::demand(&on_s1), Budget::unlimited());
    run_through(&mut core, &keeper, 0);
    let before = Work::of(&core, &counted());
    let tallied = costly.sections();
    let change = [toy::named("sel", true)];
    let s2 = toy::edited(&s1, change.clone());
    let both = [x_c(), r("top")];
    let second = core.evaluate(&s2, toy::demand(&both), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "a0's box is held");
    let waiting = Work::of(&core, &counted()).since(&before);
    let started = (waiting.runs_of(OverAShape::ID), waiting.runs_of(Choose::ID));
    assert_eq!(started, (1, 1), "x waits for a0, and e for x: {waiting:?}");
    let mut events = core.take_events();
    let third_change = [toy::named("f", true)];
    let on_s3 = [r("m3"), r("k")];
    let third = two_walks.then(|| {
        let s3 = toy::edited(&s1, third_change.clone());
        core.evaluate(&s3, toy::demand(&on_s3), Budget::unlimited())
    });
    if let Some(third) = &third {
        assert_eq!(core.turn(), Turn::SectionsRunning(2), "b3's box waits too");
        let waiting = Work::of(&core, &counted()).since(&before);
        assert_eq!(
            waiting.runs_of(toy::Measure::ID),
            1,
            "m3 waits for b3: {waiting:?}"
        );
        events.extend(core.take_events());
        let told = toy::answers(&events, third.id());
        assert!(told.is_empty(), "snapshot 3 is told nothing yet: {told:?}");
        keeper.open();
        while core.wait() != Turn::SectionsRunning(1) {}
        events.extend(core.take_events());
    }
    events.extend(run_through(&mut core, &keeper, 1));
    let work = Work::of(&core, &counted()).since(&before);
    let told_second = toy::told_i64(&events, &second, &both);
    let told_third = third
        .as_ref()
        .map(|third| toy::told_i64(&events, third, &on_s3));
    [Some(first), Some(second), third]
        .into_iter()
        .flatten()
        .for_each(|request| core.end(request));
    core.drain();
    let on_two = toy::with_changed(&inputs, &change);
    assert_eq!(told_second, fresh(on_two, &both), "snapshot 2");
    if let Some(told_third) = told_third {
        let on_three = toy::with_changed(&inputs, &third_change);
        assert_eq!(told_third, fresh(on_three, &on_s3), "snapshot 3");
    }
    Session {
        work,
        costly: costly.sections() - tallied,
        sides: watch.sides_in_order(),
    }
}

/// What scenario 15 asserts of a session, whether one walk or two go:
/// once x declares c, c stops waiting on x, and only e, the node whose
/// turn it is, waits on x: no demanded path does. x is dropped at that
/// moment and does not run on to its end, and e, which waited for it,
/// waits for a demanded path. When top comes for e, both run again from
/// the start: x and e each run twice and are each set aside once, the
/// cost Leo was told. a0's box is made once and c's section runs once, for
/// the request. e's first run is the one cheap part a confirmation
/// started with no demanded path waiting, and it runs twice; nobody came
/// for none. `walks` names the case.
fn dropped_at_once(session: &Session, walks: &str) {
    let Session {
        work,
        costly,
        sides: _,
    } = session;
    assert_eq!(*costly, 1, "{walks}: c's section, once");
    let set_aside = (
        work.set_aside_of(OverAShape::ID),
        work.set_aside_of(Choose::ID),
    );
    assert_eq!(set_aside, (1, 1), "{walks}: x and e, each once: {work:?}");
    let runs = (work.runs_of(OverAShape::ID), work.runs_of(toy::Cell::ID));
    assert_eq!(runs, (2, 1), "{walks}: x twice, top once: {work:?}");
    super::cheap_parts(work, 1, 0, 2, &format!("scenario 15, {walks}"));
}

/// Scenario 15 (Q2, "Drop it at once"; S5, A15), with one walk: as
/// `dropped_at_once` asserts, e's body runs twice and a0's box is made
/// once.
#[test]
fn a_body_no_demanded_path_waits_on_any_more_is_dropped_at_once() {
    let session = dropping_a_body_no_demanded_path_waits_on(false);
    dropped_at_once(&session, "one walk");
    let work = &session.work;
    assert_eq!(work.runs_of(Choose::ID), 2, "e twice: {work:?}");
    assert_eq!(session.sides, [2], "a0's box, once");
}

/// Scenario 15 with two walks going at once. When x declares c, snapshot
/// 3's walk is going, its entry k waiting on m3, and m3 on b3's box, so
/// that x is dropped beside a walk that is not paused, whose entry does
/// not wait on x. The same as with one walk, and snapshot 3's work runs
/// once each: b3's box after a0's, m3's body and k's.
#[test]
fn a_body_no_demanded_path_waits_on_any_more_is_dropped_at_once_with_two_walks() {
    let session = dropping_a_body_no_demanded_path_waits_on(true);
    dropped_at_once(&session, "two walks");
    let work = &session.work;
    let runs = (work.runs_of(Choose::ID), work.runs_of(toy::Measure::ID));
    assert_eq!(runs, (3, 1), "e twice, k and m3 once: {work:?}");
    assert_eq!(session.sides, [2, 5], "a0's box, then b3's");
}

/// Scenario 15, the exception (A15). Snapshot 1, with on false and sel
/// true, asks for top: x answers 0, reading no shape and declaring no
/// child. Snapshot 2 sets on and asks for a0 and for top: a0's body starts
/// for the request, and its box is held at the gate; x's turn comes, and
/// its own body starts, reads a0 and waits for it. A second request on
/// snapshot 2 then asks for c, whose path waits on x. When the gate opens,
/// x declares c, and c stops waiting on x: no demanded path waits on x any
/// more, but x is the node whose turn it is, so it is not dropped. It goes
/// on, reads c and answers: x runs once and nothing is set aside. A
/// demanded path came for each body the walk started, x's and e's, so
/// neither counter counts anything.
#[test]
fn the_body_of_the_node_whose_turn_it_is_is_not_dropped_as_its_last_demanded_path_goes() {
    let watch = Watch::default();
    let (mut core, keeper, costly) = gated_core(&watch);
    let inputs = a_call_over_a_shape(false, true);
    let s1 = core.snapshot(inputs.clone());
    let first = core.evaluate(&s1, toy::demand(&[r("top")]), Budget::unlimited());
    run_through(&mut core, &keeper, 0);
    let before = Work::of(&core, &counted());
    let tallied = costly.sections();
    let change = [toy::named("on", true)];
    let s2 = toy::edited(&s1, change.clone());
    let asked = [r("a0"), r("top")];
    let second = core.evaluate(&s2, toy::demand(&asked), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "a0's box is held");
    let waiting = Work::of(&core, &counted()).since(&before);
    assert_eq!(
        waiting.runs_of(OverAShape::ID),
        1,
        "x's own body waits for a0: {waiting:?}"
    );
    let mut events = core.take_events();
    let child = [x_c()];
    let for_c = core.evaluate(&s2, toy::demand(&child), Budget::unlimited());
    events.extend(run_through(&mut core, &keeper, 1));
    let work = Work::of(&core, &counted()).since(&before);
    let told = toy::told_i64(&events, &second, &[r("top")]);
    let told_c = toy::told_i64(&events, &for_c, &child);
    [first, second, for_c]
        .into_iter()
        .for_each(|request| core.end(request));
    core.drain();
    let on_s2 = toy::with_changed(&inputs, &change);
    assert_eq!(told, fresh(on_s2.clone(), &[r("top")]), "top as fresh");
    assert_eq!(told_c, fresh(on_s2, &child), "c as fresh");
    assert_eq!(watch.sides_in_order(), [2], "a0's box, once");
    assert_eq!(costly.sections() - tallied, 1, "c's section, once");
    let runs = (
        work.runs_of(OverAShape::ID),
        work.runs_of(Choose::ID),
        work.runs_of(toy::Cell::ID),
    );
    assert_eq!(runs, (1, 1, 1), "x, e and top, once each: {work:?}");
    super::cheap_parts(&work, 0, 0, 0, "scenario 15, the node whose turn it is");
}

/// Scenario 16's members of R at chain depth `depth`: u = vin / 100, which
/// answers 0 for vin = 30 and for 31; a = if flag then u else k; p = if
/// detail then a else est; x_1 over u, each next x over the one before,
/// `depth` of them, and t over the last. With flag false a reads no node,
/// so a and u are equally high; p and t are asked for in that order, a is
/// one read below p and u at least two below t, so a is filed first and
/// lies below u in the order.
fn a_cheap_node_read_from_below(depth: u64) -> Vec<(InputKey, Input)> {
    let mut members = vec![
        (
            String::from("u"),
            toy::divided(toy::cell(&["vin"]), toy::input("hundred")),
        ),
        (
            String::from("a"),
            toy::choose(toy::input("flag"), toy::sibling(&["u"]), toy::input("k")),
        ),
        (
            String::from("p"),
            toy::choose(
                toy::input("detail"),
                toy::sibling(&["a"]),
                toy::input("est"),
            ),
        ),
    ];
    let mut below = String::from("u");
    for at in 1..=depth {
        let name = format!("x{at}");
        members.push((
            name.clone(),
            toy::cell_over([toy::sibling(&[below.as_str()])]),
        ));
        below = name;
    }
    members.push((
        String::from("t"),
        toy::cell_over([toy::sibling(&[below.as_str()])]),
    ));
    let mut inputs = vec![
        toy::named("vin", 30_i64),
        toy::named("hundred", 100_i64),
        toy::named("flag", false),
        toy::named("k", 5_i64),
        toy::named("detail", true),
        toy::named("est", 3_i64),
    ];
    let members = members.iter().map(|(name, at)| (name.as_str(), at.clone()));
    inputs.extend(toy::root_scope("R", toy::members(members)));
    inputs
}

/// Scenario 16 (the cheap-look report's 4.5). p and t are asked for on
/// both snapshots. The edit turns p away from a, sets the flag, so that
/// a's new answer reads u, and changes vin, so that u is to be answered
/// again; u's answer comes out the same. The walk takes a first, and a's
/// cheap part reads u before u has had its turn; u's body would be
/// another node's body starting, a costly step no demanded path waits on,
/// so u waits with a, and the walk never takes u: u gets no re-check of
/// its own. Each x above u then waits in its turn, and t, asked for, comes
/// down the whole chain for u. The answers are a fresh core's, and of the
/// cells only u's body runs. Entries touched are 2d + c at chain depth d,
/// a known cost of the rule (each reader of u up to the demand set aside
/// and then re-checked) that the plain walk does not pay, pinned to leaf
/// δ (task #12118). a's look at u is its re-check, not a body, and u's body
/// starts for t: no body is started for a node no demanded path waits on,
/// so neither counter counts anything.
#[test]
fn a_cheap_node_read_by_a_cheap_part_from_below_gets_no_re_check_of_its_own() {
    let at_paths = [r("p"), r("t")];
    let change = [
        toy::named("detail", false),
        toy::named("flag", true),
        toy::named("vin", 31_i64),
    ];
    let depths = [at(1), at(3), at(10)];
    let mut touched = Vec::new();
    for depth in depths {
        let inputs = a_cheap_node_read_from_below(depth.n);
        let (mut core, _) = tallied_core(builder(), &Watch::default());
        let s1 = core.snapshot(inputs.clone());
        let (first, _) = toy::evaluate_to_rest(&mut core, &s1, &refs(&at_paths));
        let counted = [toy::Cell::ID, Choose::ID];
        let before = Work::of(&core, &counted);
        let s2 = toy::edited(&s1, change.clone());
        let (second, events) = toy::evaluate_to_rest(&mut core, &s2, &refs(&at_paths));
        let work = Work::of(&core, &counted).since(&before);
        let told = toy::told_i64(&events, &second, &at_paths);
        [first, second]
            .into_iter()
            .for_each(|request| core.end(request));
        core.drain();
        let fresh = fresh(toy::with_changed(&inputs, &change), &at_paths);
        assert_eq!(told, fresh, "depth {}", depth.n);
        assert_eq!(
            work.runs_of(toy::Cell::ID),
            1,
            "depth {}: u's body runs, no x's: {work:?}",
            depth.n
        );
        touched.push(work.touched);
        super::cheap_parts(&work, 0, 0, 0, &format!("scenario 16, depth {}", depth.n));
    }
    let pinned = bench::Expect::Pinned {
        shown: bench::Figure::Grows(bench::growth("2d", |at| 2 * at.n)),
        owner: bench::Owner::Delta,
        then: "the plain walk's figure, constant in d",
    };
    bench::expect_counts(&depths, &touched, "index entries touched", pinned);
}

/// Scenario 17's design, the family "a call declaring its child"
/// (snapshot_function/families.rs has its shape): `top { m = call([i],
/// calls) }`, i = 1, the call declaring its children only while on reads
/// true: at its one site, a cell given the call's sum less one. Nothing
/// reads u.
fn a_call_declaring_its_child() -> Vec<(InputKey, Input)> {
    let m = toy::call([toy::input("i")], toy::input("calls")).bind("when", toy::input("on"));
    let site = toy::site(&[1], false, -1, toy::cell(&[]));
    let mut inputs = vec![
        toy::named("calls", toy::Calls(vec![site])),
        toy::named("i", 1_i64),
        toy::named("on", true),
    ];
    inputs.extend(toy::root_scope("top", toy::members([("m", m)])));
    inputs
}

/// What scenario 17 counts: the call's results filed, its bodies started,
/// completed and dropped over the session, and at each of its two runs the
/// paths resolved, the store lookups made and the index entries touched.
#[derive(Debug, PartialEq, Eq)]
struct CaseB {
    filed: u64,
    started: u64,
    completed: u64,
    dropped: u64,
    /// (paths resolved, store lookups, index entries touched).
    at_step_3: (u64, u64, u64),
    at_step_6: (u64, u64, u64),
}

/// The session of scenario 17, with the last request's budget: open [m's
/// child] on snapshot 1; open it on snapshot 2 (on := false); run; open it
/// on snapshot 3 (u := 1); open it on snapshot 4 (on := true) under
/// `last`; run.
struct Scenario17 {
    core: Core,
    child: [Path; 1],
    /// The inputs of each snapshot, whose request is at the same place.
    settings: Vec<Vec<(InputKey, Input)>>,
    requests: Vec<Request>,
    events: Vec<Event>,
    whole: Work,
    at_step_3: (u64, u64, u64),
    at_step_6: (u64, u64, u64),
    /// The call's results filed before the last run.
    filed_before_step_6: u64,
}

fn scenario_17(last: Budget) -> Scenario17 {
    start_log();
    let mut core = toy::ungated(toy::with_every_kind_as::<Logging>(), &Watch::default());
    let inputs = a_call_declaring_its_child();
    let child = [toy::below("top", &["m"]).child(toy::call_step(&[1], None))];
    let edits = [
        vec![toy::named("on", false)],
        vec![toy::named("u", 1_i64)],
        vec![toy::named("on", true)],
    ];
    let mut snapshots = vec![core.snapshot(inputs.clone())];
    let mut settings = vec![inputs];
    for edit in &edits {
        let last = snapshots.last().expect("snapshot 1 is made");
        snapshots.push(toy::edited(last, edit.iter().cloned()));
        let set = settings.last().expect("snapshot 1 is set");
        settings.push(toy::with_changed(set, edit));
    }
    let open = |core: &mut Core, snapshot: &reify_eval_core::Snapshot, budget| {
        core.evaluate(snapshot, toy::demand(&child), budget)
    };
    let counted = [toy::Call::ID];
    let run = |core: &mut Core| {
        let before = Work::of(core, &counted);
        core.run();
        let work = Work::of(core, &counted).since(&before);
        (work.resolved, work.lookups, work.touched)
    };
    let before = Work::of(&core, &counted);
    let mut requests = vec![
        open(&mut core, &snapshots[0], Budget::unlimited()),
        open(&mut core, &snapshots[1], Budget::unlimited()),
    ];
    let at_step_3 = run(&mut core);
    let mut events = core.take_events();
    requests.extend([
        open(&mut core, &snapshots[2], Budget::unlimited()),
        open(&mut core, &snapshots[3], last),
    ]);
    let filed_before_step_6 = toy::Filed::in_store(&core).of(toy::Call::ID);
    let at_step_6 = run(&mut core);
    events.extend(core.take_events());
    let whole = Work::of(&core, &counted).since(&before);
    Scenario17 {
        core,
        child,
        settings,
        requests,
        events,
        whole,
        at_step_3,
        at_step_6,
        filed_before_step_6,
    }
}

/// The last request of scenario 17's session, for the child alone, and its
/// paths budget (contract 7.6; Leo's ruling of 2026-12-29, esc-10575-6,
/// question 1: "(A) it stands"). The confirmation answers the call again as
/// the node whose turn it is, a cheap part: it runs on past its child's
/// declaration to its end, and files a result nobody demanded, where a
/// fresh core drops it. Its path is charged to no request, so of the two
/// paths resolved the child's alone is, and a budget of 1 answers where a
/// fresh core needs 3.
#[test]
fn a_call_a_confirmation_runs_past_its_child_is_charged_to_no_request() {
    let within = |budget| {
        let mut session = scenario_17(Budget::paths(budget));
        let last = session.requests.last().expect("four requests are opened");
        let ended = toy::endings(&session.events, last.id());
        let filed = toy::Filed::in_store(&session.core).of(toy::Call::ID);
        let filed = (session.filed_before_step_6, filed);
        let requests = session.requests.drain(..);
        requests.for_each(|request| session.core.end(request));
        session.core.drain();
        (ended, session.at_step_6.0, filed)
    };
    assert_eq!(within(1), (Vec::new(), 2, (1, 2)));
    let budget = RequestError::PathsBudgetExhausted { budget: 0 };
    assert_eq!(within(0).0, [budget]);

    let mut inputs = a_call_declaring_its_child();
    inputs.push(toy::named("u", 1_i64));
    let child = toy::below("top", &["m"]).child(toy::call_step(&[1], None));
    let afresh = toy::fresh_resolved(toy::with_every_kind(), inputs, &[child]);
    assert_eq!(afresh, 3);
}

/// Scenario 17 (the PRD's section 10; the cheap-look report's case B), a
/// guard on a call that the core answers again as the node whose turn it
/// is. It runs past its child's declaration to its end, where a fresh core
/// drops it: a known limit of contract 10, which stands, the call being a
/// cheap part like any other (Leo's ruling of 2026-12-29 on esc-10575-6,
/// question 1). Its counts were the same under every rule the report tried,
/// and they must not grow. The session is `scenario_17`'s. Every answer is a
/// fresh core's. Every count is as main's walk gave it, measured on this tree
/// with the source as it stood before the rule (task #11515), except the
/// index entries touched at step 6, which fall from main's 7 to 6 (Leo's
/// ruling of 2026-12-25). The cause is the re-check of decision D4:
/// `Walk::decide` (src/confirm.rs) re-checks an ordinary dirty entry
/// outright and no longer looks at its kept readers first; only a child
/// its parent's run declared keeps main's test. The call's one run on its
/// walk's turn declares the child the request demands, which comes for it:
/// neither counter counts anything, and nothing is set aside.
#[test]
fn a_call_the_core_answers_again_costs_no_more_than_before_the_rule() {
    let Scenario17 {
        mut core,
        child,
        settings,
        requests,
        events,
        whole,
        at_step_3,
        at_step_6,
        filed_before_step_6: _,
    } = scenario_17(Budget::unlimited());
    super::cheap_parts(&whole, 0, 0, 0, "scenario 17");
    let calls = Runs::logged().of(toy::Call::ID);
    let measured = CaseB {
        filed: toy::Filed::in_store(&core).of(toy::Call::ID),
        started: calls.polled,
        completed: calls.completed,
        dropped: calls.dropped,
        at_step_3,
        at_step_6,
    };
    let told: Vec<_> = (requests.iter())
        .map(|request| bench::told(&events, request, &child))
        .collect();
    requests.into_iter().for_each(|request| core.end(request));
    core.drain();
    let every_kind = Kinds {
        builder: toy::with_every_kind,
        tallied: &[],
        counted: &[],
    };
    for (number, (told, set)) in told.iter().zip(settings).enumerate() {
        let fresh = bench::fresh_at(&every_kind, set, &child);
        assert_eq!(*told, fresh, "snapshot {} as fresh", number + 1);
    }
    let pinned = CaseB {
        filed: 2,
        started: 3,
        completed: 2,
        dropped: 1,
        at_step_3: (4, 14, 5),
        at_step_6: (2, 9, 6),
    };
    assert_eq!(
        measured, pinned,
        "the counts as on main, but one look fewer at step 6"
    );
}

/// Scenario 14's ring of two: a = if f then b else one, and b = if h then a
/// else two. With f and h both true each reads the other, a ring of waits,
/// and with either false it is no ring.
fn a_ring_of_two() -> Members {
    toy::members([
        (
            "a",
            toy::choose(toy::input("f"), toy::sibling(&["b"]), toy::input("one")),
        ),
        (
            "b",
            toy::choose(toy::input("h"), toy::sibling(&["a"]), toy::input("two")),
        ),
    ])
}

/// Scenario 14's inputs, at f true and h false: R's members are detailed
/// over the input d; arms, whose [0] adds its a and b, a ring of two, and
/// whose [1] is over the input est; r, which picks arms/[detailed]; and q,
/// a ring of two of the same declarations as arms', which nothing reads.
fn two_rings() -> Vec<(InputKey, Input)> {
    let mut arms = a_ring_of_two();
    arms.0.insert(
        Step::index(0),
        toy::cell_over([toy::sibling(&["a"]), toy::sibling(&["b"])]),
    );
    arms.0.insert(Step::index(1), toy::cell(&["est"]));
    let mut inputs = vec![
        toy::named("f", true),
        toy::named("h", false),
        toy::named("d", 0_i64),
        toy::named("one", 1_i64),
        toy::named("two", 2_i64),
        toy::named("est", 3_i64),
        toy::named("arms.members", arms),
        toy::named("q.members", a_ring_of_two()),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("detailed", toy::cell(&["d"])),
            ("arms", toy::scope("arms.members")),
            (
                "r",
                toy::picker(toy::sibling(&["detailed"]), toy::sibling(&["arms"])),
            ),
            ("q", toy::scope("q.members")),
        ]),
    ));
    inputs
}

/// Scenario 14's two edits: the first sets f := false and h := true, the
/// second f := true and d := 1, which makes a ring of arms' a and b, and of
/// q's, and turns r away from arms/[0].
fn two_rings_edits() -> [Vec<(InputKey, Input)>; 2] {
    [
        vec![toy::named("f", false), toy::named("h", true)],
        vec![toy::named("f", true), toy::named("d", 1_i64)],
    ]
}

/// The four nodes on scenario 14's rings: arms/a, arms/b, q/a and q/b.
fn on_the_rings() -> [reify_eval_core::Path; 4] {
    [
        toy::below("R", &["arms", "a"]),
        toy::below("R", &["arms", "b"]),
        toy::below("R", &["q", "a"]),
        toy::below("R", &["q", "b"]),
    ]
}

/// The answer `request` was told at each of `paths`, in order.
fn answers_at(
    events: &[Event],
    request: &Request,
    paths: &[reify_eval_core::Path],
) -> Vec<Answer<i64>> {
    let answer = |path| toy::answer_at(events, request, path).downcast::<i64>();
    paths.iter().map(answer).collect()
}

/// What a fresh core of this module's kinds answers at `paths` on a
/// snapshot of `two_rings` with both edits applied, failures included.
fn two_rings_fresh(paths: &[reify_eval_core::Path]) -> Vec<Answer<i64>> {
    let [first, second] = two_rings_edits();
    let inputs = toy::with_changed(&toy::with_changed(&two_rings(), &first), &second);
    let (mut fresh, _) = tallied_core(builder(), &Watch::default());
    let snapshot = fresh.snapshot(inputs);
    let request = fresh.evaluate(&snapshot, toy::demand(paths), Budget::unlimited());
    fresh.run();
    let told = answers_at(&fresh.take_events(), &request, paths);
    fresh.end(request);
    fresh.drain();
    told
}

/// What scenario 14's session gave under one naming of the rings' paths:
/// what r and q/a were told on the third snapshot and the work done for
/// it; then what arms/a and arms/b were told when a later request came for
/// them and the work done for that; and the order a request for all four
/// on a snapshot of their own is told them in.
#[derive(Debug, PartialEq)]
struct TwoRings {
    told: Vec<Answer<i64>>,
    work: Work,
    later: Vec<Answer<i64>>,
    later_work: Work,
    told_in: Vec<reify_eval_core::Path>,
}

/// Scenario 14's session, the four nodes of the rings named in `order`:
/// each is asked for, one by one in that order, on a snapshot of no input,
/// where no body runs, so that their keys order so (as in scenario 18,
/// `cycles::breaking_a_ring_of_three_cells_runs_each_cell_s_body_once_whatever_order_their_keys_take`).
/// Then r is asked for on `two_rings`, and on its first edit: arms' a and
/// b run under r each time and file what they read, and q's never run.
/// The second edit is asked for r and q/a. Its walk comes to arms/a, whose
/// f changed: its lookup follows the store to b, whose re-check reads a,
/// a ring no demanded path waits on. q/a, new to the snapshot, is looked
/// up for the request and follows the same records to q/b and back, a
/// ring a demanded path waits on. Both are there at the first rest.
fn two_rings_session(order: &[usize]) -> TwoRings {
    let paths = on_the_rings();
    let (mut core, _) = tallied_core(builder(), &Watch::default());
    let nothing = core.snapshot(Vec::new());
    for at in order {
        let request = core.evaluate(&nothing, toy::demand([&paths[*at]]), Budget::unlimited());
        core.run();
        core.end(request);
    }
    core.take_events();
    assert_eq!(
        Work::of(&core, &counted()).runs(),
        0,
        "no body runs as the order {order:?} is set"
    );

    let at_r = [r("r")];
    let s1 = core.snapshot(two_rings());
    let first = core.evaluate(&s1, toy::demand(&at_r), Budget::unlimited());
    core.run();
    let [edit, second_edit] = two_rings_edits();
    let s2 = toy::edited(&s1, edit);
    let second = core.evaluate(&s2, toy::demand(&at_r), Budget::unlimited());
    core.run();
    core.take_events();

    let before = Work::of(&core, &counted());
    let s3 = toy::edited(&s2, second_edit);
    let asked = [r("r"), paths[2].clone()];
    let third = core.evaluate(&s3, toy::demand(&asked), Budget::unlimited());
    core.run();
    let told = answers_at(&core.take_events(), &third, &asked);
    let after = Work::of(&core, &counted());

    let waiting = [paths[0].clone(), paths[1].clone()];
    let later = core.evaluate(&s3, toy::demand(&waiting), Budget::unlimited());
    core.run();
    let later_told = answers_at(&core.take_events(), &later, &waiting);
    let later_work = Work::of(&core, &counted()).since(&after);
    for request in [first, second, third, later] {
        core.end(request);
    }
    core.drain();
    TwoRings {
        told,
        work: after.since(&before),
        later: later_told,
        later_work,
        told_in: rings_answered_in_order(&mut core),
    }
}

/// The order `core` tells the answers at the four nodes of scenario 14's
/// rings in, all four asked for on a snapshot of their own, where arms' a
/// and b are a ring of two cells and q's another, of declarations of their
/// own. Rings of bodies answer at one ring-breaking, ring by ring in the
/// order of their least keys and each in key order, so the order told
/// shows how the four keys order.
fn rings_answered_in_order(core: &mut Core) -> Vec<reify_eval_core::Path> {
    let ring = |term: &str| {
        let over = |other: &str| toy::cell_over([toy::sibling(&[other]), toy::input(term)]);
        toy::members([("a", over("b")), ("b", over("a"))])
    };
    let mut inputs = vec![
        toy::named("one", 1_i64),
        toy::named("two", 2_i64),
        toy::named("arms.members", ring("one")),
        toy::named("q.members", ring("two")),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("arms", toy::scope("arms.members")),
            ("q", toy::scope("q.members")),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let paths = on_the_rings();
    let request = core.evaluate(&snapshot, toy::demand(&paths), Budget::unlimited());
    core.run();
    let told = toy::answers(&core.take_events(), request.id());
    core.end(request);
    core.drain();
    told.into_iter().map(|(path, _)| path).collect()
}

/// Scenario 14 (Q3, "The ring waits whole"; A13, contract 7.7). Two rings
/// of waits at one rest: arms' a and b, which the walk's turn came to and
/// no demanded path waits on, and q's, which the request waits on. Under
/// every order of the four nodes' keys the counts are the same. The ring
/// the request waits on is broken as 7.7 says: its lookups miss, and its
/// two bodies start once each and answer "cycle". The other waits whole:
/// nothing on it is made to miss and no body starts for it, so every node
/// of it waits for a demanded path, a, whose turn it was, and b's re-check
/// included, and no cheap part runs. A later request for a and b finds
/// that ring again, now waited on, and both answer "cycle" as a fresh core
/// answers them, each body starting once. Main's arm made every lookup of
/// every ring it found miss, in key order, so a's and b's bodies started
/// for nobody at the first rest.
#[test]
fn a_ring_no_demanded_path_waits_on_waits_whole_whatever_the_order_of_its_keys() {
    let paths = on_the_rings();
    let asked = [r("r"), paths[2].clone()];
    let waiting = [paths[0].clone(), paths[1].clone()];
    let cycle = Answer::Final(Outcome::Failure(Failure::Cycle));
    let mut sessions = BTreeMap::new();
    for order in crate::every_order::orders(paths.len()) {
        let session = two_rings_session(&order);
        assert_eq!(
            session.told,
            two_rings_fresh(&asked),
            "r and q/a, order {order:?}"
        );
        assert_eq!(session.told[1], cycle, "q/a, order {order:?}");
        assert_eq!(
            session.later,
            two_rings_fresh(&waiting),
            "arms/a and b, order {order:?}"
        );
        assert_eq!(
            session.later,
            [cycle.clone(), cycle.clone()],
            "order {order:?}"
        );

        let work = &session.work;
        assert_eq!(
            work.runs_of(Choose::ID),
            2,
            "q's two bodies start once each, and none of arms' a and b, order {order:?}: {work:?}"
        );
        super::cheap_parts(
            work,
            0,
            0,
            0,
            &format!("the third snapshot, order {order:?}"),
        );
        let later = &session.later_work;
        assert_eq!(
            later.runs_of(Choose::ID),
            2,
            "arms' a and b start once each for the later request, order {order:?}: {later:?}"
        );
        super::cheap_parts(
            later,
            0,
            0,
            0,
            &format!("the later request, order {order:?}"),
        );
        sessions.insert(order, session);
    }

    let counts: BTreeSet<_> = sessions
        .values()
        .map(|session| {
            (
                format!("{:?}", session.work),
                format!("{:?}", session.later_work),
            )
        })
        .collect();
    assert_eq!(
        counts.len(),
        1,
        "the same counts under every order of the keys: {counts:?}"
    );
    let told_in: BTreeSet<_> = sessions.values().map(|session| &session.told_in).collect();
    assert_eq!(
        told_in.len(),
        8,
        "the orders of the four keys fall into the eight orders of the rings and of the nodes \
         within each, each seen: {told_in:?}"
    );
}
