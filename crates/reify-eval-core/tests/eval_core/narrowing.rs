//! Narrowed demand across an edit (contract 4.4, task #12070): a new
//! snapshot's first request demands less than the live requests on the
//! snapshot it was edited from, so that it keeps only part of what they
//! kept. What it keeps is confirmed, and answered again where something it
//! read is not as it was, as a fresh core answers it.

use reify_eval_core::{
    Binding, Budget, Core, Declaration, Event, Input, InputKey, Kind, Path, Ref, Request, Snapshot,
};

use crate::narrowing_host::{
    Cost, Declarer, Host, builder, fresh, no_disagreement, r, readers_of_one_input, two_totals,
};
use crate::toy::{self, Got, Part, got};

/// Root's member e, a `Declarer` over the input "u", and the scope i its
/// run declares: a toy solve owning x, trying 0 to 10, solved in x, whose
/// one constraint is k = x + r - 10, r being the cell over i's binding
/// "c", which names e/c (inherited_view_openers.rs's
/// `under_a_run_declared_child`, i declared by e's run). The solve's
/// trials rest on r, and through it on the children e's run declared,
/// which they read back beside e itself: e's run declared the way down to
/// the solve, so neither read keeps e.
fn under_a_declaring_run(u: i64) -> Vec<(InputKey, Input)> {
    let e = Declaration::new(Declarer::ID).bind("u", toy::input("u"));
    let [members, root] = toy::root_scope("root", toy::members([("e", e)]));
    let i_members = toy::members([
        (
            "solve",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["x"])],
                [toy::sibling(&["k"])],
            ),
        ),
        ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
        ("r", toy::cell_over([Binding::Passed(Ref::binding("c"))])),
        (
            "k",
            toy::cell_over([
                toy::sibling(&["x"]),
                toy::sibling(&["r"]),
                toy::constant(-10),
            ]),
        ),
    ]);
    let candidates = (0..=10).map(|value| vec![Part::Int(value)]);
    vec![
        members,
        root,
        toy::named("i.members", i_members),
        toy::named("u", u),
        toy::named("problem", toy::problem(candidates, 1)),
    ]
}

/// A view-opener that read back the children an ancestor's run declared
/// starts dirty on a snapshot whose first request does not keep that
/// ancestor, and is answered again as a fresh core answers it after an
/// edit to what the ancestor read. S1 demands e, the solve and x, and
/// stays live; S2, u from 2 to 3, demands the solve and x alone, so that e
/// is let go. x is the first value with x + 2u >= 10: 6 on S1 and 4 on S2,
/// so a solve told its old answer would give 6. The solve's body runs on
/// S2, and no answer disagrees with the debug mode's re-derivation.
#[test]
fn a_view_opener_that_read_back_an_ancestor_s_children_is_answered_again_once_it_is_let_go() {
    let e = toy::member("e");
    let solve = toy::below("root", &["e", "i", "solve"]);
    let x = toy::below("root", &["e", "i", "x"]);
    let inputs = under_a_declaring_run(2);
    let changed = [toy::named("u", 3_i64)];
    let mut core = builder().build();
    let s1 = core.snapshot(inputs.iter().cloned());
    let (first, mut events) = toy::evaluate_to_idle(&mut core, &s1, &[&e, &solve, &x]);
    assert_eq!(
        [&solve, &x].map(|path| got(toy::answer_at(&events, &first, path))),
        [Got::solution(6), Got::Int(6)],
        "S1's answers"
    );
    let solved = core.counters().body_runs(toy::Solve::ID);
    let s2 = toy::edited(&s1, changed.iter().cloned());
    let (second, second_events) = toy::evaluate_to_idle(&mut core, &s2, &[&solve, &x]);
    let told: Vec<Got> = [&solve, &x]
        .iter()
        .map(|path| got(toy::answer_at(&second_events, &second, path)))
        .collect();
    let solved_again = core.counters().body_runs(toy::Solve::ID) - solved;
    events.extend(second_events);
    core.end(second);
    core.end(first);
    let disagreed: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Disagreed { .. }))
        .collect();
    assert!(disagreed.is_empty(), "{disagreed:?}");
    let s2_inputs = toy::with_changed(&inputs, &changed);
    assert_eq!(
        told,
        fresh(&s2_inputs, &[&solve, &x]),
        "S2's answers are a fresh core's"
    );
    assert_eq!(told, [Got::solution(4), Got::Int(4)], "S2's answers");
    assert!(
        solved_again > 0,
        "the solve is answered again on S2, not told its old answer"
    );
}

