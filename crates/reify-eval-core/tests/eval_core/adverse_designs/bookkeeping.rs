//! Group E of the designs file, "The core's own bookkeeping": designs whose
//! cost lies in the core's own bookkeeping between bodies, which no counter
//! of main saw. Each test asserts that every answer told is a fresh core's,
//! and index entries touched where that is meaningful; the bound on
//! bookkeeping steps (`Counters::bookkeeping_steps`) was added by the leaf
//! the designs file names, the first that could show it, and each test's
//! doc comment says which: leaf β (task #11524), which added the counter,
//! for what main did before the rule; leaf γ (task #11515) for what only
//! the rule's test at a costly step exercises. Each design has a protocol of its own,
//! written in its test.
//!
//! The row "Nothing waits, N paths demanded" names group A's designs S4,
//! S7, S8, S9 and WIDTH, which nothing_costly.rs already holds: there is no
//! new test for it here, and β asserts its bound (at most a constant for
//! each demanded path) in those tests (`nothing_costly::nothing_waits`).

use std::collections::BTreeMap;
use std::sync::Arc;

use reify_eval_core::{
    Budget, Demand, Event, Hash128, Input, InputKey, Kind, Path, Request, Step, Turn,
};

use super::bench::{
    self, Design, Expect, Figure, Kinds, Point, at, chain, growth, inputs_each, int, pair, r,
    r_each, r_inputs, sib,
};
use super::kinds::{self, Changing, Element};
use crate::toy::{self, Got, Pair};

use Expect::Meets;
use Figure::{Grows, Is};

/// Every answer told to `request` at each of `paths`, in the order told,
/// rendered by `toy::got`: a path may be told more than once.
fn told_all(events: &[Event], request: &Request, paths: &[Path]) -> Vec<Vec<Got>> {
    let mut told: BTreeMap<Path, Vec<Got>> = BTreeMap::new();
    for (path, answer) in toy::answers(events, request.id()) {
        told.entry(path).or_default().push(toy::got(answer));
    }
    paths
        .iter()
        .map(|path| told.remove(path).unwrap_or_default())
        .collect()
}

/// Task #11524's shape: N nodes p_i, each reading its own input a_i, then
/// running a section on its tally, then reading the sibling o, a cell over
/// the input other; and an input nothing reads, unrelated.
fn joined_runs(n: u64) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let mut members = vec![(String::from("o"), toy::cell(&["other"]))];
    for i in 0..n {
        let p = kinds::section_then_read(toy::input(&format!("a{i}")), sib("o"));
        members.push((format!("p{i}"), p));
    }
    let mut inputs = vec![toy::named("other", 5_i64), toy::named("unrelated", 1_i64)];
    inputs.extend(inputs_each("a", n, |i| int(i) + 1));
    inputs.extend(r_inputs(members));
    (inputs, r_each("p", n))
}

/// Task #11524's sizes: the designs file's 100 / 1,000 / 10,000 lowered
/// twentyfold. Main is quadratic in time here (the drain took 0.79 s at
/// N = 250 and 208.8 s at 4,000 by that task's record): 10 / 100 / 1,000
/// took 13.0 s alone in the dev profile, so they were halved.
const TASK_11524: [Point; 3] = [at(5), at(50), at(500)];

/// Task #11524's shape at each of `points`. S1's request demands every p_i
/// and takes one turn, which leaves each p_i in its section. S2 is S1 with
/// the unrelated input edited; its request demands the same N paths, so
/// that each of its lookups joins p_i's run on S1. S1's request is ended;
/// with `let_go`, S1 is let go of; and the core is drained. Every answer
/// told to S2's request is a fresh core's. With `let_go`, S1's index is
/// released by the next turn after the drain, once no lookup of S2 waits
/// on a run on S1 (Leo's ruling of esc-10570-3): S1's own unrelated input
/// holds a token nothing else holds, as
/// `joining::a_lookup_joins_a_run_on_a_snapshot_the_host_let_go_of_whose_index_is_released_once_the_wait_ends`
/// holds one. At each point, the bookkeeping steps taken from the end of
/// S1's request through the drain.
fn joined_runs_ended(points: &[Point], let_go: bool) -> Vec<u64> {
    let measured = points.iter().map(|point| {
        let (inputs, paths) = joined_runs(point.n);
        let (mut core, _) = Kinds::BENCH.core();
        let token = Arc::new(());
        let s1 = core.snapshot(inputs.iter().cloned().map(|(key, input)| {
            match key == InputKey::named("unrelated") {
                true => (key, Input::of(Arc::clone(&token), Hash128::of_bytes(b"S1"))),
                false => (key, input),
            }
        }));
        let s1_token = Arc::downgrade(&token);
        drop(token);
        let earlier = core.evaluate(&s1, toy::demand(&paths), Budget::unlimited());
        let running = core.turn();
        assert!(
            matches!(running, Turn::SectionsRunning(_)),
            "S1's nodes stand in their sections, at {point:?}: {running:?}"
        );
        let changed = vec![toy::named("unrelated", 2_i64)];
        let s2 = toy::edited(&s1, changed.iter().cloned());
        let later = core.evaluate(&s2, toy::demand(&paths), Budget::unlimited());
        core.turn();
        let joined = "S2's lookups join S1's runs: no section starts for them";
        assert_eq!(
            core.counters().sections(),
            point.n,
            "{joined}, at {point:?}"
        );
        let before = core.counters().bookkeeping_steps();
        core.end(earlier);
        let held = match let_go {
            true => {
                drop(s1);
                None
            }
            false => Some(s1),
        };
        core.drain();
        let taken = core.counters().bookkeeping_steps() - before;
        if let_go {
            core.turn();
            assert!(
                s1_token.upgrade().is_none(),
                "S1's index is released once no lookup of S2 waits on a run on it, at {point:?}"
            );
        }
        let events = core.take_events();
        let told = bench::told(&events, &later, &paths);
        core.end(later);
        core.drain();
        drop(held);
        let fresh = bench::fresh_at(&Kinds::BENCH, toy::with_changed(&inputs, &changed), &paths);
        bench::assert_as_fresh(*point, &paths, &told, &fresh);
        taken
    });
    measured.collect()
}

