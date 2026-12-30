//! A request's store memory budget (contract 5.5, 7.6): the whole store
//! counts against it, in the bytes `Core::store_size` reports, whichever
//! request filed what. It is met at each filing and when a request opens by
//! trimming what nothing live holds. Where trimming all of that would not
//! meet it, the request ends, the tightest first, and nothing is dropped
//! for it (as ruled, esc-10573-3, R4); every other request goes on.

use std::ops::RangeInclusive;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Declaration, Erased, Event, Failure, Hash128, Held, Input,
    InputKey, Kind, KindId, Outcome, OutsideEngine, Path, Previous, Produced, Ref, Release,
    RequestError, RequestId, Turn,
};
use reify_eval_kind_checks::{Answered, At, OnePerRequest, order_check};

use crate::toy::{self, BoxShape, Cell, Contented, Got, Measure, Shape, Watch, Work};
use crate::trim_kinds::{self, ShapeFrom};
use crate::warm::{self, Warm};

/// A budget bounding only the store, at `bytes`.
fn store_budget(bytes: u64) -> Budget {
    Budget::unlimited().with_store_memory(bytes)
}

/// Roots "c0", "c1", …, `count` of them, each a cell over the input "x0",
/// "x1", … set to `base`, `base + 1`, …; and the paths of the roots, in
/// that order.
fn cells(count: usize, base: i64) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let mut inputs = Vec::new();
    let mut paths = Vec::new();
    for (index, value) in (0..count).zip(base..) {
        let (root, input) = (format!("c{index}"), format!("x{index}"));
        inputs.push(toy::named(&input, value));
        inputs.push(toy::root(&root, toy::cell(&[&input])));
        paths.push(toy::at(&root));
    }
    (inputs, paths)
}

/// The i64s at `paths` a request with no budget on a new snapshot of
/// `inputs` is told; the request is then ended and the snapshot and what
/// was told dropped, so that what it filed is left unkept.
fn filed_and_let_go(core: &mut Core, inputs: Vec<(InputKey, Input)>, paths: &[Path]) -> Vec<i64> {
    let snapshot = core.snapshot(inputs);
    let request = core.evaluate(&snapshot, toy::demand(paths), Budget::unlimited());
    core.run();
    let told = toy::told_i64(&core.take_events(), &request, paths);
    core.end(request);
    told
}

/// Each request the core ended among `events`, in order, with the store
/// budget that ended it; an ending for another cause fails the test.
fn store_endings(events: &[Event]) -> Vec<(RequestId, u64)> {
    let ended = events.iter().filter_map(|event| match event {
        Event::Ended { request, error, .. } => Some((request, error)),
        _ => None,
    });
    ended
        .map(|(request, error)| match error {
            RequestError::StoreBudgetExhausted { budget } => (*request, *budget),
            other => panic!("only a store budget ends a request here, not {other:?}"),
        })
        .collect()
}

#[test]
fn a_request_whose_filings_pass_its_store_budget_trims_older_unkept_results_and_goes_on() {
    let mut core = toy::with_cell().build();
    let (old, old_paths) = cells(3, 100);
    filed_and_let_go(&mut core, old, &old_paths);
    assert_eq!(core.store_size(), 3);

    for base in [0, 10, 20] {
        let (inputs, paths) = cells(4, base);
        let snapshot = core.snapshot(inputs);
        let request = core.evaluate(&snapshot, toy::demand(&paths), store_budget(4));
        assert_eq!(
            core.store_size(),
            if base == 0 { 3 } else { 4 },
            "at opening the store is within the budget, and nothing is trimmed"
        );
        assert_eq!(core.turn(), Turn::Idle);
        let events = core.take_events();
        assert_eq!(
            toy::told_i64(&events, &request, &paths),
            Vec::from_iter(base..base + 4)
        );
        assert_eq!(store_endings(&events), []);
        assert_eq!(
            core.store_size(),
            4,
            "the request's own four results; every older one was trimmed as it filed"
        );
        core.end(request);
    }
}

