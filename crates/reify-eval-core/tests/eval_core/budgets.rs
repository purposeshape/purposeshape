//! The paths budget a host gives with a request (contract 7.6, 9). It
//! counts the places the core starts to work out while the request waits
//! for them, each charged to every live request that does; an answer the
//! core holds already is free, so what a budget covers depends on what the
//! core holds. The request that would go over its budget is ended with one
//! error, while work another live request waits on goes on and nothing is
//! stored for the end.

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Event, Failure, Hash128, Input, InputKey, Kind, KindId,
    Outcome, Path, Previous, Produced, Ref, Request, RequestError, Snapshot, Turn,
};

use crate::logged::{Logging, Runs, start_log};
use crate::t_model::{self, Fold, Positive};
use crate::ticking::{Ticking, lasting};
use crate::toy::{
    self, BoxShape, Cell, Contented, Filed, Got, Guard, Problem, Scope, Shape, Solution, Watch,
    Work,
};
use crate::warm;

/// The tree model's inputs with root T, d = `d`, live.
fn tree(d: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("d", d),
        toy::named("live", true),
        toy::root("root", t_model::t(toy::input("d"), toy::input("live"))),
    ];
    inputs.extend(t_model::tree());
    inputs
}

fn root_sum() -> Path {
    toy::below("root", &["sum"])
}

/// `request` was ended by its paths budget `budget`, with one error and no
/// answer.
fn assert_ended_by_budget(events: &[Event], request: &Request, budget: u64) {
    assert_eq!(
        toy::endings(events, request.id()),
        [RequestError::PathsBudgetExhausted { budget }]
    );
    let answers = toy::answers(events, request.id());
    assert!(answers.is_empty(), "{answers:?}");
}

/// `request` was not ended and was told the final value `value` at `at`.
fn assert_answered(events: &[Event], request: &Request, at: &Path, value: i64) {
    let ended = toy::endings(events, request.id());
    assert!(ended.is_empty(), "{ended:?}");
    let answer = toy::answer_at(events, request, at).downcast::<i64>();
    assert_eq!(answer, Answer::Final(Outcome::of(value)));
}

#[test]
fn shared_exponential_tree_ends_by_paths_budget_not_node_budget() {
    let mut core = t_model::with_t_kinds().build();
    let snapshot = core.snapshot(tree(40));

    let (first, events) =
        toy::evaluate_within(&mut core, &snapshot, &[&root_sum()], Budget::paths(10_000));
    assert_ended_by_budget(&events, &first, 10_000);
    assert_eq!(core.counters().paths_resolved(), 10_000);
    assert_eq!(
        core.counters().body_runs(Fold::ID),
        13,
        "the leftmost descent is made by lookups following the request each fold above \
         has in flight (contract 10), so no fold runs on the way down; folds then run \
         bottom up, one per level, as the lookup there misses, each reading its right \
         sum, which is found by content through a subtree twice as large as the last; \
         the paths run out after the 13 deepest levels"
    );
    for kind in [Cell::ID, Guard::ID, Positive::ID] {
        let runs = core.counters().body_runs(kind);
        assert!(runs <= 41, "{kind:?} ran {runs} times");
    }

    let (second, events) =
        toy::evaluate_within(&mut core, &snapshot, &[&root_sum()], Budget::paths(20_000));
    assert_ended_by_budget(&events, &second, 20_000);
    assert_eq!(core.counters().paths_resolved(), 30_000);

    let mut seeded = t_model::with_t_kinds()
        .on_store(core.selected_store(|_| true))
        .build();
    let on_seeded = seeded.snapshot(tree(40));
    let (third, events) = toy::evaluate_within(
        &mut seeded,
        &on_seeded,
        &[&root_sum()],
        Budget::paths(10_000),
    );
    assert_ended_by_budget(&events, &third, 10_000);

    let small = core.snapshot(tree(8));
    let ran = [Fold::ID, Positive::ID, Cell::ID].map(|kind| core.counters().body_runs(kind));
    let (fourth, events) =
        toy::evaluate_within(&mut core, &small, &[&root_sum()], Budget::unlimited());
    assert_answered(&events, &fourth, &root_sum(), 256);
    assert_eq!(
        [Fold::ID, Positive::ID, Cell::ID].map(|kind| core.counters().body_runs(kind)),
        ran,
        "the descent stored correct values"
    );
}

/// The sum of the T `left` levels down the root's leftmost descent.
fn sum_down(left: usize) -> Path {
    let steps = [vec!["left"; left], vec!["sum"]].concat();
    toy::below("root", &steps)
}