/// Task #11524's shape, at N nodes, S1 let go of before the drain
/// (`joined_runs_ended`): S1's index is kept while lookups of S2 wait on
/// runs on S1, and released once none does.
///
/// The bound on bookkeeping steps, linear in N (the step from 50 to 500
/// adds at most ten times the step from 5 to 50), is leaf β's (task
/// #11524) and asserted here: with S1 let go of, no prune may walk the
/// work its joined runs keep, or scan every node in progress, at each
/// turn of the drain.
#[test]
fn task_11524_runs_joined_from_an_edited_snapshot_outlive_their_own() {
    let taken = joined_runs_ended(&TASK_11524, true);
    let linear = Meets(Figure::Linear);
    bench::expect_counts(&TASK_11524, &taken, "bookkeeping steps", linear);
}

/// Task #11524's shape, at N nodes, with S1 held throughout
/// (`joined_runs_ended`). With S1 held, no prune finds S1 unused, so this
/// isolates the work dropped at each run's request: as each run delivers
/// its section and asks its next read, it lets its joiner go and loses its
/// last waiter. The bookkeeping steps taken from the end of S1's request
/// through the drain are linear in N.
///
/// This variant is leaf β's own (task #11524), not a row of the designs
/// file: with it, the drop made at a run's request and the prune each have
/// a test that is red without their fix.
#[test]
fn task_11524_runs_joined_from_a_held_snapshot_are_dropped_at_their_requests() {
    let taken = joined_runs_ended(&TASK_11524, false);
    let linear = Meets(Figure::Linear);
    bench::expect_counts(&TASK_11524, &taken, "bookkeeping steps", linear);
}

/// WIDE-END's model: a path s steps below root scope R, each step a scope
/// (n_1, …, n_s) declaring the next, the last declaring K cells w_j, each
/// over an input of its own.
fn wide_end(k: u64, s: u64) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let mut inputs = Vec::new();
    for at in 1..s {
        let next = format!("n{}", at + 1);
        let members = toy::members([(next.as_str(), toy::scope(&format!("{next}.members")))]);
        inputs.push(toy::named(&format!("n{at}.members"), members));
    }
    let cells: Vec<(String, _)> = (0..k)
        .map(|j| (format!("w{j}"), toy::cell(&[&format!("a{j}")])))
        .collect();
    let cells = toy::members(
        cells
            .iter()
            .map(|(name, cell)| (name.as_str(), cell.clone())),
    );
    inputs.push(toy::named(&format!("n{s}.members"), cells));
    inputs.extend(inputs_each("a", k, int));
    inputs.extend(r_inputs(vec![(
        String::from("n1"),
        toy::scope("n1.members"),
    )]));
    let down: Vec<String> = (1..=s).map(|at| format!("n{at}")).collect();
    let down: Vec<&str> = down.iter().map(String::as_str).collect();
    let parent = toy::below("R", &down);
    let wanted = (0..k)
        .map(|j| parent.child(Step::named(format!("w{j}"))))
        .collect();
    (inputs, wanted)
}

/// WIDE-END at (K, s): one request demands the K children, and before any
/// turn it is ended, or, with `replace`, its demand is replaced by nothing.
/// There is no edit. No answer is told to that request, `drain` leaves
/// nothing running, and a later request for the same K children answers as
/// a fresh core does. The bookkeeping steps taken from the end or the
/// replacement through the drain are linear in K and in s
/// (`Figure::Linear`), as leaf β, task #11524, asserts here.
fn ended_before_any_turn(points: &[Point], replace: bool) {
    let mut taken = Vec::new();
    for point in points {
        let (inputs, wanted) = wide_end(point.n, point.m());
        let (mut core, _) = Kinds::BENCH.core();
        let snapshot = core.snapshot(inputs.clone());
        let request = core.evaluate(&snapshot, toy::demand(&wanted), Budget::unlimited());
        let id = request.id();
        let before = core.counters().bookkeeping_steps();
        let kept = match replace {
            true => {
                core.replace_demand(&request, Demand::default());
                Some(request)
            }
            false => {
                core.end(request);
                None
            }
        };
        core.drain();
        taken.push(core.counters().bookkeeping_steps() - before);
        let told = toy::answers(&core.take_events(), id).len();
        assert_eq!(told, 0, "no answer is told to the request, at {point:?}");
        assert_eq!(
            core.turn(),
            Turn::Idle,
            "drain leaves nothing running, at {point:?}"
        );
        let (later, events) = toy::evaluate_to_rest(&mut core, &snapshot, &bench::refs(&wanted));
        let told = bench::told(&events, &later, &wanted);
        core.end(later);
        kept.into_iter().for_each(|request| core.end(request));
        let fresh = bench::fresh_at(&Kinds::BENCH, inputs, &wanted);
        bench::assert_as_fresh(*point, &wanted, &told, &fresh);
    }
    let linear = Meets(Figure::Linear);
    bench::expect_counts(points, &taken, "bookkeeping steps", linear);
}

/// WIDE-END's points (K, s): the designs file's halved, at which each test
/// took 14.5 s and 15.4 s alone in the dev profile; and (5,000, 50), which
/// leaf β adds. From (500, 5) each axis grows tenfold to it, so a count
/// with a term in K times s, which grows linearly along each axis alone,
/// grows a hundredfold there and fails `Figure::Linear`: ending the K
/// children one at a time, each re-hanging the path of s above them, is
/// such a count.
const WIDE_END: [Point; 4] = [pair(500, 5), pair(500, 500), pair(5000, 5), pair(5000, 50)];