#[test]
fn a_request_whose_own_kept_results_exceed_its_store_budget_ends_once_and_a_shared_request_goes_on()
{
    let mut core = toy::with_cell().build();
    let (inputs, paths) = cells(5, 0);
    let snapshot = core.snapshot(inputs);
    let bounded = core.evaluate(&snapshot, toy::demand(&paths), store_budget(3));
    let unbounded = core.evaluate(&snapshot, toy::demand(&paths), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();

    assert_eq!(store_endings(&events), [(bounded.id(), 3)]);
    let ended_at = events
        .iter()
        .position(|event| matches!(event, Event::Ended { .. }))
        .expect("the bounded request is ended");
    let told_bounded = toy::answers(&events, bounded.id());
    assert!(
        told_bounded.len() < paths.len(),
        "ended before every answer"
    );
    assert_eq!(
        toy::answers(&events[..ended_at], bounded.id()).len(),
        told_bounded.len(),
        "nothing is told to the request after it is ended"
    );
    for (path, answer) in told_bounded {
        let at = paths
            .iter()
            .position(|demanded| *demanded == path)
            .expect("a demanded path");
        assert_eq!(
            toy::value_of::<i64>(answer),
            i64::try_from(at).expect("few paths"),
            "an answer told before the ending stays final"
        );
    }
    assert_eq!(
        toy::told_i64(&events, &unbounded, &paths),
        [0, 1, 2, 3, 4],
        "the request with no store budget is answered in full"
    );
}

#[test]
fn a_request_opened_under_a_store_budget_the_store_exceeds_trims_at_opening_or_is_ended() {
    let mut core = toy::with_cell().build();
    let (old, old_paths) = cells(5, 100);
    filed_and_let_go(&mut core, old, &old_paths);
    let (inputs, paths) = cells(2, 0);
    let snapshot = core.snapshot(inputs);
    let request = core.evaluate(&snapshot, toy::demand(&paths), store_budget(2));
    assert!(
        core.store_size() <= 2,
        "the whole store counts: trimmed at opening, before any filing"
    );
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();
    assert_eq!(store_endings(&events), []);
    assert_eq!(toy::told_i64(&events, &request, &paths), [0, 1]);
    assert_eq!(core.store_size(), 2);

    let (kept, kept_paths) = cells(5, 200);
    let keeping = core.snapshot(kept);
    let (_keeper, _) =
        toy::evaluate_to_idle(&mut core, &keeping, &kept_paths.iter().collect::<Vec<_>>());
    let (inputs, paths) = cells(1, 300);
    let snapshot = core.snapshot(inputs);
    let unmet = core.evaluate(&snapshot, toy::demand(&paths), store_budget(2));
    assert_eq!(
        store_endings(&core.take_events()),
        [(unmet.id(), 2)],
        "ended at opening: what live requests keep cannot be trimmed"
    );
    let runs = core.counters().body_runs(Cell::ID);
    assert_eq!(core.turn(), Turn::Idle);
    assert!(toy::answers(&core.take_events(), unmet.id()).is_empty());
    assert_eq!(
        core.counters().body_runs(Cell::ID),
        runs,
        "nothing is run for it"
    );
}

/// What a value of `Big` costs the store.
const BIG_SIZE: u64 = 1000;

/// The code of `Big`'s failure where it reads zero.
const ZERO: &str = "zero";

/// Reads the i64 at "n": its value is n, its own failure `ZERO` where n is
/// zero. Each of its values costs the store `BIG_SIZE` bytes.
struct Big;

impl Kind for Big {
    type Out = i64;
    const ID: KindId = KindId("budget.big");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(match toy::read_int(cx, "n").await {
            Ok(Some(0)) => Outcome::Failure(Failure::OfKind {
                kind: Self::ID,
                code: ZERO,
            }),
            Ok(Some(n)) => Outcome::of(n),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &i64) -> u64 {
        BIG_SIZE
    }
}

/// A `Big` over the host-named input `n`.
fn big(n: &str) -> Declaration {
    Declaration::new(Big::ID).bind("n", toy::input(n))
}

fn with_big() -> Builder {
    toy::with_cell().kind::<Big>().expect("distinct kinds")
}

/// Root "failing", a `Big` over zero, and root "c", a cell over 5.
fn failing_beside_a_cell() -> Vec<(InputKey, Input)> {
    vec![
        toy::named("zero", 0_i64),
        toy::named("x", 5_i64),
        toy::root("failing", big("zero")),
        toy::root("c", toy::cell(&["x"])),
    ]
}

#[test]
fn a_kind_s_size_is_what_its_value_costs_the_store_and_a_failure_costs_what_the_store_holds() {
    let (failing, c) = (toy::at("failing"), toy::at("c"));
    let mut alone = with_big().build();
    let both = [failing.clone(), c.clone()];
    let snapshot = alone.snapshot(failing_beside_a_cell());
    let (request, _) = toy::evaluate_to_idle(&mut alone, &snapshot, &[&both[0], &both[1]]);
    alone.end(request);
    let failure_and_cell = alone.store_size();
    assert!(
        failure_and_cell < BIG_SIZE,
        "the failure and the cell cost less than one value of Big"
    );

    let mut core = with_big().build();
    let at_big = [toy::at("big")];
    let dropped = vec![toy::named("one", 1_i64), toy::root("big", big("one"))];
    assert_eq!(filed_and_let_go(&mut core, dropped.clone(), &at_big), [1]);
    let held = core.snapshot([toy::named("two", 2_i64), toy::root("big", big("two"))]);
    let (_keeper, _) = toy::evaluate_to_idle(&mut core, &held, &[&at_big[0]]);
    assert_eq!(core.store_size(), 2 * BIG_SIZE);
    let trimmed = core.counters().results_trimmed();

    let snapshot = core.snapshot(failing_beside_a_cell());
    let budget = store_budget(BIG_SIZE + failure_and_cell);
    let (request, events) = toy::evaluate_within(&mut core, &snapshot, &[&failing, &c], budget);

    assert_eq!(
        store_endings(&events),
        [],
        "the kept value, the failure and the cell fit the budget"
    );
    assert_eq!(
        toy::failed(toy::answer_at(&events, &request, &failing)),
        Failure::OfKind {
            kind: Big::ID,
            code: ZERO
        }
    );
    assert_eq!(toy::told_i64(&events, &request, &[c]), [5]);
    assert_eq!(
        core.counters().results_trimmed() - trimmed,
        1,
        "the unkept value is trimmed at opening"
    );
    let filed = toy::Filed::in_store(&core);
    assert_eq!((filed.of(Big::ID), filed.of(Cell::ID)), (2, 1));
    let runs = core.counters().body_runs(Big::ID);
    assert_eq!(filed_and_let_go(&mut core, dropped, &at_big), [1]);
    assert_eq!(
        core.counters().body_runs(Big::ID),
        runs + 1,
        "trimmed, so run again"
    );
}

#[test]
fn two_requests_whose_store_budgets_one_filing_passes_end_the_tighter_first() {
    let mut core = with_big().build();
    let at_big = toy::at("big");
    let snapshot = core.snapshot([toy::named("n", 4_i64), toy::root("big", big("n"))]);
    let looser = core.evaluate(&snapshot, toy::demand([&at_big]), store_budget(5));
    let tighter = core.evaluate(&snapshot, toy::demand([&at_big]), store_budget(3));
    let roomy = core.evaluate(&snapshot, toy::demand([&at_big]), store_budget(BIG_SIZE));
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();

    assert_eq!(
        store_endings(&events),
        [(tighter.id(), 3), (looser.id(), 5)],
        "nothing is trimmable, so each budget the kept value exceeds ends its request, the \
         tightest first"
    );
    assert_eq!(toy::told_i64(&events, &roomy, &[at_big]), [4]);
}

/// The store-budget endings of B, which has a budget of 5 on SB: A, with
/// a budget of 3 on SA, demands four cells and is ended by its budget,
/// while B demands one cell; then, the host still holding SA or not as
/// `hold` says, B demands four cells.
fn looser_after_tighter(hold: bool) -> Vec<(RequestId, u64)> {
    let mut core = toy::with_cell().build();
    let (a_inputs, a_paths) = cells(4, 0);
    let (b_inputs, b_paths) = cells(4, 100);
    let sa = core.snapshot(a_inputs);
    let a = core.evaluate(&sa, toy::demand(&a_paths), store_budget(3));
    let _sa = hold.then_some(sa);
    let sb = core.snapshot(b_inputs);
    let b = core.evaluate(&sb, toy::demand(&b_paths[..1]), store_budget(5));
    assert_eq!(core.turn(), Turn::Idle);
    assert_eq!(store_endings(&core.take_events()), [(a.id(), 3)]);

    core.replace_demand(&b, toy::demand(&b_paths));
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();
    let endings = store_endings(&events);
    if endings.is_empty() {
        assert_eq!(toy::answers(&events, b.id()).len(), 3);
    }
    endings
}

#[test]
fn the_looser_of_two_store_budgets_is_not_ended_once_the_tighter_s_snapshot_stops_keeping_its_results()
 {
    assert_eq!(
        looser_after_tighter(false),
        [],
        "SA is gone with A, so its results are trimmed to fit B"
    );
    assert_eq!(
        looser_after_tighter(true).len(),
        1,
        "while the host holds SA, A's results are kept and B's budget cannot be met"
    );
}

/// The store's size, and how many cells it holds.
fn cells_in_store(core: &Core) -> (u64, u64) {
    (core.store_size(), toy::Filed::in_store(core).of(Cell::ID))
}

/// Asserts that a request with no budget on a new snapshot of `inputs` is
/// told `told` at `paths` with no cell's body run: the store found every
/// result.
fn found_with_no_run(
    core: &mut Core,
    inputs: Vec<(InputKey, Input)>,
    paths: &[Path],
    told: &[i64],
) {
    let runs = core.counters().body_runs(Cell::ID);
    assert_eq!(filed_and_let_go(core, inputs, paths), told);
    assert_eq!(core.counters().body_runs(Cell::ID), runs, "found, not run");
}

/// Contract 5.5, as ruled (Leo, 2026-12-14, esc-10573-3, R4, "End it, drop
/// nothing"): the store checks first whether dropping everything that may
/// be trimmed would meet a budget, and where it would not, the request
/// ends once and nothing is dropped for it. Three older cells are let go
/// first. (a) At opening: a live request with no budget keeps five cells,
/// more than a new request's budget of 2 bytes even without the older
/// three. (b) At a filing: the request's own `Big`, which it keeps, passes
/// its budget of half a `Big`, beside the older three and a request with
/// no budget on the same snapshot. In each case the store's size and the
/// older cells are as they were, a snapshot of the older inputs finds them
/// with no body run, and the request with no budget keeps its results and
/// gets its answers.
#[test]
fn a_request_whose_store_budget_cannot_be_met_ends_and_drops_nothing() {
    let (old, old_paths) = cells(3, 100);

    let mut core = with_big().build();
    assert_eq!(
        filed_and_let_go(&mut core, old.clone(), &old_paths),
        [100, 101, 102]
    );
    let (kept, kept_paths) = cells(5, 200);
    let keeping = core.snapshot(kept.clone());
    let refs: Vec<&Path> = kept_paths.iter().collect();
    let (unbounded, events) = toy::evaluate_to_idle(&mut core, &keeping, &refs);
    assert_eq!(
        toy::told_i64(&events, &unbounded, &kept_paths),
        [200, 201, 202, 203, 204]
    );
    let before = cells_in_store(&core);
    let (inputs, paths) = cells(1, 300);
    let snapshot = core.snapshot(inputs);
    let unmet = core.evaluate(&snapshot, toy::demand(&paths), store_budget(2));
    assert_eq!(core.turn(), Turn::Idle);
    assert_eq!(store_endings(&core.take_events()), [(unmet.id(), 2)]);
    assert_eq!(cells_in_store(&core), before, "(a): nothing is dropped");
    found_with_no_run(&mut core, old.clone(), &old_paths, &[100, 101, 102]);
    found_with_no_run(&mut core, kept, &kept_paths, &[200, 201, 202, 203, 204]);

    let mut core = with_big().build();
    assert_eq!(
        filed_and_let_go(&mut core, old.clone(), &old_paths),
        [100, 101, 102]
    );
    let (old_size, old_cells) = cells_in_store(&core);
    let (at_big, c) = (toy::at("big"), toy::at("c"));
    let snapshot = core.snapshot([
        toy::named("n", 4_i64),
        toy::named("x", 5_i64),
        toy::root("big", big("n")),
        toy::root("c", toy::cell(&["x"])),
    ]);
    let unmet = core.evaluate(
        &snapshot,
        toy::demand([&at_big]),
        store_budget(BIG_SIZE / 2),
    );
    let unbounded = core.evaluate(&snapshot, toy::demand([&at_big, &c]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();
    assert_eq!(store_endings(&events), [(unmet.id(), BIG_SIZE / 2)]);
    assert_eq!(toy::told_i64(&events, &unbounded, &[at_big, c]), [4, 5]);
    assert_eq!(
        cells_in_store(&core),
        (old_size + BIG_SIZE + 1, old_cells + 1),
        "(b): nothing is dropped"
    );
    found_with_no_run(&mut core, old, &old_paths, &[100, 101, 102]);
}

/// A request ended for its store budget keeps none of its results for the
/// rest of that turn, so a second request is not ended where trimming
/// them would bring the store within its budget. Within one turn: A,
/// with a budget of `tight` bytes on SA, is answered `a_paths`, which it
/// keeps, and the host lets SA go; B, with a budget of `tight` plus 1 on
/// SB, demands one `Weighed` of 2 bytes, whose one filing passes both
/// budgets. A's budget cannot be met while A keeps its results, so A ends;
/// then nothing live keeps them, and B fits once they are trimmed. The
/// store-budget endings, and how many results were trimmed.
fn one_filing_passing_two_budgets(
    a_inputs: Vec<(InputKey, Input)>,
    a_paths: &[Path],
    tight: u64,
) -> (Vec<(RequestId, u64)>, u64) {
    let mut core = trim_kinds::with_weighed().build();
    let sa = core.snapshot(a_inputs);
    let a = core.evaluate(&sa, toy::demand(a_paths), store_budget(tight));
    assert_eq!(core.turn(), Turn::Idle);
    assert_eq!(store_endings(&core.take_events()), []);
    assert_eq!(core.store_size(), tight, "A's results fill its budget");
    drop(sa);
    let w = toy::at("w");
    let sb = core.snapshot([
        toy::named("two", 2_i64),
        toy::root("w", trim_kinds::weighed(toy::input("two"))),
    ]);
    let trimmed = core.counters().results_trimmed();
    let b = core.evaluate(&sb, toy::demand([&w]), store_budget(tight + 1));
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();
    let endings = store_endings(&events);
    assert!(
        endings.contains(&(a.id(), tight)),
        "A's budget cannot be met while A keeps its results: {endings:?}"
    );
    if !endings.contains(&(b.id(), tight + 1)) {
        assert_eq!(toy::told_i64(&events, &b, &[w]), [2]);
        assert!(core.store_size() <= tight + 1);
    }
    (endings, core.counters().results_trimmed() - trimmed)
}

/// The smallest model in which ending one request in a turn spares
/// another in that turn: the ended request keeps none of its results, so
/// trimming them meets the second budget and the second request is not
/// ended. `the_looser_of_two_store_budgets_is_not_ended_once_the_tighter_s_snapshot_stops_keeping_its_results`
/// ends A in one turn and passes B's budget in a later one; here one
/// filing passes both budgets in one turn. A keeps three cells.
#[test]
fn ending_the_tighter_of_two_store_budgets_in_a_turn_spares_the_looser() {
    let (inputs, paths) = cells(3, 0);
    let (endings, trimmed) = one_filing_passing_two_budgets(inputs, &paths, 3);
    assert_eq!(endings.len(), 1, "only A is ended: {endings:?}");
    assert!(trimmed > 0, "A's results are trimmed to fit B");
}

/// As `ending_the_tighter_of_two_store_budgets_in_a_turn_spares_the_looser`,
/// where A's results are failures, which only an open index answering
/// with their content keeps. A keeps three cells
/// that each divide by zero.
#[test]
fn ending_the_tighter_of_two_store_budgets_in_a_turn_spares_the_looser_where_its_results_failed() {
    let mut inputs = Vec::new();
    let mut paths = Vec::new();
    for (index, value) in (0..3).zip(10_i64..) {
        let (root, input) = (format!("f{index}"), format!("y{index}"));
        inputs.push(toy::named(&input, value));
        inputs.push(toy::root(
            &root,
            toy::divided(toy::cell(&[&input]), toy::constant(0)),
        ));
        paths.push(toy::at(&root));
    }
    let failing = {
        let mut core = trim_kinds::with_weighed().build();
        let snapshot = core.snapshot(inputs.clone());
        let refs: Vec<&Path> = paths.iter().collect();
        let (request, _) = toy::evaluate_to_idle(&mut core, &snapshot, &refs);
        core.end(request);
        core.store_size()
    };
    let (endings, trimmed) = one_filing_passing_two_budgets(inputs, &paths, failing);
    assert_eq!(endings.len(), 1, "only A is ended: {endings:?}");
    assert!(trimmed > 0, "A's failures are trimmed to fit B");
}

/// Root scope "root": x, a warm node over the input "target" with
/// tolerance 2; s, a toy shape whose side is x; m, a measure of s; and v,
/// a verdict cell over m, then x.
fn pinned(target: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("target", target)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("x", warm::warm(toy::input("target"), 2)),
            (
                "s",
                Declaration::new(Shape::ID).bind("side", toy::sibling(&["x"])),
            ),
            ("m", toy::measure(toy::sibling(&["s"]))),
            (
                "v",
                toy::cell_over([toy::sibling(&["m"]), toy::sibling(&["x"])]),
            ),
        ]),
    ));
    inputs
}