/// The sizes the sequences of a remembered result run at.
const SIZES: [u64; 3] = [10, 100, 1000];

/// A and B.
fn both() -> Vec<Path> {
    vec![r("A"), r("B")]
}

/// The costs of the siblings `sequence` demands, in turn, on a host of
/// `n` readers a side, where `write` names the place in the sequence
/// before which S is written to (`Host::write_to_source`).
fn siblings(n: u64, sequence: &[Vec<Path>], write: Option<usize>) -> Vec<Cost> {
    let mut host = Host::new(n);
    let costs = sequence
        .iter()
        .enumerate()
        .map(|(at, paths)| {
            if write == Some(at) {
                host.write_to_source();
            }
            host.sibling(paths)
        })
        .collect();
    let Host { mut core, live, .. } = host;
    core.end(live);
    costs
}

/// A race at each size: it touched index entries, more at a larger size.
fn raced(costs: &[Cost], what: &str) {
    assert!(
        costs.windows(2).all(|two| two[0].touched < two[1].touched) && costs[0].touched > 0,
        "{what} races, touching more entries at a larger size: {costs:?} at {SIZES:?}"
    );
}

/// A remembered result taken at each size: it touched no index entry, and
/// its bookkeeping steps are the same at every size.
fn remembered(costs: &[Cost], what: &str) {
    assert!(
        costs.iter().all(|cost| cost.touched == 0)
            && costs
                .windows(2)
                .all(|two| two[0].bookkeeping == two[1].bookkeeping),
        "{what} takes the remembered result: no index entry touched and the same \
         bookkeeping at every size: {costs:?} at {SIZES:?}"
    );
}

/// The costs of the sibling at `at` in `sequence`, at each size.
fn at_each_size(sequence: &[Vec<Path>], write: Option<usize>, at: &[usize]) -> Vec<Vec<Cost>> {
    let runs: Vec<Vec<Cost>> = SIZES
        .iter()
        .map(|n| siblings(*n, sequence, write))
        .collect();
    at.iter()
        .map(|at| runs.iter().map(|costs| costs[*at]).collect())
        .collect()
}

/// (1) Siblings demanding A, both, both, A: the first races and its result
/// is remembered on S; the two covering requests take S's kept set whole
/// and leave the remembered result as it is; the last takes it, touching
/// no index entry for its take-over, and taking only the bookkeeping steps
/// of the remembered list of entries left unconfirmed, none here.
#[test]
fn a_narrower_demand_returning_after_full_requests_takes_the_remembered_result() {
    let sequence = [vec![r("A")], both(), both(), vec![r("A")]];
    let [first, last] = &at_each_size(&sequence, None, &[0, 3])[..] else {
        unreachable!()
    };
    raced(first, "the first A");
    remembered(last, "the last A");
}

/// (2) Siblings demanding A, then, after a write to S that leaves its kept
/// set as it was, both and A: the last races, at the first A's cost.
#[test]
fn a_narrower_demand_returning_after_a_write_to_the_source_races_again() {
    let sequence = [vec![r("A")], both(), vec![r("A")]];
    let [first, last] = &at_each_size(&sequence, Some(1), &[0, 2])[..] else {
        unreachable!()
    };
    raced(first, "the first A");
    assert_eq!(
        first, last,
        "the last A races at the first A's cost, at {SIZES:?}"
    );
}

/// (3) Siblings demanding A, both, B, both, A: B races and its result
/// replaces A's; the last A races again, at the first A's cost.
#[test]
fn another_narrower_demand_replaces_the_remembered_result() {
    let sequence = [vec![r("A")], both(), vec![r("B")], both(), vec![r("A")]];
    let [first, b, last] = &at_each_size(&sequence, None, &[0, 2, 4])[..] else {
        unreachable!()
    };
    raced(first, "the first A");
    raced(b, "B");
    assert_eq!(
        first, last,
        "the last A races at the first A's cost, at {SIZES:?}"
    );
}