/// WIDE-END, the request ended before any turn, at (K, s). The bound on
/// bookkeeping steps (linear in K and in s; 2K + 2s + 1 as scratched) is
/// asserted here, by leaf β, task #11524.
#[test]
fn wide_end_a_request_for_k_children_ended_before_any_turn() {
    ended_before_any_turn(&WIDE_END, false);
}

/// WIDE-END, the request's demand replaced by nothing before any turn, at
/// (K, s). The bound on bookkeeping steps is asserted here, by leaf β,
/// task #11524.
#[test]
fn wide_end_a_demand_for_k_children_replaced_by_nothing_before_any_turn() {
    ended_before_any_turn(&WIDE_END, true);
}

/// FAIL-FAN's model: gate and slow, each a costly node over an input of
/// its own; f, which reads gate and then fails outside the inputs; a chain
/// y_1 … y_s over slow; and K readers w_i, each reading f and y_s in one
/// read.
fn fail_fan(k: u64, s: u64) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let top = format!("y{s}");
    let mut members = vec![
        (String::from("gate"), kinds::costly(toy::input("gatesrc"))),
        (String::from("slow"), kinds::costly(toy::input("slowsrc"))),
        (String::from("f"), kinds::fails_after_one_read(sib("gate"))),
    ];
    members.extend(chain("y", s, toy::cell_over([sib("slow")])));
    for i in 0..k {
        let reader = reify_eval_core::Declaration::new(Pair::ID)
            .bind("0", sib("f"))
            .bind("1", sib(&top));
        members.push((format!("w{i}"), reader));
    }
    let mut inputs = vec![toy::named("gatesrc", 2_i64), toy::named("slowsrc", 3_i64)];
    inputs.extend(r_inputs(members));
    (inputs, r_each("w", k))
}

/// FAIL-FAN at (K, s). Every w is demanded; one turn leaves the sections of
/// gate and slow running; the next host call (`wait`) delivers one of
/// them, and the core is then run to rest. Every answer told to the
/// request, a pending one included, is a fresh core's, whose request is run
/// to rest at once.
///
/// The bookkeeping steps taken across that `wait` and `run` are linear in K
/// and in s (`Figure::Linear`; K + 2s + 3 as scratched), as leaf β, task
/// #11524, asserts here.
#[test]
fn fail_fan_k_readers_of_a_node_that_fails_outside_the_inputs() {
    let points = [pair(100, 100), pair(1000, 10), pair(1000, 1000)];
    let mut taken = Vec::new();
    for point in points {
        let (inputs, readers) = fail_fan(point.n, point.m());
        let (mut core, _) = Kinds::BENCH.core();
        let snapshot = core.snapshot(inputs.clone());
        let request = core.evaluate(&snapshot, toy::demand(&readers), Budget::unlimited());
        let running = core.turn();
        assert_eq!(
            running,
            Turn::SectionsRunning(2),
            "gate and slow run, at {point:?}"
        );
        let before = core.counters().bookkeeping_steps();
        core.wait();
        core.run();
        taken.push(core.counters().bookkeeping_steps() - before);
        let told = told_all(&core.take_events(), &request, &readers);
        core.end(request);
        core.drain();

        let (mut fresh_core, _) = Kinds::BENCH.core();
        let fresh_snapshot = fresh_core.snapshot(inputs);
        let refs = bench::refs(&readers);
        let (fresh_request, events) =
            toy::evaluate_to_rest(&mut fresh_core, &fresh_snapshot, &refs);
        let fresh = told_all(&events, &fresh_request, &readers);
        fresh_core.end(fresh_request);
        let differing =
            (readers.iter().zip(told.iter().zip(&fresh))).find(|(_, (told, fresh))| told != fresh);
        assert!(
            differing.is_none(),
            "every answer told is a fresh core's, at {point:?}: (path, (told, fresh)) {differing:?}"
        );
        assert!(
            told.iter().all(|answers| !answers.is_empty()),
            "every reader is told, at {point:?}"
        );
    }
    let linear = Meets(Figure::Linear);
    bench::expect_counts(&points, &taken, "bookkeeping steps", linear);
}

/// DEMANDED-CHAIN: elements, which reads a count and declares and reads
/// that many elements; a chain c_1 … c_D over it, c_D demanded in both
/// snapshots; the edit takes the count from 0 to K. At points (D, K).
fn demanded_chain(d: u64, k: u64) -> Design {
    let mut members = vec![(
        String::from("elements"),
        kinds::elements(toy::input("count")),
    )];
    members.extend(chain("c", d, toy::cell_over([sib("elements")])));
    let mut inputs = vec![toy::named("count", 0_i64)];
    inputs.extend(r_inputs(members));
    let demand = vec![r(&format!("c{d}"))];
    Design {
        inputs,
        first: vec![demand.clone()],
        changed: vec![toy::named("count", int(k))],
        second: demand,
    }
}

/// DEMANDED-CHAIN at (D, K): a chain of D waiters over K costly steps.
/// Answers as a fresh core's; touched as main shows it (3D + K + 3); the K
/// element bodies run, and nothing else costly. Bookkeeping steps are
/// linear in D and in K (the designs file's row; 3D + 2K + 2 as scratched,
/// where the walked test cost D squared over two), counted by the
/// definition of `Counters::bookkeeping_steps`.
#[test]
fn demanded_chain_a_chain_of_d_waiters_over_k_costly_steps() {
    let points = [pair(100, 100), pair(1000, 100), pair(1000, 1000)];
    let measured = bench::on_bench(&points, |at| demanded_chain(at.n, at.m()));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    let touched = Meets(Grows(growth("3D + K", |at| 3 * at.n + at.m())));
    measured.expect("index entries touched", bench::touched, touched);
    let elements = |cost: &bench::Cost| cost.work.runs_of(Element::ID);
    let k = growth("K", |at| at.m());
    measured.expect("element bodies", elements, Meets(Is(k)));
    measured.expect("sections started", bench::sections, Meets(Is(bench::NONE)));
    let linear = Meets(Figure::Linear);
    measured.expect("bookkeeping steps", bench::bookkeeping, linear);
}