/// What a core in the debug mode or not, as `debug` says, tells of x, m
/// and v on a snapshot with target 21 under a store budget one byte above
/// what the store holds once a snapshot with target 10 was answered and
/// dropped; with how many times x's body ran for it, whether its results
/// were trimmed, and whether any answer was disagreed with.
fn pinned_answers(debug: bool) -> (Vec<i64>, u64, bool, bool) {
    let builder = warm::with_warm()
        .kind::<Shape>()
        .and_then(|builder| builder.kind::<Measure>())
        .expect("distinct kinds");
    let builder = if debug { builder.debug_mode() } else { builder };
    let mut core = toy::ungated(builder, &Watch::default());
    let paths = ["x", "m", "v"].map(toy::member);
    assert_eq!(
        filed_and_let_go(&mut core, pinned(10), &paths),
        [10, 1000, 1010]
    );
    let budget = core.store_size() + 1;
    let (trimmed, before) = (
        core.counters().results_trimmed(),
        Work::of(&core, &[Warm::ID]),
    );

    let snapshot = core.snapshot(pinned(21));
    let request = core.evaluate(&snapshot, toy::demand(&paths), store_budget(budget));
    core.run();
    let events = core.take_events();
    assert_eq!(store_endings(&events), []);
    (
        toy::told_i64(&events, &request, &paths),
        Work::of(&core, &[Warm::ID]).since(&before).runs(),
        core.counters().results_trimmed() > trimmed,
        !toy::disagreements(&events).is_empty(),
    )
}