/// (5) A source that changes between two ticks with the same narrowed
/// demand: a request on S for C is left live between them, so that the
/// second tick lets C go too, and races.
#[test]
fn a_source_that_changed_between_two_ticks_is_raced_for_again() {
    for n in SIZES {
        let mut host = Host::new(n);
        let first = host.sibling(&[r("A")]);
        let c = r("C");
        let (request, events) = toy::evaluate_to_rest(&mut host.core, &host.source, &[&c]);
        no_disagreement(&events);
        let second = host.sibling(&[r("A")]);
        assert!(
            first.touched > 0 && second.touched > first.touched,
            "the second tick races, letting C go too: {first:?}, {second:?} at {n}"
        );
        host.core.end(request);
    }
}

/// (4) The sequence of (1) from a source whose own walk has not ended: S
/// is itself an edit of a snapshot, x0's input changed, and its first
/// request for A and B is opened and not run, so that its walk has every
/// changed entry still to check. Each sibling's request is opened and
/// ended at once, so that no turn takes S's walk on, but the last, which
/// is run to rest. The last takes the remembered result, its take-over
/// touching no index entry, and answers as a fresh core does: S's
/// unfinished walk comes across to it.
#[test]
fn a_narrower_demand_from_a_source_whose_walk_goes_on_takes_the_remembered_result() {
    for n in SIZES {
        let inputs = two_totals(n);
        let mut core = builder().build();
        let first = core.snapshot(inputs.iter().cloned());
        let (live, events) = toy::evaluate_to_rest(&mut core, &first, &[&r("A"), &r("B")]);
        no_disagreement(&events);
        let changed = [toy::named("x.in0", 100_i64)];
        let source = toy::edited(&first, changed.iter().cloned());
        let refs = [&r("A"), &r("B")];
        let on_source = core.evaluate(&source, toy::demand(refs), Budget::unlimited());
        let source_inputs = toy::with_changed(&inputs, &changed);
        let mut touched = Vec::new();
        for (at, paths) in [vec![r("A")], both(), both(), vec![r("A")]]
            .iter()
            .enumerate()
        {
            let edit = [toy::named("unused", i64::try_from(at).expect("small") + 1)];
            let sibling = toy::edited(&source, edit.iter().cloned());
            let before = core.counters().index_entries_touched();
            let request = core.evaluate(&sibling, toy::demand(paths), Budget::unlimited());
            touched.push(core.counters().index_entries_touched() - before);
            if at < 3 {
                core.end(request);
                continue;
            }
            core.run();
            let events = core.take_events();
            no_disagreement(&events);
            let refs: Vec<&Path> = paths.iter().collect();
            let told: Vec<Got> = refs
                .iter()
                .map(|path| got(toy::answer_at(&events, &request, path)))
                .collect();
            let inputs = toy::with_changed(&source_inputs, &edit);
            assert_eq!(told, fresh(&inputs, &refs), "the last A's answers at {n}");
            core.end(request);
        }
        assert!(
            touched[0] > 0 && touched[3] == 0,
            "the first A races and the last takes the remembered result: {touched:?} at {n}"
        );
        core.end(on_source);
        core.end(live);
    }
}

/// How far S's own walk has gone when a sibling of it opens a first
/// request.
#[derive(Clone, Copy, Debug)]
enum SourceWalk {
    /// S's request is opened and not run: its walk has every reader
    /// dirty still to check.
    Unfinished,
    /// S's request is run to rest: its walk has ended.
    Ended,
}

