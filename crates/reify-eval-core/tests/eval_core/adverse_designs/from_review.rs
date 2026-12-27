//! Group F of the designs file, "Added by the review of this plan": never
//! scratched, and each built exactly as its row describes it. Each guards
//! one leaf against a fault a critic traced by hand. On main nothing waits,
//! so "waiting" in a row names the costly node the rule would hold back:
//! each design is the structure and the edit, run on main. Every test
//! asserts that every answer told is a fresh core's at every size (M or N
//! at three sizes a factor of ten apart); designs with no size of their own
//! are run as N copies of the design under one demand.

use std::collections::BTreeMap;

use reify_eval_core::{Budget, Core, Declaration, Input, InputKey, Kind, Path, Request, Snapshot};
use reify_eval_core::{Demand, Step, Turn};

use super::bench::{
    self, Design, Expect, Figure, Kinds, Owner, Point, growth, inputs_each, int, r, r_each,
    r_inputs, sib,
};
use super::kinds::{self, Alike, Changing};
use crate::toy::{self, Cell, Members};

use Expect::{Meets, Pinned};
use Figure::{Grows, Is};

/// S1 of `inputs` with its request for `first` run to rest and left live;
/// S2, S1 with `changed`; then `second` makes S2's requests on the core
/// with the host's own calls, giving each request with the paths it
/// demands at the end, and runs the core to rest. Every answer told to
/// each of those requests is a fresh core's on S2's inputs, at `point`.
fn interleaved(
    point: Point,
    inputs: Vec<(InputKey, Input)>,
    first: &[Path],
    changed: Vec<(InputKey, Input)>,
    second: impl FnOnce(&mut Core, &Snapshot) -> Vec<(Request, Vec<Path>)>,
) {
    let (mut core, _) = Kinds::BENCH.core();
    let s1 = core.snapshot(inputs.clone());
    let (kept, _) = toy::evaluate_to_rest(&mut core, &s1, &bench::refs(first));
    let s2 = toy::edited(&s1, changed.iter().cloned());
    let requests = second(&mut core, &s2);
    core.run();
    let events = core.take_events();
    let s2_inputs = toy::with_changed(&inputs, &changed);
    for (request, paths) in requests {
        let told = bench::told(&events, &request, &paths);
        let fresh = bench::fresh_at(&Kinds::BENCH, s2_inputs.clone(), &paths);
        bench::assert_as_fresh(point, &paths, &told, &fresh);
        core.end(request);
    }
    core.end(kept);
    core.drain();
}

/// The turn `turn` left a section running, so that what the host does next
/// happens while it runs.
fn assert_sections_running(turn: Turn, point: Point) {
    let running = matches!(turn, Turn::SectionsRunning(_));
    assert!(running, "a section is running, at {point:?}: {turn:?}");
}

/// Design 1: A reader that reads a changed value and then a waiting one: r2, a
/// picker reading a (0, edited to 1) and then arms/[a]; arms/[0] is w,
/// costly over src (2, edited to 19), and arms/[1] the constant 2,000, w's
/// answer on S1, so that r2's new answer does not read w and comes out
/// alike. M readers q_j over [r2, b_j]; a total over them, demanded in
/// both snapshots. At M readers.
fn changed_then_waiting(m: u64) -> Design {
    let arms = Members(BTreeMap::from([
        (Step::index(0), kinds::costly(toy::input("src"))),
        (Step::index(1), toy::cell_over([toy::constant(2000)])),
    ]));
    let mut members = vec![
        (String::from("arms"), toy::scope("arms.members")),
        (
            String::from("r2"),
            toy::picker(toy::input("a"), sib("arms")),
        ),
    ];
    for j in 0..m {
        let reader = toy::cell_over([sib("r2"), toy::input(&format!("b{j}"))]);
        members.push((format!("q{j}"), reader));
    }
    let total = toy::cell_over((0..m).map(|j| sib(&format!("q{j}"))));
    members.push((String::from("total"), total));
    let mut inputs = vec![
        toy::named("a", 0_i64),
        toy::named("src", 2_i64),
        toy::named("arms.members", arms),
    ];
    inputs.extend(inputs_each("b", m, int));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("total")]],
        changed: vec![toy::named("a", 1_i64), toy::named("src", 19_i64)],
        second: vec![r("total")],
    }
}