#[test]
fn a_nondeterministic_answer_is_pinned_for_every_reader_in_its_snapshot() {
    for debug in [false, true] {
        let (told, runs, trimmed, disagreed) = pinned_answers(debug);
        assert_eq!(
            told,
            [20, 8000, 8020],
            "x is last time's 10 carried into [19, 23] (not its cold 21), and the shape and \
             the verdict both read that x, though trimming ran between their reads"
        );
        assert_eq!((runs, trimmed, disagreed), (1, true, false));
    }
}

/// A cut of the box at "shape": a box of side one more than its volume
/// modulo 7, claimed deterministic.
struct Cut;

impl Kind for Cut {
    type Out = BoxShape;
    const ID: KindId = KindId("budget.cut");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<BoxShape> {
        trim_kinds::box_from(cx, |volume| 1 + volume % 7).await
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A fillet of the box at "shape": a box of side one more than its volume
/// modulo 5, claimed deterministic.
struct Fillet;

impl Kind for Fillet {
    type Out = BoxShape;
    const ID: KindId = KindId("budget.fillet");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<BoxShape> {
        trim_kinds::box_from(cx, |volume| 1 + volume % 5).await
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The volume of `answer`, a final shape.
fn volume_of(answer: Answer<Erased>) -> i64 {
    match answer.downcast::<BoxShape>() {
        Answer::Final(Outcome::Value(shape)) => shape.volume,
        other => panic!("expected a final shape, got {other:?}"),
    }
}

/// The shape kinds of the slider session.
const STAGES: [KindId; 3] = [Shape::ID, Cut::ID, Fillet::ID];

/// What the slider session's request may hold in the store.
const SLIDER_BUDGET: u64 = 8;

/// Two roots, "r1" and "r2", each a scope of the same members: box, a toy
/// shape of side "w"; cut, a cut of box; fillet, a fillet of cut.
fn slider(w: i64) -> Vec<(InputKey, Input)> {
    let stages = toy::members([
        ("box", toy::shape("w")),
        (
            "cut",
            Declaration::new(Cut::ID).bind("shape", toy::sibling(&["box"])),
        ),
        (
            "fillet",
            Declaration::new(Fillet::ID).bind("shape", toy::sibling(&["cut"])),
        ),
    ]);
    vec![
        toy::named("w", w),
        toy::named("stages", stages),
        toy::root("r1", toy::scope("stages")),
        toy::root("r2", toy::scope("stages")),
    ]
}

#[test]
fn trimmed_shapes_released_once_and_slider_session_stays_bounded() {
    let watch = Watch::default();
    let builder = toy::with_toys()
        .kind::<toy::Scope>()
        .and_then(|builder| builder.kind::<Cut>())
        .and_then(|builder| builder.kind::<Fillet>())
        .expect("distinct kinds");
    let mut core = toy::ungated(builder, &watch);
    let fillets = [toy::below("r1", &["fillet"]), toy::below("r2", &["fillet"])];
    let mut snapshot = core.snapshot(slider(1));
    let mut request = core.evaluate(
        &snapshot,
        toy::demand(&fillets),
        store_budget(SLIDER_BUDGET),
    );
    let mut volume = 0;
    for w in 1..=300_i64 {
        if w > 1 {
            let next = toy::edited(&snapshot, [toy::named("w", w)]);
            let next_request =
                core.evaluate(&next, toy::demand(&fillets), store_budget(SLIDER_BUDGET));
            core.end(std::mem::replace(&mut request, next_request));
            snapshot = next;
        }
        core.run();
        core.drain();
        let events = core.take_events();
        assert_eq!(store_endings(&events), [], "at w = {w}");
        let told: Vec<_> = toy::answers(&events, request.id())
            .into_iter()
            .map(|(_, answer)| volume_of(answer))
            .collect();
        assert_eq!(told.len(), 2, "both fillets told at w = {w}");
        volume = told[0];
        assert_eq!(told[1], volume, "one shared box at each stage");
        trim_kinds::assert_kernel_holds_what_is_stored(&core, &watch, &STAGES);
        assert!(
            core.store_size() <= SLIDER_BUDGET,
            "the store stays within the budget at w = {w}"
        );
    }

    core.end(request);
    drop(snapshot);
    core.trim();
    core.drain();
    assert_eq!(watch.live_boxes(), 0, "the kernel holds nothing");
    let before = Work::of(&core, &STAGES);
    let again = core.snapshot(slider(300));
    let request = core.evaluate(&again, toy::demand(&fillets), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert_eq!(
        volume_of(toy::answer_at(&events, &request, &fillets[0])),
        volume
    );
    assert_eq!(
        STAGES.map(|kind| Work::of(&core, &STAGES).since(&before).runs_of(kind)),
        [1, 1, 1]
    );
    let mut deterministic_fillets = 0;
    let _ = core.selected_store(|result| {
        if result.kind() == Fillet::ID && result.deterministic() {
            deterministic_fillets += 1;
        }
        false
    });
    assert_eq!(
        deterministic_fillets, 1,
        "the remade fillet is claimed deterministic"
    );
}

/// Root scope "r": s, a toy solve of the problem at "problem" over t,
/// whose one constraint is k; t, s's solved part; b, a toy shape of side
/// t; m, a measure of b; and k, a cell over m and the input "offset".
fn solve_over_shapes(candidates: RangeInclusive<i64>, offset: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = toy::root_scope(
        "r",
        toy::members([
            (
                "s",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["t"])],
                    [toy::sibling(&["k"])],
                ),
            ),
            ("t", toy::solved_int(toy::sibling(&["s"]), 0)),
            (
                "b",
                Declaration::new(Shape::ID).bind("side", toy::sibling(&["t"])),
            ),
            ("m", toy::measure(toy::sibling(&["b"]))),
            (
                "k",
                toy::cell_over([toy::sibling(&["m"]), toy::input("offset")]),
            ),
        ]),
    )
    .to_vec();
    inputs.push(toy::named("problem", toy::ints(candidates, 1)));
    inputs.push(toy::named("offset", offset));
    inputs
}

/// What the solve over shapes' store budget allows.
const TRIALS_BUDGET: u64 = 8;

#[test]
fn results_reached_only_from_trials_are_trimmed_first_and_released() {
    let watch = Watch::default();
    let builder = toy::with_solve()
        .kind::<Shape>()
        .and_then(|builder| builder.kind::<Measure>())
        .expect("distinct kinds");
    let mut core = toy::ungated(builder, &watch);
    let (t, m) = (toy::below("r", &["t"]), toy::below("r", &["m"]));
    let snapshot = core.snapshot(solve_over_shapes(1..=12, -300));
    let request = core.evaluate(
        &snapshot,
        toy::demand([&t, &m]),
        store_budget(TRIALS_BUDGET),
    );
    core.run();
    core.drain();
    let events = core.take_events();

    assert_eq!(store_endings(&events), []);
    assert_eq!(
        toy::told_i64(&events, &request, &[t, m.clone()]),
        [7, 343],
        "7 is the first side whose volume reaches 300"
    );
    assert!(
        watch.sides_in_order().len() >= 7,
        "each trial made its box: {:?}",
        watch.sides_in_order()
    );
    trim_kinds::assert_kernel_holds_what_is_stored(&core, &watch, &[Shape::ID]);
    assert!(
        core.store_size() <= TRIALS_BUDGET,
        "the trials' shapes and measures, reached only from trials, were trimmed"
    );
    core.end(request);
    let runs = Work::of(&core, &[Shape::ID, Measure::ID]);
    let again = core.evaluate(&snapshot, toy::demand([&m]), Budget::unlimited());
    core.run();
    assert_eq!(toy::told_i64(&core.take_events(), &again, &[m]), [343]);
    assert_eq!(
        Work::of(&core, &[Shape::ID, Measure::ID])
            .since(&runs)
            .runs(),
        0,
        "the told volume and its box stay while the snapshot's index points at them"
    );
}

/// Root scope "r": s, a toy solve of the problem at "problem" over t,
/// whose one constraint is k; t, s's solved part; and k, a cell over t and
/// the input "offset". Its candidates are 1 to 8, and with offset -7 the
/// trials at 1 to 6 fail and the one at 7 holds.
fn solve_over_cells() -> Vec<(InputKey, Input)> {
    let mut inputs = toy::root_scope(
        "r",
        toy::members([
            (
                "s",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["t"])],
                    [toy::sibling(&["k"])],
                ),
            ),
            ("t", toy::solved_int(toy::sibling(&["s"]), 0)),
            (
                "k",
                toy::cell_over([toy::sibling(&["t"]), toy::input("offset")]),
            ),
        ]),
    )
    .to_vec();
    inputs.push(toy::named("problem", toy::ints(1..=8, 1)));
    inputs.push(toy::named("offset", -7_i64));
    inputs
}