/// What the first request on a sibling of S costs as it opens, demanding
/// the last reader alone. S0 is `readers_of_one_input(n)`, with a live
/// request for every reader run to rest; S is S0 with "g" changed, so that
/// its walk starts with every reader dirty; S's own request for every
/// reader is opened, and is run to rest first where `walk` is `Ended`.
/// Where `remembered`, a first sibling with the same demand is opened and
/// ended before any turn, so that the sibling measured takes the result it
/// left remembered on S; otherwise the sibling measured races, and its
/// collecting loop wins. The request measured is then run to rest, and is
/// told the last reader's answer as a fresh core tells it.
fn narrowed_from(n: u64, walk: SourceWalk, remembered: bool) -> Cost {
    let inputs = readers_of_one_input(n);
    let mut core = builder().build();
    let first = core.snapshot(inputs.iter().cloned());
    let readers: Vec<Path> = (0..n).map(|i| r(&format!("w{i}"))).collect();
    let refs: Vec<&Path> = readers.iter().collect();
    let (live, events) = toy::evaluate_to_rest(&mut core, &first, &refs);
    no_disagreement(&events);
    let changed = [toy::named("g", 31_i64)];
    let source = toy::edited(&first, changed.iter().cloned());
    let on_source = match walk {
        SourceWalk::Unfinished => core.evaluate(
            &source,
            toy::demand(refs.iter().copied()),
            Budget::unlimited(),
        ),
        SourceWalk::Ended => {
            let (request, events) = toy::evaluate_to_rest(&mut core, &source, &refs);
            no_disagreement(&events);
            request
        }
    };
    let last = r(&format!("w{}", n - 1));
    if remembered {
        let earlier = toy::edited(&source, [toy::named("unused", 1_i64)]);
        let request = core.evaluate(&earlier, toy::demand([&last]), Budget::unlimited());
        core.end(request);
    }
    let edit = [toy::named("unused", 2_i64)];
    let sibling = toy::edited(&source, edit.iter().cloned());
    let before = Cost::of(&core);
    let request = core.evaluate(&sibling, toy::demand([&last]), Budget::unlimited());
    let cost = Cost::of(&core).since(before);
    core.run();
    let events = core.take_events();
    no_disagreement(&events);
    let told = vec![got(toy::answer_at(&events, &request, &last))];
    let sibling_inputs = toy::with_changed(&toy::with_changed(&inputs, &changed), &edit);
    assert_eq!(
        told,
        fresh(&sibling_inputs, &[&last]),
        "the sibling's answer at {n}, from a source whose walk is {walk:?}"
    );
    core.end(request);
    core.end(on_source);
    core.end(live);
    cost
}

/// At a size N, what the first request of `narrowed_from` costs from a
/// source whose walk has not ended, then from one whose walk has.
type Measured = (u64, Cost, Cost);

/// A first request on a sibling of a source whose own walk has not ended
/// counts a bookkeeping step for each entry that walk had still to check,
/// as its own walk takes them over, though it keeps none of them but the
/// one reader it demands (contract 2.4, bookkeeping steps). Measured beside
/// the same request from a source whose walk has ended, at each size, in
/// both ways a first request can take its kept set here: by racing, its
/// collecting loop winning, so that the entries it touches do not grow with
/// the size; and by taking a remembered result, touching none.
#[test]
fn a_first_request_counts_each_entry_its_source_s_unfinished_walk_had_still_to_check() {
    let cases: Vec<(&str, Vec<Measured>)> = [false, true]
        .into_iter()
        .map(|remembered| {
            let case = match remembered {
                true => "taking a remembered result",
                false => "racing, the collecting loop winning",
            };
            let figures = SIZES
                .iter()
                .map(|&n| {
                    let unfinished = narrowed_from(n, SourceWalk::Unfinished, remembered);
                    let ended = narrowed_from(n, SourceWalk::Ended, remembered);
                    (n, unfinished, ended)
                })
                .collect();
            (case, figures)
        })
        .collect();
    for (remembered, (case, figures)) in [false, true].into_iter().zip(&cases) {
        for walk in [SourceWalk::Unfinished, SourceWalk::Ended] {
            let touched: Vec<u64> = figures
                .iter()
                .map(|(_, unfinished, ended)| match walk {
                    SourceWalk::Unfinished => unfinished.touched,
                    SourceWalk::Ended => ended.touched,
                })
                .collect();
            let reached = match remembered {
                true => touched.iter().all(|touched| *touched == 0),
                false => touched[0] > 0 && touched.windows(2).all(|two| two[0] == two[1]),
            };
            assert!(
                reached,
                "{case}, from a source whose walk is {walk:?}: the entries touched at \
                 {SIZES:?}: {touched:?}"
            );
        }
    }
    for (case, figures) in &cases {
        for (n, unfinished, ended) in figures {
            let beyond = i128::from(unfinished.bookkeeping) - i128::from(ended.bookkeeping);
            assert!(
                beyond >= i128::from(*n),
                "{case}: a first request from a source whose walk had {n} entries still to \
                 check counts a bookkeeping step for each, beyond the same request from a \
                 source whose walk has ended ({beyond} beyond); (N, unfinished, ended) in \
                 each case: {cases:?}"
            );
        }
    }
}