/// The catalogue's case, the root at d = 20 (contract 7.6). Request A needs
/// more paths than its budget, 10,000, allows. Request B, live with it and
/// unbounded, demands the sum of the T at d = 4 on A's own descent: at
/// d = 20 the root's own sum is over some 2^21 Ts, more than a test can
/// resolve, so B shares A's work where B can finish it.
///
/// A leaves nothing wrong behind: every fold it finished is found by a
/// later request, for the sum at the first level A did not finish, which
/// runs one fold where a cold core runs one for each level.
#[test]
fn budget_exhaustion_is_one_request_error_and_stores_nothing() {
    let kinds = [Fold::ID, Positive::ID, Cell::ID, Guard::ID];
    let mut core = t_model::with_t_kinds().build();
    let snapshot = core.snapshot(tree(20));
    let low = sum_down(16);
    let a = core.evaluate(&snapshot, toy::demand([&root_sum()]), Budget::paths(10_000));
    let b = core.evaluate(&snapshot, toy::demand([&low]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);

    let events = core.take_events();
    assert_ended_by_budget(&events, &a, 10_000);
    assert_answered(&events, &b, &low, 16);

    let filed = Filed::in_store(&core).of(Fold::ID);
    let unfinished = i64::try_from(filed).expect("a fold for each level finished, from d = 0");
    let next = sum_down(usize::try_from(20 - unfinished).expect("the root is unfinished"));
    let ran = Work::of(&core, &kinds);
    let afresh = core.snapshot(tree(20));
    let (c, events) = toy::evaluate_within(&mut core, &afresh, &[&next], Budget::unlimited());
    assert_answered(&events, &c, &next, 1 << unfinished);
    let ran = Work::of(&core, &kinds).since(&ran);

    let mut cold = t_model::with_t_kinds().build();
    let alone = cold.snapshot(tree(20));
    let (d, events) = toy::evaluate_within(&mut cold, &alone, &[&next], Budget::unlimited());
    assert_answered(&events, &d, &next, 1 << unfinished);
    let ran_cold = Work::of(&cold, &kinds);
    assert_eq!(ran_cold.runs_of(Fold::ID), filed + 1);
    assert_eq!(ran.runs_of(Fold::ID), 1, "{filed} folds spared: {ran:?}");
    for kind in kinds {
        let (ran, cold) = (ran.runs_of(kind), ran_cold.runs_of(kind));
        assert!(ran <= cold, "{kind:?} ran {ran} times, {cold} times cold");
    }
}

/// The code of the limited solve's failure when no candidate it may try
/// holds.
const OUT_OF_ITERATIONS: &str = "out of iterations";

/// A toy solve with an iteration budget of its own, a setting it reads:
/// the i64 at "limit", how many of the problem's candidates, in the
/// problem's order, it may answer with. It reads the problem at "problem"
/// and tries each as the toy solve does (`toy::holds`), and answers the
/// first that holds, or else its own failure `OUT_OF_ITERATIONS`. Last
/// time's solution only orders the trials: it is tried first where it is
/// among the candidates allowed, so where it starts never decides whether
/// it succeeds (contract 7.6). Its result is claimed deterministic only
/// where `previous` gave nothing.
struct LimitedSolve;

impl Kind for LimitedSolve {
    type Out = Solution;
    const ID: KindId = KindId("budgets.solve.limited");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        let limit = match toy::read_int(cx, "limit").await {
            Ok(Some(limit)) => usize::try_from(limit).unwrap_or(0),
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let given = cx.previous::<Solution, ()>();
        let warm = given.is_some();
        let last = match given {
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) => Some(last),
            _ => None,
        };
        let mut allowed: Vec<_> = problem.candidates.iter().take(limit).collect();
        allowed.sort_by_key(|candidate| last.as_ref().is_none_or(|last| last.0 != **candidate));
        let mut found = None;
        for candidate in allowed {
            if toy::holds(cx, candidate, problem.constraints).await {
                found = Some(Solution(candidate.clone()));
                break;
            }
        }
        let outcome = found.map_or_else(|| Outcome::Failure(out_of_iterations()), Outcome::of);
        match warm {
            true => Produced::NotDeterministic(outcome),
            false => Produced::Deterministic(outcome),
        }
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn out_of_iterations() -> Failure {
    Failure::OfKind {
        kind: LimitedSolve::ID,
        code: OUT_OF_ITERATIONS,
    }
}

/// The root scopes "first" and "second", alike: a limited solve of one
/// unknown x, tried at 1, 2, 3, over the constraint c = x + offset + v,
/// where v is the volume of a shape of side `side`, made on the toy
/// kernel. Its limit is the input "limit".
fn limited_solves(limit: i64, offset: i64, side: i64) -> Vec<(InputKey, Input)> {
    let solve = toy::solve_shaped(
        LimitedSolve::ID,
        toy::input("problem"),
        [toy::sibling(&["x"])],
        [toy::sibling(&["c"])],
    );
    let members = toy::members([
        ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
        ("box", toy::shape("side")),
        ("v", toy::measure(toy::sibling(&["box"]))),
        (
            "c",
            toy::cell_over([
                toy::sibling(&["x"]),
                toy::input("offset"),
                toy::sibling(&["v"]),
            ]),
        ),
        ("solve", solve.bind("limit", toy::input("limit"))),
    ]);
    vec![
        toy::root("first", toy::scope("members")),
        toy::root("second", toy::scope("members")),
        toy::named("members", members),
        toy::named("problem", toy::ints([1, 2, 3], 1)),
        toy::named("limit", limit),
        toy::named("offset", offset),
        toy::named("side", side),
    ]
}

/// A solver's own budget is part of its problem, so running out of it is a
/// result like any other, the same wherever the solver starts, and stored;
/// a request's budget is none of the solver's business, and its end stores
/// nothing (contract 7.6, 9).
///
/// 3 alone holds, the third candidate. "first" answers it within a limit
/// of 3 and is kept live; on the edit to a limit of 2 it starts from that 3
/// and may not answer with it, and "second", cold, finds its failure in the
/// store. Then a request is ended by its time budget while its solve waits
/// for a section.
#[test]
fn solver_budget_exhaustion_is_stored_and_request_budget_exhaustion_is_not() {
    let watch = Watch::default();
    let builder = toy::with_every_kind()
        .kind::<LimitedSolve>()
        .expect("the limited solve's id is its own");
    let (mut core, keeper) = toy::gated(builder, &watch);
    let (first, second) = (
        toy::below("first", &["solve"]),
        toy::below("second", &["solve"]),
    );
    let runs = |core: &Core| core.counters().body_runs(LimitedSolve::ID);
    let filed = |core: &Core| Filed::in_store(core).of(LimitedSolve::ID);
    let answer = |core: &mut Core, snapshot: &Snapshot, at: &Path| {
        let request = core.evaluate(snapshot, toy::demand([at]), Budget::unlimited());
        let mut turn = core.turn();
        while turn != Turn::Idle {
            keeper.open();
            turn = core.wait();
        }
        let events = core.take_events();
        (toy::got(toy::the_answer(&events, &request, at)), request)
    };

    let generous = core.snapshot(limited_solves(3, -4, 1));
    let (told, _live) = answer(&mut core, &generous, &first);
    assert_eq!(told, Got::solution(3));

    let tight = toy::edited(&generous, [toy::named("limit", 2_i64)]);
    let before = (runs(&core), filed(&core));
    let (from_last, _live) = answer(&mut core, &tight, &first);
    assert_eq!(from_last, Got::Failed(out_of_iterations()));
    assert_eq!((runs(&core), filed(&core)), (before.0 + 1, before.1 + 1));
    assert_eq!(
        warm::not_deterministic(&core, LimitedSolve::ID),
        1,
        "the solve on the edit was given last time's 3"
    );
    let (cold, _live) = answer(&mut core, &tight, &second);
    assert_eq!(cold, from_last);
    assert_eq!(runs(&core), before.0 + 1, "found, with no body run");

    let wider = toy::edited(
        &tight,
        [toy::named("limit", 3_i64), toy::named("side", 2_i64)],
    );
    let wider = toy::edited(&wider, [toy::named("offset", -10_i64)]);
    let before = (runs(&core), filed(&core));
    let clock = Ticking::frozen();
    let short = core.evaluate(&wider, toy::demand([&first]), clock.budget(20));
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    assert_eq!(runs(&core), before.0 + 1, "the solve waits for the box");
    clock.advance(21);
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    let budget = lasting(20);
    let events = core.take_events();
    assert_eq!(
        toy::endings(&events, short.id()),
        [RequestError::TimeBudgetExhausted { budget }]
    );
    assert!(toy::answers(&events, short.id()).is_empty(), "{events:?}");
    keeper.open();
    core.drain();
    assert_eq!(filed(&core), before.1, "nothing stored for the end");

    let (ample, _live) = answer(&mut core, &wider, &first);
    assert_eq!(ample, Got::solution(2), "2 - 10 + 8 = 0 holds");
    assert_eq!(runs(&core), before.0 + 2, "the body runs again");
}

/// A root cell over two inputs, and a root scope R whose member c is a cell
/// over the same inputs.
fn cells() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("a", 2_i64),
        toy::named("b", 3_i64),
        toy::root("total", toy::cell(&["a", "b"])),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("c", toy::cell(&["a", "b"]))]),
    ));
    inputs
}