/// How many cell bodies a request for a root cell over the constants
/// `terms` runs on a new snapshot: none where the store holds the result
/// of a cell that read those values, whatever it was declared over.
fn cell_runs_to_find(core: &mut Core, terms: &[i64]) -> u64 {
    let probe = toy::cell_over(terms.iter().map(|term| toy::constant(*term)));
    let runs = core.counters().body_runs(Cell::ID);
    filed_and_let_go(core, vec![toy::root("probe", probe)], &[toy::at("probe")]);
    core.counters().body_runs(Cell::ID) - runs
}

/// The values of the old cells, each filed outside any view by a snapshot
/// dropped before the solve.
const OLD: [i64; 5] = [1000, 1001, 1002, 1003, 1004];

/// A core whose store holds the old cells, unkept.
fn with_old_cells() -> Core {
    let mut core = toy::with_solve().build();
    let (inputs, paths) = cells(OLD.len(), OLD[0]);
    assert_eq!(filed_and_let_go(&mut core, inputs, &paths), OLD);
    core
}

#[test]
fn a_store_budget_trims_results_reached_only_from_trials_before_older_ones_reached_outside_views() {
    let mut core = with_old_cells();
    let t = toy::below("r", &["t"]);
    let budget = core.store_size() + 5;
    let snapshot = core.snapshot(solve_over_cells());
    let request = core.evaluate(&snapshot, toy::demand([&t]), store_budget(budget));
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();
    assert_eq!(store_endings(&events), []);
    assert_eq!(toy::told_i64(&events, &request, &[t]), [7]);
    let trimmed = core.counters().results_trimmed();
    assert!(
        (1..7).contains(&trimmed),
        "fewer results trimmed than the seven trials filed: {trimmed}"
    );
    core.end(request);

    for old in OLD {
        assert_eq!(
            cell_runs_to_find(&mut core, &[old]),
            0,
            "the old cell {old} stays"
        );
    }
    assert_eq!(
        cell_runs_to_find(&mut core, &[1, -7]),
        1,
        "the first trial's constraint, reached only from its trial, went"
    );
}