/// A core whose one remembered result no longer holds for its source and
/// is the last holder of two old values. S0, two totals over three
/// readers a side, y_i's inputs set to 1000 + i so that no result of the
/// B side shares a key, and so an allocation, with one of the A side (the
/// store keys a cell by the contents it reads), has a live request for A
/// and B; S, S0 with x0's input
/// changed, opens one too, and before any turn takes S's walk on, a child
/// of S demanding A alone races and its result is remembered on S, its
/// kept entries among them x0 and A as S inherited them, not yet
/// confirmed. S's walk then answers x0 and A again with new values, so the
/// remembered result no longer holds; S0's request and the child's end
/// and both are let go, so that nothing live but that result holds the
/// old x0 and A. Gives the core, S and S's request.
fn with_a_stale_remembered_result() -> (Core, Snapshot, Request) {
    let apart = (0..3_i64).map(|i| toy::named(&format!("y.in{i}"), 1000 + i));
    let inputs = toy::with_changed(&two_totals(3), &apart.collect::<Vec<_>>());
    let mut core = builder().build();
    let first = core.snapshot(inputs.iter().cloned());
    let (live, events) = toy::evaluate_to_rest(&mut core, &first, &[&r("A"), &r("B")]);
    no_disagreement(&events);
    let source = toy::edited(&first, [toy::named("x.in0", 100_i64)]);
    let on_source = core.evaluate(
        &source,
        toy::demand([&r("A"), &r("B")]),
        Budget::unlimited(),
    );
    let child = toy::edited(&source, [toy::named("unused", 1_i64)]);
    let on_child = core.evaluate(&child, toy::demand([&r("A")]), Budget::unlimited());
    core.end(live);
    drop(first);
    core.run();
    let events = core.take_events();
    no_disagreement(&events);
    assert_eq!(
        got(toy::answer_at(&events, &on_source, &r("A"))),
        Got::Int(103),
        "S's A, x0 being 100"
    );
    core.end(on_child);
    drop(child);
    core.run();
    (core, source, on_source)
}

/// A trim removes the old x0 and A, which only a remembered result that
/// no longer holds still held: a stale remembered result is never the
/// last holder a trim sees.
#[test]
fn a_trim_removes_what_only_a_remembered_result_that_no_longer_holds_held() {
    let (mut core, _source, on_source) = with_a_stale_remembered_result();
    let trimmed = core.counters().results_trimmed();
    core.trim();
    assert_eq!(
        core.counters().results_trimmed() - trimmed,
        2,
        "the old x0 and A are trimmed"
    );
    core.end(on_source);
}

/// A request on S for C, under a store budget one byte short of the
/// store's size with C's result filed, is met by trimming the old x0 and
/// A, and answered: a stale remembered result is never the last holder a
/// store budget sees.
#[test]
fn a_store_budget_is_met_by_trimming_what_only_a_stale_remembered_result_held() {
    let (mut core, source, on_source) = with_a_stale_remembered_result();
    let budget = core.store_size() + 1 - 2;
    let c = r("C");
    let within = Budget::unlimited().with_store_memory(budget);
    let request = core.evaluate(&source, toy::demand([&c]), within);
    core.run();
    let events = core.take_events();
    let ended: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Ended { .. }))
        .collect();
    assert!(ended.is_empty(), "C's request is not ended: {ended:?}");
    assert_eq!(got(toy::answer_at(&events, &request, &c)), Got::Int(9999));
    assert!(
        core.store_size() <= budget,
        "the store is within the budget"
    );
    core.end(request);
    core.end(on_source);
}

/// How a tick's last request ends in the guards of the one-step end.
#[derive(Debug, Clone, Copy)]
enum Ending {
    /// The host ends it.
    ByTheHost,
    /// A store budget it cannot meet ends it, once another request files.
    ByItsStoreBudget,
}