#[test]
fn a_demand_that_needs_n_paths_answers_within_n_and_ends_within_one_fewer() {
    for (at, needed) in [(toy::at("total"), 1), (toy::below("R", &["c"]), 2)] {
        let mut core = toy::with_scope().build();
        let snapshot = core.snapshot(cells());
        let (within, events) =
            toy::evaluate_within(&mut core, &snapshot, &[&at], Budget::paths(needed));
        assert_answered(&events, &within, &at, 5);
        assert_eq!(core.counters().paths_resolved(), needed);

        let mut core = toy::with_scope().build();
        let snapshot = core.snapshot(cells());
        let (short, events) =
            toy::evaluate_within(&mut core, &snapshot, &[&at], Budget::paths(needed - 1));
        assert_ended_by_budget(&events, &short, needed - 1);
        assert_eq!(core.counters().paths_resolved(), needed - 1);
    }
}

#[test]
fn a_path_already_answered_in_the_snapshot_is_answered_within_no_budget() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(cells());
    let c = toy::below("R", &["c"]);
    let (first, events) = toy::evaluate_within(&mut core, &snapshot, &[&c], Budget::unlimited());
    assert_answered(&events, &first, &c, 5);

    let (again, events) = toy::evaluate_within(&mut core, &snapshot, &[&c], Budget::paths(0));
    assert_answered(&events, &again, &c, 5);
    assert_eq!(core.counters().paths_resolved(), 2);
}