/// FAN-IN: x, a call declaring T costly children, one over each of its T
/// terms t_j; d and N cells b_i over x; fan, which reads which and, where it
/// is not 0, every b_i in one read; top = if sel then fan else est. S1
/// (which 0, sel true) demands top, which reads fan, which reads no b_i.
/// The edit changes what x declares (each t_j), sets which to 1 and turns
/// top away from fan (sel false); S2 demands top and d. At points (N, T).
fn fan_in(n: u64, t: u64) -> Design {
    let mut site = toy::site(
        &[1],
        true,
        0,
        reify_eval_core::Declaration::new(Changing::ID),
    );
    site.argument = String::from("src");
    let terms = (0..t).map(|j| toy::input(&format!("t{j}")));
    let mut members = vec![
        (String::from("x"), toy::call(terms, toy::input("xcalls"))),
        (String::from("d"), toy::cell_over([sib("x")])),
    ];
    for i in 0..n {
        members.push((format!("b{i}"), toy::cell_over([sib("x")])));
    }
    let readers = (0..n).map(|i| sib(&format!("b{i}")));
    let fan = kinds::fan(toy::input("which"), toy::input("fn"), readers);
    let top = toy::choose(toy::input("sel"), sib("fan"), toy::input("est"));
    members.extend([(String::from("fan"), fan), (String::from("top"), top)]);
    let mut inputs = vec![
        toy::named("which", 0_i64),
        toy::named("sel", true),
        toy::named("est", 3_i64),
        toy::named("fn", int(n)),
        toy::named("xcalls", toy::Calls(vec![site])),
    ];
    inputs.extend(inputs_each("t", t, |j| 2_000_000 + int(j)));
    inputs.extend(r_inputs(members));
    let mut changed = vec![toy::named("which", 1_i64), toy::named("sel", false)];
    changed.extend(inputs_each("t", t, |j| 3_000_000 + int(j)));
    Design {
        inputs,
        first: vec![vec![r("top")]],
        changed,
        second: vec![r("top"), r("d")],
    }
}

/// FAN-IN at (N, T): one node awaited by N waiters and one request.
/// Answers as a fresh core's; touched grows with N + T, each b_i's cheap
/// part reading x as the walk's turn: the cost the rule states, "A cheap
/// part's reads are not bounded" (docs/prds/evaluation-core-one-cheap-look.md,
/// 5.3); main showed T + 7, independent of N. The T costly children run.
/// Bookkeeping steps, counted by the definition of
/// `Counters::bookkeeping_steps`, are linear in N and in T at the rule's
/// own cost (Leo's ruling of 2026-12-25): each b_i's cheap part is filed
/// again, 14 steps per b_i, keeping work being counted (Leo's ruling of
/// esc-11515-8), and its read of x waits on x's run, 13 steps per b_i in
/// the wait relation. Main's walk showed 9T + c, independent of N. Making
/// these costs smaller is milestone #12947, after the cutover. The b_i's
/// cheap parts are re-checks, not bodies; one body S2's walk starts with no
/// demanded path waiting runs to its end with top turned away, the one
/// cheap part nobody came for, and none is set aside.
#[test]
fn fan_in_one_node_awaited_by_n_waiters_and_one_request() {
    let points = [pair(100, 10), pair(1000, 10), pair(1000, 100)];
    let measured = bench::on_bench(&points, |at| fan_in(at.n, at.m()));
    bench::cheap_parts(&measured, bench::NONE, bench::ONCE, bench::NONE);
    let touched = Meets(Grows(growth("N + T", |at| at.n + at.m())));
    measured.expect("index entries touched", bench::touched, touched);
    let at_the_rules_cost = Meets(Grows(growth("27N + 10T", |at| 27 * at.n + 10 * at.m())));
    measured.expect("bookkeeping steps", bench::bookkeeping, at_the_rules_cost);
    let costly = |cost: &bench::Cost| cost.tally(Changing::ID);
    let t = growth("T", |at| at.m());
    measured.expect("sections of the costly kind", costly, Meets(Is(t)));
}

/// S5's model (group A): a chain of d cells c_1 … c_d over g, each
/// content changing with it, only the top c_d demanded; g = 30, and the
/// edit takes it to 31.
fn changing_chain(d: u64) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let mut inputs = vec![toy::named("g", 30_i64)];
    inputs.extend(r_inputs(chain("c", d, toy::cell(&["g"]))));
    (inputs, vec![r(&format!("c{d}"))])
}