/// Design 1, at M readers: answers as a fresh core's, and touched 2M + c,
/// pinned to leaf δ (task #12118), which brings it back to constant in M
/// (the designs file's cell for this design: "2M + c; constant after δ").
/// The figure follows from the rule: r2's turn needs w's body, a costly
/// step no demanded path waits on, so r2 waits, and its M readers re-check
/// it in turn. Main met constant in M. Two cheap parts are set aside: one
/// runs twice once a demanded path comes for it, and nobody comes for the
/// other.
#[test]
fn a_reader_reads_a_changed_value_and_then_a_waiting_one() {
    let measured = bench::on_bench(&bench::SIZES, |at| changed_then_waiting(at.n));
    bench::cheap_parts(&measured, bench::ONCE, bench::ONCE, bench::TWO);
    let pinned = Pinned {
        shown: Grows(growth("2M", |at| 2 * at.n)),
        owner: Owner::Delta,
        then: "constant in M",
    };
    measured.expect("index entries touched", bench::touched, pinned);
}

/// Design 2: A declaration that depends on a reader of a waiting value, in N
/// copies: w_i costly over s_i; r_i over [w_i]; a call d_i over [r_i],
/// declaring one child c from r_i's value and reading it, c over that
/// value and the input z; a demanded top over every d_i. One edit changes
/// each s_i and z, so that each d_i declares c otherwise. At N copies.
fn declared_from_a_waiting_value(n: u64) -> Design {
    let callee = Declaration::new(Cell::ID).bind("1", toy::input("z"));
    let site = toy::site(&[1], false, 0, callee);
    let mut members = Vec::new();
    for i in 0..n {
        let (w, r_i) = (format!("w{i}"), format!("r{i}"));
        members.push((w.clone(), kinds::costly(toy::input(&format!("s{i}")))));
        members.push((r_i.clone(), toy::cell_over([sib(&w)])));
        members.push((
            format!("d{i}"),
            toy::call([sib(&r_i)], toy::input("dcalls")),
        ));
    }
    let top = toy::cell_over((0..n).map(|i| sib(&format!("d{i}"))));
    members.push((String::from("top"), top));
    let mut inputs = vec![
        toy::named("z", 4_i64),
        toy::named("dcalls", toy::Calls(vec![site])),
    ];
    inputs.extend(inputs_each("s", n, |i| int(i) + 2));
    inputs.extend(r_inputs(members));
    let mut changed = vec![toy::named("z", 9_i64)];
    changed.extend(inputs_each("s", n, |i| int(i) + 5000));
    Design {
        inputs,
        first: vec![vec![r("top")]],
        changed,
        second: vec![r("top")],
    }
}

/// Design 2, at N copies: every answer a fresh core's, which γ asserts
/// here and δ asserts again.
#[test]
fn a_declaration_depends_on_a_reader_of_a_waiting_value() {
    let measured = bench::on_bench(&bench::SIZES, |at| declared_from_a_waiting_value(at.n));
    bench::cheap_parts(&measured, bench::EACH, bench::NONE, bench::EACH);
}

/// Design 3: A reader of a waiting value that gains a second reason, in N copies:
/// w_i costly over g_i, alike after the edit; b_i over the input bin_i,
/// changed by the edit; r_i over [w_i, b_i]; ob_i over [b_i], the other
/// demanded path; pw_i over [w_i], the demanded reader that pulls w_i.
/// S1 demands every r_i, ob_i and pw_i. On S2, one request demands every
/// r_i and pw_i and takes one turn, which leaves the sections of the w_i
/// running (sections are delivered only by `wait`, `run` and `drain`); a
/// second request then demands every ob_i, so that b_i is answered again,
/// changed, while the sections run; then the core runs to rest. At N
/// copies: answers only (δ asserts it).
#[test]
fn a_reader_of_a_waiting_value_gains_a_second_reason() {
    for point in bench::SIZES {
        let n = point.n;
        let mut members = Vec::new();
        for i in 0..n {
            let (w, b) = (format!("w{i}"), format!("b{i}"));
            members.push((w.clone(), kinds::costly_alike(toy::input(&format!("g{i}")))));
            members.push((b.clone(), toy::cell(&[&format!("bin{i}")])));
            members.push((format!("r{i}"), toy::cell_over([sib(&w), sib(&b)])));
            members.push((format!("ob{i}"), toy::cell_over([sib(&b)])));
            members.push((format!("pw{i}"), toy::cell_over([sib(&w)])));
        }
        let mut inputs = inputs_each("g", n, |i| 10_000 * int(i) + 3000);
        inputs.extend(inputs_each("bin", n, int));
        inputs.extend(r_inputs(members));
        let mut changed = inputs_each("g", n, |i| 10_000 * int(i) + 3001);
        changed.extend(inputs_each("bin", n, |i| int(i) + 7));
        let (readers, pullers, others) = (r_each("r", n), r_each("pw", n), r_each("ob", n));
        let first: Vec<Path> = [readers.clone(), pullers.clone(), others.clone()].concat();
        interleaved(point, inputs, &first, changed, |core, s2| {
            let wanted: Vec<Path> = [readers, pullers].concat();
            let held = core.evaluate(s2, toy::demand(&wanted), Budget::unlimited());
            assert_sections_running(core.turn(), point);
            let other = core.evaluate(s2, toy::demand(&others), Budget::unlimited());
            vec![(held, wanted), (other, others)]
        });
    }
}