/// What a paths budget counts, as Leo ruled on 2026-12-14 (esc-10575-3,
/// R1): the places the core starts to work out while the request waits for
/// them. R/c is answered for a request with no budget and held, so a second
/// request is told it within a budget of 0; and of one that demands the
/// root cell too, only that cell is counted.
#[test]
fn a_paths_budget_counts_only_the_places_worked_out_while_the_request_waits() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(cells());
    let (c, total) = (toy::below("R", &["c"]), toy::at("total"));
    let (first, events) = toy::evaluate_within(&mut core, &snapshot, &[&c], Budget::unlimited());
    assert_answered(&events, &first, &c, 5);
    assert_eq!(core.counters().paths_resolved(), 2, "R and R/c");

    let (held, events) = toy::evaluate_within(&mut core, &snapshot, &[&c], Budget::paths(0));
    assert_answered(&events, &held, &c, 5);
    assert_eq!(core.counters().paths_resolved(), 2, "nothing worked out");

    let (short, events) =
        toy::evaluate_within(&mut core, &snapshot, &[&c, &total], Budget::paths(0));
    assert_eq!(
        toy::endings(&events, short.id()),
        [RequestError::PathsBudgetExhausted { budget: 0 }]
    );
    let (within, events) =
        toy::evaluate_within(&mut core, &snapshot, &[&c, &total], Budget::paths(1));
    assert_answered(&events, &within, &c, 5);
    assert_answered(&events, &within, &total, 5);
    assert_eq!(core.counters().paths_resolved(), 3, "the root cell alone");
}

/// The same rule between two requests live together. `Core::evaluate`
/// works out R for the first, so when the second is opened, for R/c too,
/// only R/c is left, where a fresh core needs both.
#[test]
fn a_place_worked_out_before_a_live_request_waited_for_it_costs_that_request_nothing() {
    let c = toy::below("R", &["c"]);
    for (budget, answered) in [(1, true), (0, false)] {
        let mut core = toy::with_scope().build();
        let snapshot = core.snapshot(cells());
        let earlier = core.evaluate(&snapshot, toy::demand([&c]), Budget::unlimited());
        assert_eq!(core.counters().paths_resolved(), 1, "R, and not R/c");
        let later = core.evaluate(&snapshot, toy::demand([&c]), Budget::paths(budget));
        assert_eq!(core.turn(), Turn::Idle);

        let events = core.take_events();
        assert_answered(&events, &earlier, &c, 5);
        match answered {
            true => assert_answered(&events, &later, &c, 5),
            false => assert_ended_by_budget(&events, &later, budget),
        }
        assert_eq!(core.counters().paths_resolved(), 2, "R and R/c, once each");
    }
}

/// Two bounded requests for R/c, opened one after the other before a turn:
/// the first waits for R and for R/c, the second, R being worked out by
/// then, for R/c alone. Each is charged for R/c, whatever the other is.
#[test]
fn each_live_request_waiting_on_a_place_is_charged_for_it() {
    let c = toy::below("R", &["c"]);
    let each_covered = [(2, true), (1, false)];
    let left_covered = [(1, true), (0, false)];
    for (first, first_covered) in each_covered {
        for (second, second_covered) in left_covered {
            let mut core = toy::with_scope().build();
            let snapshot = core.snapshot(cells());
            let requests = [first, second].map(|budget| {
                let demand = toy::demand([&c]);
                let request = core.evaluate(&snapshot, demand, Budget::paths(budget));
                (request, budget)
            });
            assert_eq!(core.turn(), Turn::Idle);

            let events = core.take_events();
            let covered = [first_covered, second_covered];
            for ((request, budget), covered) in requests.iter().zip(covered) {
                match covered {
                    true => assert_answered(&events, request, &c, 5),
                    false => assert_ended_by_budget(&events, request, *budget),
                }
            }
            let c_worked_out = u64::from(first_covered || second_covered);
            assert_eq!(core.counters().paths_resolved(), 1 + c_worked_out);
        }
    }
}