/// A changing chain of d cells (`changing_chain`): S1's request for the
/// top is run to rest and left live; S2, S1 with g edited, gets a request
/// for the top, run to rest, whose answer is a fresh core's; then S2's
/// request is ended. The edit's walk re-checks each c_k before any turn
/// mark is on it, so no demanded path waits on c_k as it comes into
/// progress and it is handed to `loose`; c_k is then answered again. A
/// node answered leaves `loose` (Leo's ruling of esc-11524-8, S), so the
/// end takes no step for any c_k: the bookkeeping steps from the end
/// through the run after it do not grow with d. Leaf β's (task #11524).
///
/// Keeping and letting go of kept entries are bookkeeping steps (Leo's
/// ruling of esc-11515-8, task #11515), but S2's request is its
/// snapshot's last, and S2's walk has ended, so its end empties S2's kept
/// set at once (`Executor::let_go_ended`, task #12070): "neither is
/// emptying a kept set at once when its snapshot's last request ends" a
/// step, by the definition of `Counters::bookkeeping_steps`. The end
/// therefore takes no keeping step for the d + 1 entries S2's request
/// kept, and no step for a node in `loose`: none at all, at every size.
#[test]
fn a_request_ended_after_an_edit_takes_no_step_for_the_nodes_its_walk_answered() {
    let mut taken = Vec::new();
    for point in bench::SIZES {
        let (inputs, top) = changing_chain(point.n);
        let (mut core, _) = Kinds::CELLS.core();
        let s1 = core.snapshot(inputs.clone());
        let (earlier, _) = toy::evaluate_to_rest(&mut core, &s1, &bench::refs(&top));
        let changed = vec![toy::named("g", 31_i64)];
        let s2 = toy::edited(&s1, changed.iter().cloned());
        let (later, events) = toy::evaluate_to_rest(&mut core, &s2, &bench::refs(&top));
        let told = bench::told(&events, &later, &top);
        let before = core.counters().bookkeeping_steps();
        core.end(later);
        core.run();
        taken.push(core.counters().bookkeeping_steps() - before);
        core.end(earlier);
        let fresh = bench::fresh_at(&Kinds::CELLS, toy::with_changed(&inputs, &changed), &top);
        bench::assert_as_fresh(point, &top, &told, &fresh);
    }
    let none = Meets(Is(bench::NONE));
    let what = "bookkeeping steps of the end of S2's last request, its walk ended";
    bench::expect_counts(&bench::SIZES, &taken, what, none);
}

/// The keeping work on an answer (Leo's ruling of esc-11515-8, that
/// keeping and letting go of kept index entries are bookkeeping steps),
/// derived from what the answer read as a host is told it (`Core::reads`)
/// with its own declaration, which a host is not told: each read is a
/// link between the kept entry and what it read, and each read that names
/// a path, the node read or the declarer whose declaration was read, adds
/// a keeper to that path. Every answer of these designs is a member of
/// root scope R, whose own declaration is a read of R's answer, or is R,
/// whose own declaration is a read of its root input; none is a child its
/// parent's run declared, so none reads back. A back read counts as a
/// link too, made and forgotten, and adds no keeper (`Index::keep`,
/// `Index::unkeep`): design 6 of from_review.rs, whose children its
/// declarer's run declares, counts them so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Keeping {
    /// Links made or forgotten: one for each read.
    links: u64,
    /// Keepers added to or taken from what was read: one for each read
    /// that names a path.
    keepers: u64,
}

impl Keeping {
    /// The keeping work on the answer at `path` in `snapshot`.
    fn of(core: &reify_eval_core::Core, snapshot: &reify_eval_core::Snapshot, path: &Path) -> Self {
        let reads = core.reads(snapshot, path);
        assert!(
            !reads.is_empty() || path.steps().is_empty(),
            "{path:?} is answered"
        );
        let named = reads
            .iter()
            .filter(|read| !matches!(read, reify_eval_core::Read::Input(_)))
            .count();
        let own_declaration_names_r = u64::from(!path.steps().is_empty());
        Self {
            links: count(reads.len()) + 1,
            keepers: count(named) + own_declaration_names_r,
        }
    }

    /// The keeping work of keeping the entry (`Index::keep`), or of
    /// letting it go (`Index::unkeep` and the keepers taken from what it
    /// read): its links and its keepers.
    fn steps(self) -> u64 {
        self.links + self.keepers
    }
}

/// `n` as a count.
fn count(n: usize) -> u64 {
    u64::try_from(n).expect("a count fits u64")
}

