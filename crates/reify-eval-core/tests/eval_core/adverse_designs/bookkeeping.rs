//! Group E of the designs file, "The core's own bookkeeping": designs whose
//! cost lies in the core's own bookkeeping between bodies, which no counter
//! of main saw. Each test asserts that every answer told is a fresh core's,
//! and index entries touched where that is meaningful; the bound on
//! bookkeeping steps (`Counters::bookkeeping_steps`) is added by the leaf
//! the designs file names, the first that can show it, and each test's doc
//! comment says which: leaf β (task #11524), which adds the counter, for
//! what main does today; leaf γ (task #11515) for what only the rule's test
//! at a costly step exercises. Each design has a protocol of its own,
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
    self, Design, Expect, Figure, Kinds, Owner, Point, at, chain, growth, inputs_each, int, pair,
    r, r_each, r_inputs, sib,
};
use super::kinds::{self, Changing, Element};
use crate::toy::{self, Got, Pair};

use Expect::Meets;
use Figure::{Grows, Is};

/// What the leaf named in each test adds: the bound on bookkeeping steps.
const BOOKKEEPING_BOUND: &str = "the bound on bookkeeping steps";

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
/// element
/// bodies run, and nothing else costly. The bound on bookkeeping steps
/// (linear in D and in K; 3D + 2K + 2 as scratched, where the walked test
/// cost D squared over two) is added by leaf γ, task #11515.
#[test]
fn demanded_chain_a_chain_of_d_waiters_over_k_costly_steps() {
    bench::owned_by(Owner::Gamma, BOOKKEEPING_BOUND);
    let points = [pair(100, 100), pair(1000, 100), pair(1000, 1000)];
    let measured = bench::on_bench(&points, |at| demanded_chain(at.n, at.m()));
    let touched = Meets(Grows(growth("3D + K", |at| 3 * at.n + at.m())));
    measured.expect("index entries touched", bench::touched, touched);
    let elements = |cost: &bench::Cost| cost.work.runs_of(Element::ID);
    let k = growth("K", |at| at.m());
    measured.expect("element bodies", elements, Meets(Is(k)));
    measured.expect("sections started", bench::sections, Meets(Is(bench::NONE)));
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
/// Answers as a fresh core's; touched as main shows it (T + 7, independent
/// of N); the T costly children run. The bound on bookkeeping steps
/// (independent of N; 2T + 8 as scratched) is added by leaf γ, task #11515.
#[test]
fn fan_in_one_node_awaited_by_n_waiters_and_one_request() {
    bench::owned_by(Owner::Gamma, BOOKKEEPING_BOUND);
    let points = [pair(100, 10), pair(1000, 10), pair(1000, 100)];
    let measured = bench::on_bench(&points, |at| fan_in(at.n, at.m()));
    let touched = Meets(Grows(growth("T", |at| at.m())));
    measured.expect("index entries touched", bench::touched, touched);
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
    let flat = Meets(Grows(bench::NONE));
    bench::expect_counts(&bench::SIZES, &taken, "bookkeeping steps of the end", flat);
}