#[test]
fn a_budget_end_stops_no_work_another_live_request_on_the_snapshot_waits_on() {
    let mut core = t_model::with_t_kinds().build();
    let snapshot = core.snapshot(tree(3));
    let bounded = core.evaluate(&snapshot, toy::demand([&root_sum()]), Budget::paths(5));
    let unbounded = core.evaluate(&snapshot, toy::demand([&root_sum()]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);

    let events = core.take_events();
    assert_ended_by_budget(&events, &bounded, 5);
    assert_answered(&events, &unbounded, &root_sum(), 8);
}

#[test]
fn a_budget_end_stops_no_request_on_another_snapshot() {
    let mut core = t_model::with_t_kinds().build();
    let (narrow, wide) = (core.snapshot(tree(3)), core.snapshot(tree(4)));
    let bounded = core.evaluate(&narrow, toy::demand([&root_sum()]), Budget::paths(5));
    let unbounded = core.evaluate(&wide, toy::demand([&root_sum()]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);

    let events = core.take_events();
    assert_ended_by_budget(&events, &bounded, 5);
    assert_answered(&events, &unbounded, &root_sum(), 16);
}

#[test]
fn ending_a_request_its_budget_ended_does_nothing() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(cells());
    let c = toy::below("R", &["c"]);
    let (short, events) = toy::evaluate_within(&mut core, &snapshot, &[&c], Budget::paths(1));
    assert_ended_by_budget(&events, &short, 1);

    core.end(short);
    assert_eq!(core.turn(), Turn::Idle);
    let events = core.take_events();
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(core.counters().paths_resolved(), 1);
}

/// The tree model's inputs with d = 4, beside a root cell "total" over the
/// inputs a and b.
fn tree_beside_total() -> Vec<(InputKey, Input)> {
    let mut inputs = tree(4);
    inputs.extend([
        toy::named("a", 2_i64),
        toy::named("b", 3_i64),
        toy::root("total", toy::cell(&["a", "b"])),
    ]);
    inputs
}

#[test]
fn a_request_is_not_charged_for_paths_only_another_live_request_needs() {
    let mut core = t_model::with_t_kinds().build();
    let snapshot = core.snapshot(tree_beside_total());
    let total = toy::at("total");
    let narrow = core.evaluate(&snapshot, toy::demand([&total]), Budget::paths(1));
    let wide = core.evaluate(&snapshot, toy::demand([&root_sum()]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);

    let events = core.take_events();
    assert_answered(&events, &narrow, &total, 5);
    assert_answered(&events, &wide, &root_sum(), 16);
}

/// Root scope R with c0 = a + one and c1 = c0 + one to c5 = c4 + one,
/// a = 1, beside the root cell "total" over the input b, which nothing in
/// R reads.
fn chain_of_six() -> Vec<(InputKey, Input)> {
    let names = ["c0", "c1", "c2", "c3", "c4", "c5"];
    let mut members = vec![("c0", toy::cell(&["a", "one"]))];
    members.extend(names.windows(2).map(|pair| {
        let next = toy::cell_over([toy::sibling(&[pair[0]]), toy::input("one")]);
        (pair[1], next)
    }));
    let mut inputs = vec![
        toy::named("a", 1_i64),
        toy::named("one", 1_i64),
        toy::named("b", 3_i64),
        toy::root("total", toy::cell(&["b"])),
    ];
    inputs.extend(toy::root_scope("R", toy::members(members)));
    inputs
}

fn c5() -> Path {
    toy::below("R", &["c5"])
}

/// A request within a budget, run to idle: what it was told, and how many
/// paths were resolved from its opening on.
struct Within {
    request: Request,
    events: Vec<Event>,
    resolved: u64,
}

impl Within {
    fn is_answered(&self) -> bool {
        toy::endings(&self.events, self.request.id()).is_empty()
    }
}

/// `at` asked on a snapshot of `inputs` and answered, and then, that
/// request still live, on the snapshot edited by `change` within `budget`.
fn after_an_edit(
    builder: Builder,
    inputs: &[(InputKey, Input)],
    change: &[(InputKey, Input)],
    at: &Path,
    budget: Budget,
) -> Within {
    let mut core = toy::ungated(builder, &Watch::default());
    let first = core.snapshot(inputs.to_vec());
    let _live = core.evaluate(&first, toy::demand([at]), Budget::unlimited());
    core.run();
    core.take_events();
    let edited = toy::edited(&first, change.to_vec());
    let before = core.counters().paths_resolved();
    let request = core.evaluate(&edited, toy::demand([at]), budget);
    core.run();
    Within {
        events: core.take_events(),
        resolved: core.counters().paths_resolved() - before,
        request,
    }
}

/// How many paths a fresh core resolves answering `at` on a snapshot of
/// `inputs`: the least budget within which it answers.
fn needed_afresh(builder: fn() -> Builder, inputs: &[(InputKey, Input)], at: &Path) -> u64 {
    let ask = |budget| {
        let mut core = toy::ungated(builder(), &Watch::default());
        let snapshot = core.snapshot(inputs.to_vec());
        let request = core.evaluate(&snapshot, toy::demand([at]), budget);
        core.run();
        let ended = toy::endings(&core.take_events(), request.id());
        (ended.is_empty(), core.counters().paths_resolved())
    };
    let (answered, needed) = ask(Budget::unlimited());
    assert!(answered && ask(Budget::paths(needed)).0);
    assert!(!ask(Budget::paths(needed - 1)).0);
    needed
}

/// After an edit, on the tree with root/sum answered at d = 3 and its
/// request left live. Work a demanded path waits on is charged through that
/// wait; a path the confirmation works out while no demanded path waits on
/// it, a cheap part, is charged to nobody (contract 7.6, Leo's ruling of
/// 2026-12-15; that it holds of these models too he ruled on 2026-12-29,
/// esc-10575-6, question 2). So at d = 10 a budget of 5 ends the request
/// once 67 paths are resolved, where a fresh core resolves 5; and at d = 6 a
/// budget of 1 answers it, 429 resolved.
#[test]
fn a_paths_budget_after_an_edit_of_the_tree_counts_no_cheap_part() {
    let grown_to = |d: i64, budget| {
        let change = [toy::named("d", d)];
        let builder = t_model::with_t_kinds();
        after_an_edit(
            builder,
            &tree(3),
            &change,
            &root_sum(),
            Budget::paths(budget),
        )
    };
    let ended = grown_to(10, 5);
    assert_ended_by_budget(&ended.events, &ended.request, 5);
    assert_eq!(ended.resolved, 67);

    let answered = grown_to(6, 1);
    assert_answered(&answered.events, &answered.request, &root_sum(), 64);
    assert_eq!(answered.resolved, 429);
}

/// The same over a chain, c5 answered and a edited: c0 to c4 are worked out
/// as cheap parts, and c5 alone while the request waits for it.
#[test]
fn a_paths_budget_after_an_edit_of_a_chain_counts_only_its_demanded_end() {
    let edited = |budget| {
        let change = [toy::named("a", 10_i64)];
        let budget = Budget::paths(budget);
        after_an_edit(toy::with_scope(), &chain_of_six(), &change, &c5(), budget)
    };
    let answered = edited(1);
    assert_answered(&answered.events, &answered.request, &c5(), 16);
    assert_eq!(answered.resolved, 6);
    let ended = edited(0);
    assert_ended_by_budget(&ended.events, &ended.request, 0);
}

/// "A budget that covers the most the demand can need never ends the
/// request" (contract 7.6): after an edit too, where the confirmation does
/// work a fresh evaluation would not, a request needs no more than a fresh
/// core does.
#[test]
fn a_budget_that_covers_a_fresh_evaluation_never_ends_a_request_after_an_edit() {
    let r = toy::below("R", &["r"]);
    let shape = || crate::cheap_look::branch_over_a_shape(3);
    let shapes: fn() -> Builder = toy::with_every_kind;
    let leaving = crate::cheap_look::leaving_the_shape();
    let staying = vec![toy::named("side", 3_i64)];
    let models = [
        (
            "chain",
            toy::with_scope as fn() -> Builder,
            (chain_of_six(), vec![toy::named("a", 10_i64)], c5()),
            (1, 7),
        ),
        (
            "tree",
            t_model::with_t_kinds,
            (tree(3), vec![toy::named("d", 6_i64)], root_sum()),
            (1, 444),
        ),
        ("branch left", shapes, (shape(), leaving, r.clone()), (2, 5)),
        ("branch kept", shapes, (shape(), staying, r), (6, 9)),
    ];
    for (name, builder, (inputs, change, at), pinned) in models {
        let answers = |budget: &u64| {
            let budget = Budget::paths(*budget);
            after_an_edit(builder(), &inputs, &change, &at, budget).is_answered()
        };
        let afresh = needed_afresh(builder, &toy::with_changed(&inputs, &change), &at);
        let after = (0..=afresh).find(answers);
        assert_eq!(after.map(|least| (least, afresh)), Some(pinned), "{name}");
        assert!(answers(&afresh), "{name}: the budget that covers it");
    }
}

/// c5 and the root cell are asked for on the edit of a, which "total" does
/// not read. A second request is opened before the core takes a turn, for
/// "total" alone, within no paths: the confirmation finds it as it was, and
/// none of the work done for c5 is charged to it.
#[test]
fn a_request_beside_a_confirmation_is_charged_for_no_work_its_answers_do_not_read() {
    let total = toy::at("total");
    let both = [&c5(), &total];
    let mut core = toy::with_scope().build();
    let first = core.snapshot(chain_of_six());
    let (_live, _) = toy::evaluate_within(&mut core, &first, &both, Budget::unlimited());
    let edited = toy::edited(&first, [toy::named("a", 10_i64)]);
    let resolved = core.counters().paths_resolved();
    let wide = core.evaluate(&edited, toy::demand(both), Budget::unlimited());
    let narrow = core.evaluate(&edited, toy::demand([&total]), Budget::paths(0));
    assert_eq!(core.turn(), Turn::Idle);

    let events = core.take_events();
    assert_answered(&events, &narrow, &total, 3);
    assert_answered(&events, &wide, &total, 3);
    assert_answered(&events, &wide, &c5(), 16);
    assert_eq!(core.counters().paths_resolved() - resolved, 6);
}

/// Root scope R whose cells a = b + one and b = a + one wait on each other.
fn ring() -> Vec<(InputKey, Input)> {
    let over = |other: &str| toy::cell_over([toy::sibling(&[other]), toy::input("one")]);
    let mut inputs = vec![toy::named("one", 1_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("a", over("b")), ("b", over("a"))]),
    ));
    inputs
}