/// A chain of n cells c_1 … c_n in root scope R, c_1 over the input g and
/// each other cell over the one below it; c_n demanded by one request, A,
/// which is run to rest. Then a second request, B, demanding c_1, is run
/// to rest; A is ended while B is live, and then B, and the core run.
///
/// Keeping the n + 1 entries of R, c_1 … c_n, and letting them go, is
/// counted as bookkeeping steps (Leo's ruling of esc-11515-8), derived here
/// from what each read (`Keeping`): A keeps c_n (one keeper) and so each
/// entry, with one step for each link to what it read and one for each
/// keeper that adds to a path. A's end, B being live, takes A's keeper and
/// lets go c_n … c_2, which only A kept: for each, the keepers its reads
/// took, the links it forgets, and the entry let go, one step each, the
/// entry staying in the index. c_1 and R stay kept. Nothing else moves:
/// A's steps beyond keeping are the figure main shows for this design
/// before keeping was counted (5n + 5: each wait followed and each node
/// visited as the request comes to rest, task #11524's counting), and its
/// end's are none, A having no node in progress at rest. B's end is its
/// snapshot's last, so it empties the kept set at once
/// (`Executor::let_go_ended`, task #12070), which the definition of
/// `Counters::bookkeeping_steps` makes no step: it takes none. Answers as
/// a fresh core's.
#[test]
fn keeping_and_letting_go_of_a_chain_s_entries_count_a_step_for_each_keeper_link_and_entry() {
    let mut first = Vec::new();
    let mut end = Vec::new();
    let mut last = Vec::new();
    for point in bench::SIZES {
        let n = point.n;
        let mut inputs = vec![toy::named("g", 30_i64)];
        inputs.extend(r_inputs(chain("c", n, toy::cell(&["g"]))));
        let top = vec![r(&format!("c{n}"))];
        let (mut core, _) = Kinds::CELLS.core();
        let snapshot = core.snapshot(inputs.clone());
        let before = core.counters().bookkeeping_steps();
        let (request, events) = toy::evaluate_to_rest(&mut core, &snapshot, &bench::refs(&top));
        first.push(core.counters().bookkeeping_steps() - before);
        let told = bench::told(&events, &request, &top);
        let mut kept = vec![toy::below("R", &[])];
        kept.extend((1..=n).map(|k| r(&format!("c{k}"))));
        let keeping: Vec<Keeping> = kept
            .iter()
            .map(|path| Keeping::of(&core, &snapshot, path))
            .collect();
        let links: u64 = keeping.iter().map(|kept| kept.links).sum();
        let keepers: u64 = 1 + keeping.iter().map(|kept| kept.keepers).sum::<u64>();
        let expected_first = (5 * n + 5) + keepers + links;
        assert_eq!(
            first.last().copied(),
            Some(expected_first),
            "the first request's bookkeeping steps at {point:?}: main's 5n + 5, the {keepers} \
             keepers added and the {links} links made"
        );
        let bottom = vec![r("c1")];
        let (staying, _) = toy::evaluate_to_rest(&mut core, &snapshot, &bench::refs(&bottom));
        let only_a: Vec<Keeping> = keeping[2..].to_vec();
        let a_links: u64 = only_a.iter().map(|kept| kept.links).sum();
        let a_keepers: u64 = 1 + only_a.iter().map(|kept| kept.keepers).sum::<u64>();
        let let_go = count(only_a.len());
        let before = core.counters().bookkeeping_steps();
        core.end(request);
        core.run();
        end.push(core.counters().bookkeeping_steps() - before);
        assert_eq!(
            end.last().copied(),
            Some(a_keepers + a_links + let_go),
            "A's end at {point:?}, B live: the {a_keepers} keepers taken, the {a_links} links \
             forgotten and the {let_go} entries c_n … c_2 let go"
        );
        let before = core.counters().bookkeeping_steps();
        core.end(staying);
        core.run();
        last.push(core.counters().bookkeeping_steps() - before);
        let fresh = bench::fresh_at(&Kinds::CELLS, inputs, &top);
        bench::assert_as_fresh(point, &top, &told, &fresh);
    }
    let grows = |slope: u64, constant: u64| {
        let growth = bench::SIZES.map(|point| slope * point.n + constant);
        growth.to_vec()
    };
    assert_eq!(first, grows(9, 7), "the first request: 9n + 7 in all");
    let a_end = bench::SIZES.map(|point| 5 * point.n - 4).to_vec();
    assert_eq!(end, a_end, "A's end: 5n - 4 in all");
    assert_eq!(
        last, [0; 3],
        "B's end, its snapshot's last: no step at any size"
    );
}

/// top = if sel then a else b, a and b cells over inputs of their own, and
/// beside them a chain p_1 … p_n over x that nothing demanded reads. S1
/// (sel true) demands top and is run to rest and left live; S2, S1 with sel
/// false, demands top and is run to rest; then S2's request is ended.
///
/// In S2, top's answer is filed again (`Index::file`) over the one it
/// inherited: it stops reading a and reads b. Filing compares each read of
/// the kept answer and of the new one, a bookkeeping step each (task
/// #12070), and keeps or lets go only where the two differ. That keeping
/// is counted as bookkeeping steps (Leo's ruling of esc-11515-8), derived
/// from what each answer read (`Keeping`): the link to b made and the
/// keeper it adds, b kept with its links and the keeper it adds to R; the
/// link to a forgotten and the keeper it took; a let go, being its last
/// keeper, with its links and the keeper it took from R. S2's first
/// request takes the kept set S1's request left whole, its demand
/// covering that set's root, and gives it the one demand on top, a
/// keeper added (`Kept::with_demand`). The rest is the figure main shows
/// for S2 before keeping and comparing were counted, 15. a is let go
/// before S2's walk confirms it, so it leaves the index, an index entry
/// touched; Leo's ruling of 2026-12-23 (esc-11515-13, item 53) counts
/// "each kept entry let go that index entries touched does not count", so
/// letting a go is no bookkeeping step: 32 in all.
/// S2's request is its snapshot's last, and S2's walk has ended, so its
/// end empties S2's kept set at once (`Executor::let_go_ended`, task
/// #12070), which the definition of `Counters::bookkeeping_steps` makes
/// no step: the end takes none. Nothing grows with n: the chain is kept by
/// no demand. Answers as a fresh core's.
#[test]
fn an_answer_filed_again_reading_another_node_counts_its_keeping_and_the_entry_let_go() {
    let mut second = Vec::new();
    let mut ends = Vec::new();
    for point in bench::SIZES {
        let mut members = vec![
            (String::from("a"), toy::cell(&["x"])),
            (String::from("b"), toy::cell(&["y"])),
            (
                String::from("top"),
                toy::choose(toy::input("sel"), sib("a"), sib("b")),
            ),
        ];
        members.extend(chain("p", point.n, toy::cell(&["x"])));
        let mut inputs = vec![
            toy::named("sel", true),
            toy::named("x", 1_i64),
            toy::named("y", 2_i64),
        ];
        inputs.extend(r_inputs(members));
        let top = vec![r("top")];
        let (mut core, _) = Kinds::BENCH.core();
        let s1 = core.snapshot(inputs.clone());
        let (earlier, _) = toy::evaluate_to_rest(&mut core, &s1, &bench::refs(&top));
        let old_top = Keeping::of(&core, &s1, &top[0]);
        let a = Keeping::of(&core, &s1, &r("a"));
        let old_reads = core.reads(&s1, &top[0]);
        let changed = vec![toy::named("sel", false)];
        let s2 = toy::edited(&s1, changed.iter().cloned());
        let before = core.counters().bookkeeping_steps();
        let (later, events) = toy::evaluate_to_rest(&mut core, &s2, &bench::refs(&top));
        second.push(core.counters().bookkeeping_steps() - before);
        let told = bench::told(&events, &later, &top);
        let new_top = Keeping::of(&core, &s2, &top[0]);
        let b = Keeping::of(&core, &s2, &r("b"));
        let new_reads = core.reads(&s2, &top[0]);
        let differing = |reads: &[reify_eval_core::Read], other: &[reify_eval_core::Read]| {
            let only: Vec<_> = reads.iter().filter(|read| !other.contains(read)).collect();
            let named = only
                .iter()
                .filter(|read| !matches!(read, reify_eval_core::Read::Input(_)))
                .count();
            count(only.len()) + count(named)
        };
        let compared = old_top.links + new_top.links;
        let gained = differing(&new_reads, &old_reads);
        let lost = differing(&old_reads, &new_reads);
        let filed_again = compared + gained + b.steps() + lost + a.steps();
        let expected = 15 + 1 + filed_again;
        assert_eq!(
            second.last().copied(),
            Some(expected),
            "S2's bookkeeping steps at {point:?}: main's 15, the demand's keeper, and \
             {filed_again} for top's answer filed again: {compared} reads compared, {gained} for \
             the read gained, {} for b kept, {lost} for the read lost and {} for a let go",
            b.steps(),
            a.steps(),
        );
        let before = core.counters().bookkeeping_steps();
        core.end(later);
        core.run();
        ends.push(core.counters().bookkeeping_steps() - before);
        core.end(earlier);
        let fresh = bench::fresh_at(&Kinds::BENCH, toy::with_changed(&inputs, &changed), &top);
        bench::assert_as_fresh(point, &top, &told, &fresh);
    }
    assert_eq!(second, [32; 3], "15 + 17 at every size");
    assert_eq!(
        ends, [0; 3],
        "the end, its snapshot's last: no step at any size"
    );
}