/// A tick T of two totals over ten readers a side, its walk ended, its
/// one request ended as `ending` says while the host still holds T: a new
/// request on T for A is told A's answer as soon as it opens, running no
/// body and looking nothing up; and a snapshot edited from T, x0's input
/// changed, with that request live, inherits from T and answers as a
/// fresh core does.
fn after_a_finished_tick_ends(ending: Ending) {
    let mut host = Host::new(10);
    let tick = toy::edited(&host.source, [toy::named("unused", 1_i64)]);
    let a = r("A");
    let budget = match ending {
        Ending::ByTheHost => Budget::unlimited(),
        Ending::ByItsStoreBudget => Budget::unlimited().with_store_memory(host.core.store_size()),
    };
    let on_tick = host.core.evaluate(&tick, toy::demand([&a]), budget);
    host.core.run();
    let events = host.core.take_events();
    assert_eq!(got(toy::answer_at(&events, &on_tick, &a)), Got::Int(45));
    match ending {
        Ending::ByTheHost => host.core.end(on_tick),
        Ending::ByItsStoreBudget => {
            let (request, events) = toy::evaluate_to_rest(&mut host.core, &host.source, &[&r("C")]);
            let ended = events.iter().any(
                |event| matches!(event, Event::Ended { request, .. } if *request == on_tick.id()),
            );
            assert!(
                ended,
                "the tick's request is ended by its store budget: {events:?}"
            );
            host.core.end(request);
            host.core.end(on_tick);
        }
    }
    let counters = host.core.counters();
    let (runs, lookups) = (counters.body_runs(toy::Cell::ID), counters.store_lookups());
    let again = host
        .core
        .evaluate(&tick, toy::demand([&a]), Budget::unlimited());
    let events = host.core.take_events();
    assert_eq!(
        got(toy::answer_at(&events, &again, &a)),
        Got::Int(45),
        "{ending:?}"
    );
    let counters = host.core.counters();
    assert_eq!(
        (counters.body_runs(toy::Cell::ID), counters.store_lookups()),
        (runs, lookups),
        "{ending:?}: told at once, no body run and nothing looked up"
    );
    let changed = [toy::named("x.in0", 50_i64)];
    let next = toy::edited(&tick, changed.iter().cloned());
    let (on_next, events) = toy::evaluate_to_rest(&mut host.core, &next, &[&a]);
    no_disagreement(&events);
    let inputs = toy::with_changed(
        &toy::with_changed(&host.inputs, &[toy::named("unused", 1_i64)]),
        &changed,
    );
    assert_eq!(
        vec![got(toy::answer_at(&events, &on_next, &a))],
        fresh(&inputs, &[&a]),
        "{ending:?}: an edit of T answers as a fresh core does"
    );
    host.core.end(on_next);
    host.core.end(again);
}

/// (1) A finished tick's last request, ended by the host.
#[test]
fn a_finished_tick_whose_last_request_the_host_ends_still_answers_and_is_inherited_from() {
    after_a_finished_tick_ends(Ending::ByTheHost);
}

/// (3) A finished tick's last request, ended by its store budget.
#[test]
fn a_finished_tick_whose_last_request_its_budget_ends_still_answers_and_is_inherited_from() {
    after_a_finished_tick_ends(Ending::ByItsStoreBudget);
}

/// (2) A request that ends in mid-walk lets go entry by entry, as before:
/// x reads the input "i", and y and z each read x; a request on S demands
/// y and z and stays live. S' is S with "i" changed; a request on S' for
/// y and z opens and ends before any work. The host still holds S', and
/// opens a request on it for y, then widens it to y and z: z is told its
/// new value, as a fresh core tells it.
#[test]
fn a_request_ended_in_mid_walk_then_widened_tells_the_new_value() {
    let members = toy::members([
        ("x", toy::cell(&["i"])),
        ("y", toy::cell_over([toy::sibling(&["x"])])),
        (
            "z",
            toy::cell_over([toy::sibling(&["x"]), toy::constant(1)]),
        ),
    ]);
    let mut inputs = vec![toy::named("i", 1_i64)];
    inputs.extend(toy::root_scope("top", members));
    let (y, z) = (toy::below("top", &["y"]), toy::below("top", &["z"]));
    let mut core = builder().build();
    let s = core.snapshot(inputs.iter().cloned());
    let (live, events) = toy::evaluate_to_rest(&mut core, &s, &[&y, &z]);
    no_disagreement(&events);
    let changed = [toy::named("i", 7_i64)];
    let edited = toy::edited(&s, changed.iter().cloned());
    let opened = core.evaluate(&edited, toy::demand([&y, &z]), Budget::unlimited());
    core.end(opened);
    let request = core.evaluate(&edited, toy::demand([&y]), Budget::unlimited());
    core.replace_demand(&request, toy::demand([&y, &z]));
    core.run();
    let events = core.take_events();
    no_disagreement(&events);
    let told = [&y, &z].map(|path| got(toy::answer_at(&events, &request, path)));
    let inputs = toy::with_changed(&inputs, &changed);
    assert_eq!(
        told.to_vec(),
        fresh(&inputs, &[&y, &z]),
        "z is told its new value"
    );
    core.end(request);
    core.end(live);
}