#[test]
fn a_budget_that_ends_on_a_path_a_ring_answer_released_leaves_the_ring_answered() {
    let mut core = toy::with_scope().build();
    let snapshot = core.snapshot(ring());
    let (a, b, below_a) = (
        toy::below("R", &["a"]),
        toy::below("R", &["b"]),
        toy::below("R", &["a", "x"]),
    );

    let (short, events) = toy::evaluate_within(&mut core, &snapshot, &[&below_a], Budget::paths(3));
    assert_ended_by_budget(&events, &short, 3);
    assert_eq!(
        core.counters().paths_resolved(),
        3,
        "R, R/a and R/b; R/a/x is released only by R/a's answer, \"cycle\""
    );
    assert_eq!(core.counters().body_runs(Cell::ID), 2);

    let answers = toy::answers_to(&mut core, &snapshot, &[&a, &b, &below_a]);
    let cycle = Answer::Final(Outcome::Failure(Failure::Cycle));
    let answers: Vec<_> = answers.into_iter().map(Answer::downcast::<i64>).collect();
    assert_eq!(answers, [cycle.clone(), cycle.clone(), cycle]);
    assert_eq!(core.counters().paths_resolved(), 4, "R/a/x alone");
    assert_eq!(core.counters().body_runs(Cell::ID), 2);
}