#[test]
fn a_trial_result_found_outside_views_is_trimmed_as_one_reached_there() {
    let mut core = with_old_cells();
    let (t, k) = (toy::below("r", &["t"]), toy::below("r", &["k"]));
    assert_eq!(
        filed_and_let_go(&mut core, solve_over_cells(), &[t, k]),
        [7, 0],
        "k at 7, which the accepted trial computed, is found outside the view"
    );
    let bytes = core.store_size();
    let trimmed = core.counters().results_trimmed();
    let snapshot = core.snapshot([]);
    let nothing: [&Path; 0] = [];
    let request = core.evaluate(&snapshot, toy::demand(nothing), store_budget(bytes - 7));
    core.end(request);
    assert_eq!(store_endings(&core.take_events()), []);
    assert_eq!(
        core.counters().results_trimmed() - trimmed,
        7,
        "the six constraints reached only from trials, then the result reached outside views \
         longest ago"
    );

    assert_eq!(
        cell_runs_to_find(&mut core, &[7, -7]),
        0,
        "k at 7, found outside the view since, is not trimmed as one reached only from trials"
    );
    let old_runs: u64 = OLD
        .map(|old| cell_runs_to_find(&mut core, &[old]))
        .iter()
        .sum();
    assert_eq!(old_runs, 1, "the one old cell reached longest ago went");
}

/// A request on a new, empty snapshot with a store budget `bytes` below
/// what the store holds, opened and at once ended: the trim its opening
/// makes, and no more.
fn trim_by(core: &mut Core, bytes: u64) {
    let budget = core.store_size() - bytes;
    let snapshot = core.snapshot([]);
    let nothing: [&Path; 0] = [];
    let request = core.evaluate(&snapshot, toy::demand(nothing), store_budget(budget));
    core.end(request);
    core.drain();
    assert_eq!(store_endings(&core.take_events()), []);
}