/// R's members c_1 … c_n, each a cell over the input g, and top, a cell
/// over all of them; beside them the input u, which nothing reads.
fn top_over_cells(n: u64) -> (Vec<(InputKey, Input)>, Vec<Path>, Vec<Path>) {
    let cells: Vec<Path> = (1..=n).map(|k| r(&format!("c{k}"))).collect();
    let mut members: Vec<(String, _)> = (1..=n)
        .map(|k| (format!("c{k}"), toy::cell(&["g"])))
        .collect();
    let over = (1..=n).map(|k| sib(&format!("c{k}")));
    members.push((String::from("top"), toy::cell_over(over)));
    let mut inputs = vec![toy::named("g", 1_i64), toy::named("u", 1_i64)];
    inputs.extend(r_inputs(members));
    (inputs, vec![r("top")], cells)
}

/// A top over n cells (`top_over_cells`): S1's request for top is run to
/// rest and left live; S2, S1 with the unread input u edited, gets a
/// request for top, which is ended before any turn, while the n + 2
/// entries it kept, R, top and each c_k, are inherited and not yet
/// confirmed. Each of them leaves the index as the end lets it go, and is
/// an index entry touched: n + 2. Leo's ruling of 2026-12-23
/// (esc-11515-13, item 53) counts as a bookkeeping step "each kept entry
/// let go that index entries touched does not count", so none of those
/// n + 2 is also a bookkeeping step; the keeper the demand was, and the
/// keepers and links of each entry let go, still are (`Keeping`, derived
/// from what each read in S1, whose entries S2 inherited). What the end
/// takes beyond that keeping work, withdrawing the request's lookup of
/// top, does not grow with n. A later request for top on S2 is told a
/// fresh core's answer.
#[test]
fn entries_let_go_before_they_are_confirmed_are_index_entries_touched_and_no_bookkeeping_step() {
    let mut touched = Vec::new();
    let mut beyond = Vec::new();
    for point in bench::SIZES {
        let (inputs, top, cells) = top_over_cells(point.n);
        let (mut core, _) = Kinds::CELLS.core();
        let s1 = core.snapshot(inputs.clone());
        let (earlier, _) = toy::evaluate_to_rest(&mut core, &s1, &bench::refs(&top));
        let mut kept = vec![toy::below("R", &[]), top[0].clone()];
        kept.extend(cells);
        let keeping = kept
            .iter()
            .map(|path| Keeping::of(&core, &s1, path).steps());
        let keeping = 1 + keeping.sum::<u64>();
        let changed = vec![toy::named("u", 2_i64)];
        let s2 = toy::edited(&s1, changed.iter().cloned());
        let later = core.evaluate(&s2, toy::demand(&top), Budget::unlimited());
        let before = core.counters().index_entries_touched();
        let bookkept = core.counters().bookkeeping_steps();
        core.end(later);
        core.run();
        touched.push(core.counters().index_entries_touched() - before);
        let end = core.counters().bookkeeping_steps() - bookkept;
        beyond.push(end.checked_sub(keeping).unwrap_or_else(|| {
            panic!(
                "the end at {point:?} takes {end} bookkeeping steps, fewer than the {keeping} of \
                 the keepers and links of the entries it lets go"
            )
        }));
        let (again, events) = toy::evaluate_to_rest(&mut core, &s2, &bench::refs(&top));
        let told = bench::told(&events, &again, &top);
        core.end(again);
        core.end(earlier);
        let fresh = bench::fresh_at(&Kinds::CELLS, toy::with_changed(&inputs, &changed), &top);
        bench::assert_as_fresh(point, &top, &told, &fresh);
    }
    let let_go = growth("n + 2", |at| at.n + 2);
    let what = "index entries touched by the end: R, top and each c_k leave the index";
    bench::expect_counts(&bench::SIZES, &touched, what, Meets(Is(let_go)));
    let what = "bookkeeping steps of the end beyond the keepers and links of what it let go";
    bench::expect_counts(&bench::SIZES, &beyond, what, Meets(Grows(bench::NONE)));
}