#[test]
fn a_request_its_budget_ends_while_its_body_s_section_runs_leaves_the_kernel_holding_nothing() {
    let watch = Watch::default();
    let builder = toy::with_toys().kind::<Scope>().expect("distinct kinds");
    let (mut core, keeper) = toy::gated(builder, &watch);
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("one", 1_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("box", toy::shape("side")),
            ("c", toy::cell_over([toy::sibling(&["d"])])),
            ("d", toy::cell_over([toy::sibling(&["e"])])),
            ("e", toy::cell(&["one"])),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let (shape, c) = (toy::below("R", &["box"]), toy::below("R", &["c"]));

    let request = core.evaluate(&snapshot, toy::demand([&shape, &c]), Budget::paths(4));
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.entered();
    assert_ended_by_budget(&core.take_events(), &request, 4);

    keeper.open();
    core.drain();
    assert!(watch.saw_cancelled());
    assert_eq!(watch.live_boxes(), 0);
    let events = core.take_events();
    assert!(events.is_empty(), "{events:?}");
}

/// A host's four calls on `toy::two_shapes_of_one_side` (side = 1), and
/// what they left: a request for [s2] on snapshot 1, run to rest; a
/// request for [s1, s2] on snapshot 2, snapshot 1 edited by side := 2,
/// under a paths budget of `budget`; and one turn. Snapshot 2 inherits,
/// and its confirmation finds both shapes changed.
struct Resized {
    core: Core,
    watch: Watch,
    /// Held throughout, as a host holds what it may come back to.
    _first: Snapshot,
    second: Snapshot,
    earlier: Request,
    later: Request,
    /// What was told in the turn.
    events: Vec<Event>,
    /// The work of the turn, counting shape bodies.
    work: Work,
    /// The shape bodies polled and neither completed nor dropped after it.
    shapes_alive: u64,
}

fn resized_under_a_paths_budget(budget: u64) -> Resized {
    start_log();
    let watch = Watch::default();
    let mut core = toy::ungated(toy::with_every_kind_as::<Logging>(), &watch);
    let first = core.snapshot(toy::two_shapes_of_one_side());
    let (s1, s2) = (toy::below("R", &["s1"]), toy::below("R", &["s2"]));
    let earlier = core.evaluate(&first, toy::demand([&s2]), Budget::unlimited());
    core.run();
    core.take_events();
    let second = toy::edited(&first, [toy::named("side", 2_i64)]);
    let before = Work::of(&core, &[Shape::ID]);
    let later = core.evaluate(&second, toy::demand([&s1, &s2]), Budget::paths(budget));
    core.turn();
    Resized {
        events: core.take_events(),
        work: Work::of(&core, &[Shape::ID]).since(&before),
        shapes_alive: Runs::logged().of(Shape::ID).alive(),
        core,
        watch,
        _first: first,
        second,
        earlier,
        later,
    }
}

/// The volume told to `request` at R/`name`.
fn volume_at(events: &[Event], request: &Request, name: &str) -> i64 {
    let at = toy::below("R", &[name]);
    match toy::answer_at(events, request, &at).downcast::<BoxShape>() {
        Answer::Final(Outcome::Value(shape)) => shape.volume,
        other => panic!("a final shape at R/{name}, not {other:?}"),
    }
}

/// A paths budget that ends a snapshot's last request while that
/// snapshot's confirmation works: the charge for s2's path ends the
/// request, its walk is paused, and nothing more is done for the snapshot
/// (contract 4.1: "Nothing is evaluated that is not demanded or read by
/// something demanded"; section 10: "Work for a snapshot nobody wants any
/// more is dropped"). In the turn s1's path is charged and resolved, its
/// lookup misses at two keys and its body starts its section, which makes
/// the box of side 2; the charge for s2's path ends the request, and s1's
/// body is dropped. s2's path is not then worked out: it is not counted
/// as resolved, and no lookup and no body is made for it.
/// Since #11941 `Executor::unwanted` rests on the turn test of the rule
/// "One cheap look", which leaves out the entry of a paused walk.
#[test]
fn a_paths_budget_that_ends_the_last_request_while_its_snapshot_is_confirmed_leaves_nothing_done_after_the_end()
 {
    let mut resized = resized_under_a_paths_budget(1);
    let work = &resized.work;
    assert_ended_by_budget(&resized.events, &resized.later, 1);
    assert_eq!(
        resized.shapes_alive, 0,
        "no shape body alive that no live request waits on: {work:?}"
    );
    assert_eq!(work.sections, 1, "s1's section alone: {work:?}");
    assert_eq!(
        work.runs_of(Shape::ID),
        1,
        "s1's body, started while the request was live, and none after: {work:?}"
    );
    assert_eq!(
        (work.resolved, work.lookups),
        (1, 2),
        "(paths resolved, store lookups): s1's path and its lookup at its two keys, and \
         nothing after the charge for s2's path ends the request: {work:?}"
    );
    let after_the_turn = Work::of(&resized.core, &[Shape::ID]);
    resized.core.run();
    let run = Work::of(&resized.core, &[Shape::ID]).since(&after_the_turn);
    assert_eq!(
        (
            run.runs_of(Shape::ID),
            run.sections,
            run.resolved,
            run.lookups
        ),
        (0, 0, 0, 0),
        "(shape bodies, sections, paths resolved, store lookups) in the run to rest after \
         the turn: {run:?}"
    );
    assert_eq!(
        resized.watch.sides_in_order(),
        [1, 2],
        "the box of side 2 that s1's section made while the request was live, and no other"
    );
    assert_eq!(
        resized
            .core
            .counters()
            .sections_started_again_after_a_request_ended(),
        0,
        "no section starts after the budget's end"
    );
    resized.core.end(resized.earlier);
    resized.core.drain();
    drop((resized.core, resized._first, resized.second));
    assert_eq!(
        resized.watch.live_boxes(),
        0,
        "the kernel holds no box once the core is gone"
    );
}

/// The control: under a paths budget of 3 the request is answered, s2's
/// lookup joining s1's run, so one box of side 2 is made.
#[test]
fn a_paths_budget_that_allows_both_shapes_answers_them_with_one_box_of_side_two() {
    let mut resized = resized_under_a_paths_budget(3);
    resized.core.run();
    let events = resized.core.take_events();
    let ended = toy::endings(&events, resized.later.id());
    assert!(ended.is_empty(), "{ended:?}");
    assert_eq!(volume_at(&events, &resized.later, "s1"), 8);
    assert_eq!(volume_at(&events, &resized.later, "s2"), 8);
    assert_eq!(resized.watch.sides_in_order(), [1, 2], "one box of side 2");
    resized.core.end(resized.earlier);
    resized.core.end(resized.later);
    resized.core.drain();
}

/// After the budget's end, a request on snapshot 2 again is answered as a
/// fresh core answers it: the walk takes up its entry again, and one box
/// of side 2 is made for it. The budget's end dropped s1's run while its
/// section ran, at the key at which this box's section is asked, so the
/// counter of sections started again after a request ended reads 1: the
/// box the budget's end threw away is made again. No live request needed
/// it when it was dropped.
#[test]
fn a_request_on_a_snapshot_a_budget_left_is_answered_as_a_fresh_core_answers() {
    let mut resized = resized_under_a_paths_budget(1);
    resized.core.run();
    let made_before = resized.watch.sides_in_order().len();
    let (s1, s2) = (toy::below("R", &["s1"]), toy::below("R", &["s2"]));
    let again = resized.core.evaluate(
        &resized.second,
        toy::demand([&s1, &s2]),
        Budget::unlimited(),
    );
    resized.core.run();
    let events = resized.core.take_events();

    let mut fresh = toy::ungated(toy::with_every_kind(), &Watch::default());
    let edited = toy::edited(
        &fresh.snapshot(toy::two_shapes_of_one_side()),
        [toy::named("side", 2_i64)],
    );
    let alone = fresh.evaluate(&edited, toy::demand([&s1, &s2]), Budget::unlimited());
    fresh.run();
    let told_fresh = fresh.take_events();
    for name in ["s1", "s2"] {
        assert_eq!(
            volume_at(&events, &again, name),
            volume_at(&told_fresh, &alone, name),
            "R/{name}"
        );
    }
    assert_eq!(
        resized.watch.sides_in_order()[made_before..],
        [2],
        "one box of side 2 made for the request"
    );
    assert_eq!(
        resized
            .core
            .counters()
            .sections_started_again_after_a_request_ended(),
        1,
        "the box the budget's end threw away, made again"
    );
    fresh.end(alone);
    fresh.drain();
    resized.core.end(resized.earlier);
    resized.core.end(again);
    resized.core.drain();
}