/// What trimming m, the oldest result nothing holds, takes with it, in
/// trim_kinds' model of f made from m and g measuring f, answered on a
/// snapshot the host dropped: the boxes the kernel holds after a drain,
/// the stored results of f's kind and g's, and the body runs of m's kind,
/// f's and g's when g is then demanded again. The test holds the inputs,
/// so the root scope's value, which is theirs, is kept.
fn trimming_m(m: Declaration, m_kind: KindId) -> (usize, [u64; 2], [u64; 3]) {
    let watch = Watch::default();
    let mut core = toy::ungated(trim_kinds::with_shapes_from(), &watch);
    let inputs = trim_kinds::made_from(m);
    let g = [toy::member("g")];
    assert_eq!(filed_and_let_go(&mut core, inputs.clone(), &g), [512]);
    let trimmed = core.counters().results_trimmed();
    trim_by(&mut core, 1);
    assert!(core.counters().results_trimmed() > trimmed);
    let left = (
        watch.live_boxes(),
        [ShapeFrom::ID, Measure::ID].map(|kind| trim_kinds::stored(&core, &[kind])),
    );
    let kinds = [m_kind, ShapeFrom::ID, Measure::ID];
    let before = Work::of(&core, &kinds);
    assert_eq!(filed_and_let_go(&mut core, inputs, &g), [512]);
    let runs = Work::of(&core, &kinds).since(&before);
    (left.0, left.1, kinds.map(|kind| runs.runs_of(kind)))
}

#[test]
fn trimming_a_result_whose_content_carries_a_nonce_trims_every_result_whose_key_holds_it() {
    assert_eq!(
        trimming_m(toy::nondet_shape("side"), toy::NondetShape::ID),
        (0, [0, 0], [1, 1, 1]),
        "f's key holds m's nonce, and g's holds f's content, made of f's key: no lookup can \
         find either again, so both go with m, and their boxes are released"
    );
    assert_eq!(
        trimming_m(toy::shape("side"), Shape::ID),
        (1, [1, 1], [1, 0, 0]),
        "m claimed deterministic has the same content when remade, so f and g stay and are found"
    );
}

/// Reads the i64 at "target": handed last time's value, it returns that
/// value again; otherwise it answers the target. Its value is not hashed
/// by value, and it never claims it deterministic, as a warm start whose
/// result may differ from run to run.
struct OpaqueWarm;

impl Kind for OpaqueWarm {
    type Out = i64;
    const ID: KindId = KindId("budget.opaque_warm");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let target = match toy::read_int(cx, "target").await {
            Ok(Some(target)) => target,
            Ok(None) => return Produced::NotDeterministic(Outcome::Absent),
            Err(failure) => return Produced::NotDeterministic(Outcome::Failure(failure)),
        };
        match cx.previous::<i64, ()>() {
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) => Produced::NotDeterministic(Outcome::Value(last)),
            _ => Produced::NotDeterministic(Outcome::of(target)),
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_content_returned_again_at_a_second_key_cascades_nothing_while_that_key_holds_it() {
    let mut core = toy::with_scope()
        .kind::<OpaqueWarm>()
        .expect("distinct kinds")
        .build();
    let mut inputs = vec![toy::named("target", 1_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            (
                "p",
                Declaration::new(OpaqueWarm::ID).bind("target", toy::input("target")),
            ),
            ("r", toy::cell_over([toy::sibling(&["p"])])),
        ]),
    ));
    let r = [toy::member("r")];
    assert_eq!(filed_and_let_go(&mut core, inputs.clone(), &r), [1]);
    let filler = vec![toy::root("filler", toy::cell_over([toy::constant(5)]))];
    assert_eq!(
        filed_and_let_go(&mut core, filler, &[toy::at("filler")]),
        [5]
    );
    let moved = toy::with_changed(&inputs, &[toy::named("target", 2_i64)]);
    let runs = core.counters().body_runs(Cell::ID);
    assert_eq!(
        filed_and_let_go(&mut core, moved, &r),
        [1],
        "p returns its last value again, with its content, so r is found"
    );
    assert_eq!(core.counters().body_runs(Cell::ID), runs);
    assert_eq!(trim_kinds::stored(&core, &[OpaqueWarm::ID, Cell::ID]), 4);

    let trimmed = core.counters().results_trimmed();
    trim_by(&mut core, 1);
    assert_eq!(
        (
            core.counters().results_trimmed() - trimmed,
            trim_kinds::stored(&core, &[Cell::ID])
        ),
        (2, 1),
        "the first p goes, freeing nothing while the second p holds its value, then the filler, \
         reached after it: the second p still holds the content r's key read, so r stays"
    );
    trim_by(&mut core, 1);
    assert_eq!(
        (
            core.counters().results_trimmed() - trimmed,
            trim_kinds::stored(&core, &[OpaqueWarm::ID, Cell::ID])
        ),
        (4, 0),
        "with the second p goes the last holder of that content, and r with it"
    );
}

/// A solid of the edge kernel: its edges, by number, in the order the
/// kernel built them.
#[derive(Debug)]
struct Solid(Vec<u32>);

impl Release<EdgeKernel> for Solid {
    fn release(self, _kernel: &mut EdgeKernel) {}
}

/// By how many places the edge kernel turns the edges of the solids it
/// builds in its non-deterministic mode. It stands for what differs from
/// run to run of such a kernel, as the order its threads finish in: the
/// test sets it, and no section writes it, so no build changes a later
/// one's answer (contract O16).
#[derive(Clone, Default)]
struct Rotation(Arc<AtomicU32>);

impl Rotation {
    fn set(&self, places: u32) {
        self.0.store(places, Ordering::SeqCst);
    }

    fn places(&self) -> u32 {
        self.0.load(Ordering::SeqCst)
    }
}

/// A resource whose solids each carry the edges 0, 1 and 2: turned by
/// `rotation` in its non-deterministic mode, as a mesher's output order may
/// differ from run to run, and never turned in its deterministic one.
struct EdgeKernel {
    rotation: Rotation,
}

/// What an edge solid kind answers: the solid, held in the edge kernel.
#[derive(Debug)]
struct Part(Held<EdgeKernel, Solid>);

/// Builds a solid on the edge kernel once it has read the i64 at "side",
/// claiming it deterministic as `DETERMINISTIC` says; its value is not
/// hashed by value.
struct EdgeSolid<const DETERMINISTIC: bool>;