/// Design 4: A reader of two waiting values, in N copies: w1_i costly over g1_i,
/// alike after the edit; w2_i costly over g2_i, changed by it; r_i over
/// [w1_i, w2_i]; p_i over [w1_i], the reader a demand added during the
/// walk brings. S1 demands every r_i and p_i. On S2, one request demands
/// every r_i and takes one turn, which leaves the costly sections running;
/// its demand is then replaced by every r_i and every p_i, which pulls each
/// w1_i; then the core runs to rest. At N copies: answers only, among them
/// each r_i's (δ asserts that r is not confirmed).
#[test]
fn a_reader_of_two_waiting_values() {
    for point in bench::SIZES {
        let n = point.n;
        let mut members = Vec::new();
        for i in 0..n {
            let (w1, w2) = (format!("wa{i}"), format!("wb{i}"));
            let g1 = toy::input(&format!("ga{i}"));
            members.push((w1.clone(), kinds::costly_alike(g1)));
            members.push((w2.clone(), kinds::costly(toy::input(&format!("gb{i}")))));
            members.push((format!("r{i}"), toy::cell_over([sib(&w1), sib(&w2)])));
            members.push((format!("p{i}"), toy::cell_over([sib(&w1)])));
        }
        let mut inputs = inputs_each("ga", n, |i| 10_000 * int(i) + 3000);
        inputs.extend(inputs_each("gb", n, |i| int(i) + 2));
        inputs.extend(r_inputs(members));
        let mut changed = inputs_each("ga", n, |i| 10_000 * int(i) + 3001);
        changed.extend(inputs_each("gb", n, |i| int(i) + 9000));
        let (readers, pullers) = (r_each("r", n), r_each("p", n));
        let first: Vec<Path> = [readers.clone(), pullers.clone()].concat();
        interleaved(point, inputs, &first, changed, |core, s2| {
            let request = core.evaluate(s2, toy::demand(&readers), Budget::unlimited());
            assert_sections_running(core.turn(), point);
            let wanted: Vec<Path> = [readers, pullers].concat();
            core.replace_demand(&request, Demand::of(wanted.iter().cloned()));
            vec![(request, wanted)]
        });
    }
}

/// A call over the N inputs `{prefix}0` … `{prefix}{N - 1}`, declaring one
/// child of `callee` over each, bound at "src".
fn declarer(prefix: &str, n: u64, callee: Declaration) -> (Declaration, (InputKey, Input)) {
    let mut site = toy::site(&[1], true, 0, callee);
    site.argument = String::from("src");
    let terms = (0..n).map(|i| toy::input(&format!("{prefix}{i}")));
    let calls = format!("{prefix}.calls");
    let call = toy::call(terms, toy::input(&calls));
    (call, toy::named(&calls, toy::Calls(vec![site])))
}

/// Design 5: N changed children of a declarer nobody demands, under a reader
/// that stays: a call d declaring N costly children, one over each of its
/// inputs e_i (10 + i, edited to 100,000 + i), so that each child's answer
/// changes and none is found in the store under another child's S1 key; a
/// demanded top over d. At N children.
fn changed_children(n: u64) -> Design {
    let (d, calls) = declarer("e", n, Declaration::new(Changing::ID));
    let members = vec![
        (String::from("d"), d),
        (String::from("top"), toy::cell_over([sib("d")])),
    ];
    let mut inputs = vec![calls];
    inputs.extend(inputs_each("e", n, |i| int(i) + 10));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("top")]],
        changed: inputs_each("e", n, |i| int(i) + 100_000),
        second: vec![r("top")],
    }
}

/// Design 5, at N children: answers as a fresh core's; touched 3N + 6,
/// within a constant per child of the plain walk's figure (2N + c), and no
/// child or declarer re-checked or resolved twice beyond that (the designs
/// file's row; PRD decision D4); each changed child runs its costly step
/// once.
#[test]
fn n_changed_children_of_a_declarer_nobody_demands() {
    let measured = bench::on_bench(&bench::SIZES, |at| changed_children(at.n));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    let touched = Meets(Grows(growth("3N", |at| 3 * at.n)));
    measured.expect("index entries touched", bench::touched, touched);
    let costly = |cost: &bench::Cost| cost.tally(Changing::ID);
    let n = growth("N", |at| at.n);
    measured.expect("sections of the costly kind", costly, Meets(Is(n)));
}