/// v, the hundredth of the input g, whose content the edit of g from 30
/// to 31 leaves alike; R's members r_1 … r_n, each a cell over v; and top,
/// a cell over all of them, demanded. S1's request is run to rest and left
/// live; S2, S1 with g edited, gets a request for top, run to rest, whose
/// answer is a fresh core's. In S2, v is re-checked for its kept readers,
/// run again and filed again (`Index::file`), and every r_k, a kept reader
/// of v already above it, is looked at to decide whether it is raised and
/// is not (`Index::raise_readers`): n such looks, none an index entry
/// touched, since none is raised. Leo's ruling of 2026-12-23 (esc-11515-13,
/// item 53) makes this task count them, each a bookkeeping step, so S2's
/// bookkeeping steps less n are one figure at every size. Nothing else in
/// S2 grows with n: no r_k is made dirty, v's content being alike.
#[test]
fn an_answer_filed_again_counts_a_bookkeeping_step_for_each_kept_reader_it_does_not_raise() {
    let mut steps = Vec::new();
    let mut touched = Vec::new();
    for point in bench::SIZES {
        let n = point.n;
        let mut members = vec![(String::from("v"), bench::hundredth("g"))];
        members.extend((1..=n).map(|k| (format!("r{k}"), toy::cell_over([sib("v")]))));
        let over = (1..=n).map(|k| sib(&format!("r{k}")));
        members.push((String::from("top"), toy::cell_over(over)));
        let mut inputs = vec![toy::named("g", 30_i64)];
        inputs.extend(bench::divisors());
        inputs.extend(r_inputs(members));
        let top = vec![r("top")];
        let (mut core, _) = Kinds::CELLS.core();
        let s1 = core.snapshot(inputs.clone());
        let (earlier, _) = toy::evaluate_to_rest(&mut core, &s1, &bench::refs(&top));
        let changed = vec![toy::named("g", 31_i64)];
        let s2 = toy::edited(&s1, changed.iter().cloned());
        let before = core.counters().bookkeeping_steps();
        let touched_before = core.counters().index_entries_touched();
        let (later, events) = toy::evaluate_to_rest(&mut core, &s2, &bench::refs(&top));
        steps.push(core.counters().bookkeeping_steps() - before);
        touched.push(core.counters().index_entries_touched() - touched_before);
        let told = bench::told(&events, &later, &top);
        core.end(later);
        core.end(earlier);
        let fresh = bench::fresh_at(&Kinds::CELLS, toy::with_changed(&inputs, &changed), &top);
        bench::assert_as_fresh(point, &top, &told, &fresh);
    }
    let what = "S2's index entries touched: no r_k is raised";
    bench::expect_counts(&bench::SIZES, &touched, what, Meets(Grows(bench::NONE)));
    let looked = growth("n", |at| at.n);
    let what = "S2's bookkeeping steps: one for each kept reader of v looked at and not raised";
    bench::expect_counts(&bench::SIZES, &steps, what, Meets(Grows(looked)));
}

/// c, a cell over the input g, demanded; beside it the inputs u_1 … u_n
/// and h, which nothing reads. S1's request is run to rest and left live.
/// S2, S1 with g and every u_k edited, gets a request for c, and before any
/// turn S3, S2 with h edited, gets one too: S2's walk has not ended, so
/// S3's takes over what it still had to check (`Walk::start`), among it
/// the n + 1 inputs S2's walk was walking from, each copied into S3's
/// changed inputs. Leo's ruling of 2026-12-23 (esc-11515-13, item 53)
/// makes this task count that union, each input copied a bookkeeping step,
/// as each altered node copied already is: so the bookkeeping steps of
/// S3's request as it is made, less n, are one figure at every size. S3's
/// request, run to rest, is told a fresh core's answer.
#[test]
fn a_walk_taken_over_counts_a_bookkeeping_step_for_each_changed_input_it_copies() {
    let mut taken = Vec::new();
    for point in bench::SIZES {
        let mut inputs = vec![toy::named("g", 1_i64), toy::named("h", 1_i64)];
        inputs.extend(inputs_each("u", point.n, int));
        inputs.extend(r_inputs(vec![(String::from("c"), toy::cell(&["g"]))]));
        let top = vec![r("c")];
        let (mut core, _) = Kinds::CELLS.core();
        let s1 = core.snapshot(inputs.clone());
        let (earlier, _) = toy::evaluate_to_rest(&mut core, &s1, &bench::refs(&top));
        let mut changed = vec![toy::named("g", 2_i64)];
        changed.extend(inputs_each("u", point.n, |i| int(i) + 1));
        let s2 = toy::edited(&s1, changed.iter().cloned());
        let second = core.evaluate(&s2, toy::demand(&top), Budget::unlimited());
        let more = vec![toy::named("h", 2_i64)];
        let s3 = toy::edited(&s2, more.iter().cloned());
        let before = core.counters().bookkeeping_steps();
        let third = core.evaluate(&s3, toy::demand(&top), Budget::unlimited());
        taken.push(core.counters().bookkeeping_steps() - before);
        core.run();
        let told = bench::told(&core.take_events(), &third, &top);
        core.end(third);
        core.end(second);
        core.end(earlier);
        let inputs = toy::with_changed(&toy::with_changed(&inputs, &changed), &more);
        let fresh = bench::fresh_at(&Kinds::CELLS, inputs, &top);
        bench::assert_as_fresh(point, &top, &told, &fresh);
    }
    let copied = growth("n", |at| at.n);
    let what = "bookkeeping steps of S3's request as it is made: each input copied";
    bench::expect_counts(&bench::SIZES, &taken, what, Meets(Grows(copied)));
}