impl<const DETERMINISTIC: bool> Kind for EdgeSolid<DETERMINISTIC> {
    type Out = Part;
    const ID: KindId = if DETERMINISTIC {
        KindId("budget.edge_solid")
    } else {
        KindId("budget.edge_solid.nondeterministic")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Part> {
        let _ = toy::read_int(cx, "side").await;
        let solid = cx
            .exclusive(|kernel: &mut EdgeKernel, section| {
                let turn = if DETERMINISTIC {
                    0
                } else {
                    kernel.rotation.places()
                };
                section.hold(Solid((0..3).map(|edge| (edge + turn) % 3).collect()))
            })
            .await;
        let part = Outcome::of(Part(solid));
        if DETERMINISTIC {
            Produced::Deterministic(part)
        } else {
            Produced::NotDeterministic(part)
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Answers the part it reads at "part", passed along as it is: the value
/// it read, not hashed by value.
struct Pass;

impl Kind for Pass {
    type Out = Part;
    const ID: KindId = KindId("budget.pass");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Part> {
        Produced::Deterministic(cx.read::<Part>(&Ref::binding("part")).await)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the part at "part" and, in a section on the edge kernel, names
/// its first edge.
struct FirstEdge;

impl Kind for FirstEdge {
    type Out = i64;
    const ID: KindId = KindId("budget.first_edge");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let part = match cx.read::<Part>(&Ref::binding("part")).await {
            Outcome::Value(part) => part,
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
        };
        let edge = cx
            .exclusive(move |_: &mut EdgeKernel, _| i64::from(part.0.0[0]))
            .await;
        Produced::Deterministic(Outcome::of(edge))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A core with the two edge solid kinds, `Pass` and `FirstEdge`, and the
/// edge kernel, which turns edges by `rotation`.
fn edge_core(rotation: &Rotation) -> Core {
    let mut core = toy::with_scope()
        .kind::<EdgeSolid<true>>()
        .and_then(|builder| builder.kind::<EdgeSolid<false>>())
        .and_then(|builder| builder.kind::<Pass>())
        .and_then(|builder| builder.kind::<FirstEdge>())
        .expect("distinct kinds")
        .build();
    let rotation = rotation.clone();
    core.add_resource(move || {
        (
            EdgeKernel { rotation },
            OutsideEngine::new("test.edge_kernel", "1"),
        )
    });
    core
}

/// The members k, an edge solid of `k_kind` whose side is the input
/// `side`; b, passing k along; and e, the first edge of b.
fn first_edge_of(k_kind: KindId, side: &str) -> toy::Members {
    toy::members([
        ("k", Declaration::new(k_kind).bind("side", toy::input(side))),
        (
            "b",
            Declaration::new(Pass::ID).bind("part", toy::sibling(&["k"])),
        ),
        (
            "e",
            Declaration::new(FirstEdge::ID).bind("part", toy::sibling(&["b"])),
        ),
    ])
}

/// The edge each request named and how many times the first-edge kind
/// ran, in a root scope "root" of `first_edge_of` an edge solid of
/// `k_kind`. The first request answers e on a snapshot then dropped; then
/// a request whose store budget makes k leave the store opens and ends, on
/// a snapshot after an unrelated edit; then e is answered there again. The
/// edge kernel turns edges by one place before the first request and by two
/// before the last. The test holds the inputs, so the root scope's value,
/// which is theirs, is kept.
fn named_edges(k_kind: KindId) -> ([i64; 2], u64) {
    let rotation = Rotation::default();
    let mut core = edge_core(&rotation);
    let mut inputs = vec![toy::named("side", 1_i64), toy::named("unrelated", 1_i64)];
    inputs.extend(toy::root_scope("root", first_edge_of(k_kind, "side")));
    let e = [toy::member("e")];
    rotation.set(1);
    let [first] = filed_and_let_go(&mut core, inputs.clone(), &e)[..] else {
        panic!("one edge named");
    };
    trim_by(&mut core, 1);
    let runs = core.counters().body_runs(FirstEdge::ID);
    let edited = toy::with_changed(&inputs, &[toy::named("unrelated", 2_i64)]);
    rotation.set(2);
    let [again] = filed_and_let_go(&mut core, edited, &e)[..] else {
        panic!("one edge named");
    };
    (
        [first, again],
        core.counters().body_runs(FirstEdge::ID) - runs,
    )
}

#[test]
fn looking_inside_a_passed_opaque_value_is_a_recorded_read() {
    assert_eq!(
        named_edges(EdgeSolid::<false>::ID),
        ([1, 2], 1),
        "k is remade with its edges in another order, so e runs again and names the new k's \
         first edge"
    );
    assert_eq!(
        named_edges(EdgeSolid::<true>::ID),
        ([0, 0], 0),
        "k remade claimed deterministic has the same content, so e is found, naming the edge \
         it named"
    );
}

/// Contract O16: what one build leaves in the edge kernel changes no later
/// build's answer. Two edge solids not claimed deterministic, of different
/// sides, asked in one order and then, on a fresh core, in the other,
/// answer alike: each names the edge the rotation the test sets puts first.
#[test]
fn an_edge_solid_answers_the_same_whatever_was_built_before_it() {
    let mut inputs = Vec::new();
    for (root, side, value) in [("p", "p side", 1_i64), ("q", "q side", 2)] {
        inputs.push(toy::named(side, value));
        inputs.extend(toy::root_scope(
            root,
            first_edge_of(EdgeSolid::<false>::ID, side),
        ));
    }
    let rotation = Rotation::default();
    rotation.set(1);
    let mut session = OnePerRequest::new(edge_core(&rotation), [inputs.clone()]);
    let answered = ["p", "q"].map(|root| {
        let at = At::new(0, toy::below(root, &["e"]));
        let seen = toy::got(session.ask(&at).expect("an answer"));
        Answered { at, seen }
    });
    assert_eq!(
        answered.each_ref().map(|told| told.seen.clone()),
        [Got::Int(1), Got::Int(1)]
    );
    let mut fresh = OnePerRequest::new(edge_core(&rotation), [inputs]);
    let found = order_check(&answered, |at| fresh.ask(at).map(toy::got));
    assert_eq!(found, Ok(2));
}