/// Design 6: N children of one declarer, changed, each answering alike:
/// a call d declaring N costly children, one over each of its inputs e_i
/// (3000 plus 10,000 i, edited by one), each answer coming out the same;
/// a demanded top over d. At N children.
fn children_alike(n: u64) -> Design {
    let (d, calls) = declarer("e", n, Declaration::new(Alike::ID));
    let members = vec![
        (String::from("d"), d),
        (String::from("top"), toy::cell_over([sib("d")])),
    ];
    let mut inputs = vec![calls];
    inputs.extend(inputs_each("e", n, |i| 10_000 * int(i) + 3000));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("top")]],
        changed: inputs_each("e", n, |i| 10_000 * int(i) + 3001),
        second: vec![r("top")],
    }
}

/// Design 6, at N children: answers as a fresh core's, and touched 3N + c,
/// pinned to leaf δ (task #12118): each child answering alike is re-checked
/// as the walk's turn, one entry per child more than main's 2N + c, which
/// δ brings back. The designs file expects main's test of a declarer to read the
/// declarer's earlier reads once per such child, about N squared over two
/// steps that no counter saw. Leaf β (task #11524) counts bookkeeping
/// steps and pins what main shows to the test of a declarer, task #11140,
/// which owns that cost: a multiple of N and one constant at every size
/// measured, the constant being the core's own bookkeeping as it drops and
/// prunes work, which leaf β itself changes. It is a measurement of main,
/// not a bound.
///
/// That expectation is not what this design does. Traced once in a scratch
/// build (task #11524's review), at N = 10, 100 and 1,000: the test of a
/// declarer (`Walk::decide`) runs twice at every size and examines two
/// recorded reads in all; the re-checks read again N + 7 recorded reads
/// in all (`Confirmer::check`, which no counter counts), N + 4 re-checks.
/// Nothing here is quadratic, counted or not.
///
/// The figure also counts the comparison filing makes of what an answer
/// filed again read with what the kept answer it replaces read: one step
/// for each read of either (`Index::file`).
///
/// Since keeping and letting go of kept entries became bookkeeping steps
/// (Leo's ruling of esc-11515-8, task #11515), and Leo's ruling of
/// 2026-12-23 (esc-11515-13, item 53) made this task count each kept
/// reader looked at and not raised as an answer it read is filed
/// (`Index::raise_readers`), the figure is 11N + 19, measured at N = 10,
/// 100 and 1,000: main's 10N + 17 and N + 2 more. N + 1 are those looks,
/// one at the declarer as each of the N children is filed again below it,
/// and one at top as the declarer is; one is the demand on top that S2's
/// first request gives S1's kept set as it takes it whole
/// (`Kept::with_demand`). Filing each answer again makes and forgets no
/// link and adds and takes no keeper, each reading what the kept answer
/// it replaces read, and no entry here is let go before it is confirmed.
/// The pin moves by that and no more; it stays a measurement, not a bound.
///
/// Under the rule (task #11515, Leo's ruling of 2026-12-25) the figure is
/// 15N + 29, measured at N = 10, 100 and 1,000: 4N more. Per child, 3 are
/// the steps that keep the demanded forest as the child, the walk's turn
/// and no root of demand, comes to be waited on by its declarer and that
/// wait is cut (`Demanded::added`, `Demanded::repair` and
/// `Demanded::unhang`), and 1 is a step of the walk. Making these costs
/// smaller is milestone #12947, after the cutover.
#[test]
fn n_children_of_one_declarer_changed_each_answering_alike() {
    let measured = bench::on_bench(&bench::SIZES, |at| children_alike(at.n));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    let touched = Pinned {
        shown: Grows(growth("3N", |at| 3 * at.n)),
        owner: Owner::Delta,
        then: "2N + c, the plain walk's figure",
    };
    measured.expect("index entries touched", bench::touched, touched);
    let pinned = Pinned {
        shown: Grows(growth("15N", |at| 15 * at.n)),
        owner: Owner::DeclarerTest,
        then: "Bookkeeping steps counted. Main's test of a declarer reads the declarer's \
               earlier reads once per such child, which is expected to cost about N squared \
               over two steps that no counter sees today",
    };
    measured.expect("bookkeeping steps", bench::bookkeeping, pinned);
}
