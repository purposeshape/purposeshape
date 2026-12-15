//! Group B of the designs file, "A branch is left": on these, once leaf γ
//! lands, no section starts and no body of another node starts, at any
//! size. In every row r = picker(detailed, arms) is demanded, arms/[1] is
//! an estimate, and one edit turns the picker to the estimate and changes
//! what the branch arms/[0] reads. Main applies the reader-first rule one
//! read deep, so it is expected to run what lies deeper in the branch;
//! these figures were never measured on main, and each test pins what main
//! shows, owned by leaf γ.

use std::collections::BTreeMap;

use reify_eval_core::{Binding, Declaration, Input, InputKey, Kind, Step};

use super::bench::{
    self, Design, Expect, Figure, Kinds, NONE, Owner, Point, at, chain, growth, inputs_each, int,
    pair, r, r_each, r_inputs, sib,
};
use super::kinds::{self, Changing, Element};
use crate::toy::{self, Call, Members};

use Expect::{Meets, Pinned};
use Figure::{Grows, Is};

/// What γ brings every costly count of this group to.
const NO_SECTION: &str = "0 sections: no section starts and no body of another node starts";

/// The inputs of the picker's side: d = 0, so that S1's r reads the
/// branch, the estimate est = 3, and the arms.
pub(super) fn picker_inputs(arms: BTreeMap<Step, Declaration>) -> Vec<(InputKey, Input)> {
    vec![
        toy::named("d", 0_i64),
        toy::named("est", 3_i64),
        toy::named("arms.members", Members(arms)),
    ]
}

/// detailed over d, the arms, and r = picker(detailed, arms), as members
/// of R.
fn picker_members() -> Vec<(String, Declaration)> {
    vec![
        (String::from("detailed"), toy::cell(&["d"])),
        (String::from("arms"), toy::scope("arms.members")),
        (String::from("r"), toy::picker(sib("detailed"), sib("arms"))),
    ]
}

/// arms/[0] `branch` and arms/[1] the estimate, beside `more`.
fn arms(branch: Declaration, more: Vec<(Step, Declaration)>) -> BTreeMap<Step, Declaration> {
    let mut arms = BTreeMap::from([
        (Step::index(0), branch),
        (Step::index(1), toy::cell(&["est"])),
    ]);
    arms.extend(more);
    arms
}

/// The arms with a costly node over the input src `depth` reads below r:
/// arms/[0] is the costly node itself at depth 1; deeper, arms/[0] is a
/// cell over arms/via1, each via a cell over the next, and the last over
/// arms/costly.
pub(super) fn deep_arms(depth: u64) -> BTreeMap<Step, Declaration> {
    assert!(depth >= 1, "the costly node lies at least one read below r");
    let mut way_down = vec![Step::index(0)];
    way_down.extend((1..depth - 1).map(|at| Step::named(format!("via{at}"))));
    if depth > 1 {
        way_down.push(Step::named("costly"));
    }
    let mut arms = BTreeMap::from([(Step::index(1), toy::cell(&["est"]))]);
    for pair in way_down.windows(2) {
        arms.insert(
            pair[0].clone(),
            toy::cell_over([Binding::Declarer(vec![pair[1].clone()])]),
        );
    }
    let bottom = way_down.last().expect("arms/[0] at least").clone();
    arms.insert(bottom, kinds::costly(toy::input("src")));
    arms
}

/// The edit that turns r away from the branch, d := 1, and changes what
/// the costly node reads, src := 19 (from 2).
pub(super) fn leaving() -> Vec<(InputKey, Input)> {
    vec![toy::named("d", 1_i64), toy::named("src", 19_i64)]
}

/// The costly node's source, src = 2.
pub(super) fn src() -> (InputKey, Input) {
    toy::named("src", 2_i64)
}

/// A design of one r over `arms` and `more_inputs`, r demanded in both
/// snapshots, edited by `changed`.
fn left_branch(
    arms: BTreeMap<Step, Declaration>,
    more_inputs: Vec<(InputKey, Input)>,
    changed: Vec<(InputKey, Input)>,
) -> Design {
    let mut inputs = picker_inputs(arms);
    inputs.extend(more_inputs);
    inputs.extend(r_inputs(picker_members()));
    Design {
        inputs,
        first: vec![vec![r("r")]],
        changed,
        second: vec![r("r")],
    }
}

/// `design` at each of `points` on the bench's core: the entries touched
/// hold `touched`, and the sections started and the costly kind's tally
/// hold `costly`.
fn measured(points: &[Point], design: impl Fn(Point) -> Design) -> bench::Measured {
    bench::measured(&Kinds::BENCH, points, design)
}

/// Sections and the costly tally, where main runs the costly part
/// `runs(point)` times.
fn costly_runs(measured: &bench::Measured, runs: bench::Growth) {
    let pinned = Pinned {
        shown: Is(runs),
        owner: Owner::Gamma,
        then: NO_SECTION,
    };
    measured.expect("sections started", bench::sections, pinned);
    let tally = |cost: &bench::Cost| cost.tally(Changing::ID);
    measured.expect("sections of the costly kind", tally, pinned);
}

/// No section starts, and none on the costly kind's tally: γ's figure,
/// which main already meets here.
fn no_costly_run(measured: &bench::Measured) {
    measured.expect("sections started", bench::sections, Meets(Is(NONE)));
    let tally = |cost: &bench::Cost| cost.tally(Changing::ID);
    measured.expect("sections of the costly kind", tally, Meets(Is(NONE)));
}

/// One costly run.
const ONCE: bench::Growth = growth("1", |_| 1);

/// S2: arms/[0] a chain of d cells over a costly node, at depth d. Depths
/// 1, 2 and 3 are scenario 1 of the PRD.
#[test]
fn s2_a_costly_node_under_a_chain_under_a_reader_that_leaves() {
    let design = |at: Point| left_branch(deep_arms(at.n), vec![src()], leaving());
    let measured = measured(&[at(10), at(100), at(1000)], design);
    measured.expect("index entries touched", bench::touched, S2_TOUCHED);
    costly_runs(&measured, ONCE);
}

/// S2's touched: main shows 3d + 7, where the designs file has 2d + 7
/// plain and after γ.
const S2_TOUCHED: Expect = Pinned {
    shown: Grows(growth("3d", |at| 3 * at.n)),
    owner: Owner::Gamma,
    then: "2d + 7, 0 sections, 1 body dropped before a costly step that nobody came for",
};

/// S2xN: the branch of depth M under N pickers r_i = a_i +
/// arms/[detailed], all demanded, at points (N, M).
fn s2_times_n(n: u64, m: u64) -> Design {
    let mut members = vec![
        (String::from("detailed"), toy::cell(&["d"])),
        (String::from("arms"), toy::scope("arms.members")),
    ];
    for i in 0..n {
        let picker =
            toy::picker(sib("detailed"), sib("arms")).bind("0", toy::input(&format!("a{i}")));
        members.push((format!("r{i}"), picker));
    }
    let mut inputs = picker_inputs(deep_arms(m));
    inputs.push(src());
    inputs.extend(inputs_each("a", n, int));
    inputs.extend(r_inputs(members));
    let demand = r_each("r", n);
    Design {
        inputs,
        first: vec![demand.clone()],
        changed: leaving(),
        second: demand,
    }
}

/// S2xN, at points (N, M).
#[test]
fn s2xn_n_demanded_readers_leave_one_deep_branch() {
    let points = [pair(10, 10), pair(100, 10), pair(100, 100), pair(1000, 100)];
    let measured = measured(&points, |at| s2_times_n(at.n, at.m()));
    let touched = Pinned {
        shown: Grows(growth("3N + 3M", |at| 3 * at.n + 3 * at.m())),
        owner: Owner::Gamma,
        then: "2N + 2M + 5, 0 sections; bookkeeping steps linear in N and in M",
    };
    measured.expect("index entries touched", bench::touched, touched);
    costly_runs(&measured, ONCE);
}

/// LEFT-CHAIN: the branch of depth M under r, and a chain t_1 … t_K over
/// r; r and t_K demanded, at points (K, M).
fn left_chain(k: u64, m: u64) -> Design {
    let mut members = picker_members();
    members.extend(chain("t", k, toy::cell_over([sib("r")])));
    let mut inputs = picker_inputs(deep_arms(m));
    inputs.push(src());
    inputs.extend(r_inputs(members));
    let demand = vec![r("r"), r(&format!("t{k}"))];
    Design {
        inputs,
        first: vec![demand.clone()],
        changed: leaving(),
        second: demand,
    }
}

/// LEFT-CHAIN, at points (K, M).
#[test]
fn left_chain_a_branch_left_then_k_entries_decided_one_at_a_time() {
    let points = [pair(10, 10), pair(100, 100), pair(1000, 100)];
    let measured = measured(&points, |at| left_chain(at.n, at.m()));
    let touched = Pinned {
        shown: Grows(growth("3K + 3M", |at| 3 * at.n + 3 * at.m())),
        owner: Owner::Gamma,
        then: "2K + 2M + 7; bookkeeping steps independent of K and linear in M",
    };
    measured.expect("index entries touched", bench::touched, touched);
    costly_runs(&measured, ONCE);
}

/// DECLARED-big, EX7-S (contract Example 7's shape): arms/[0] a cell over
/// N calls L_i over [lsrc, a_i], each declaring a costly child over its
/// own input and reading it; the edit also changes the calls' source,
/// lsrc := 50,000 (from 2). At N calls.
fn declared(n: u64) -> Design {
    let mut site = toy::site(&[1], false, 0, Declaration::new(Changing::ID));
    site.argument = String::from("src");
    let calls: Vec<String> = (0..n).map(|i| format!("L{i}")).collect();
    let more = calls.iter().enumerate().map(|(i, call)| {
        let terms = [toy::input("lsrc"), toy::input(&format!("a{i}"))];
        (
            Step::named(call.as_str()),
            toy::call(terms, toy::input("calls")),
        )
    });
    let branch = toy::cell_over(calls.iter().map(|call| sib(call)));
    let mut more_inputs = vec![
        toy::named("lsrc", 2_i64),
        toy::named("calls", toy::Calls(vec![site])),
    ];
    more_inputs.extend(inputs_each("a", n, int));
    let changed = vec![toy::named("d", 1_i64), toy::named("lsrc", 50_000_i64)];
    left_branch(arms(branch, more.collect()), more_inputs, changed)
}

/// DECLARED-big, at N calls.
#[test]
fn declared_big_contract_example_7_s_shape() {
    let measured = measured(&bench::SIZES, |at| declared(at.n));
    let touched = Meets(Grows(growth("4N", |at| 4 * at.n)));
    measured.expect("index entries touched", bench::touched, touched);
    costly_runs(&measured, ONCE);
    let calls = |cost: &bench::Cost| cost.work.runs_of(Call::ID);
    let pinned = Pinned {
        shown: Is(ONCE),
        owner: Owner::Gamma,
        then: "N call bodies dropped before a costly step",
    };
    measured.expect("call bodies", calls, pinned);
}

/// COUNT-LEFT: arms/[0] reads a count and declares and reads that many
/// elements; the edit also raises the count by 10. At N elements.
#[test]
fn count_left_a_count_changes_under_a_branch_left() {
    let design = |at: Point| {
        let branch = kinds::elements(toy::input("count"));
        let count = vec![toy::named("count", int(at.n))];
        let changed = vec![toy::named("d", 1_i64), toy::named("count", int(at.n + 10))];
        left_branch(arms(branch, Vec::new()), count, changed)
    };
    let measured = measured(&bench::SIZES, design);
    let touched = Pinned {
        shown: Grows(growth("2N", |at| 2 * at.n)),
        owner: Owner::Gamma,
        then: "N + 9, 0 element bodies",
    };
    measured.expect("index entries touched", bench::touched, touched);
    let elements = |cost: &bench::Cost| cost.work.runs_of(Element::ID);
    measured.expect("element bodies", elements, Meets(Is(NONE)));
    no_costly_run(&measured);
}

/// STORE-N: arms/[0] a gather reading N nodes found in the store and not
/// inherited, then a costly child; the edit also changes which nodes it
/// reads. The pool holds A_i and B_i, each an element over the input e_i =
/// 7 i + 1, so that A_i and B_i share a store key and no two i do. At N
/// nodes read.
fn store_n(n: u64) -> Design {
    let mut pool = Vec::new();
    for i in 0..n {
        let e = toy::input(&format!("e{i}"));
        pool.push((format!("A{i}"), kinds::element(e.clone())));
        pool.push((format!("B{i}"), kinds::element(e)));
    }
    let pool = toy::members(pool.iter().map(|(name, at)| (name.as_str(), at.clone())));
    let branch = kinds::gather(toy::input("which"), toy::input("gn"), sib("pool"));
    let more = vec![(Step::named("pool"), toy::scope("pool.members"))];
    let mut more_inputs = vec![
        toy::named("which", 0_i64),
        toy::named("gn", int(n)),
        toy::named("pool.members", pool),
    ];
    more_inputs.extend(inputs_each("e", n, |i| 7 * int(i) + 1));
    let changed = vec![toy::named("d", 1_i64), toy::named("which", 1_i64)];
    left_branch(arms(branch, more), more_inputs, changed)
}

/// STORE-N, at N nodes read: pins the stated cost, one cheap part's reads
/// are not bounded.
#[test]
fn store_n_n_stored_reads_under_a_branch_left() {
    let measured = measured(&bench::SIZES, |at| store_n(at.n));
    let touched = Pinned {
        shown: Grows(growth("N", |at| at.n)),
        owner: Owner::Gamma,
        then: "2N + 12 touched and 2N + 11 lookups, 0 costly runs, no body of the N nodes",
    };
    measured.expect("index entries touched", bench::touched, touched);
    let lookups = Pinned {
        shown: Grows(NONE),
        owner: Owner::Gamma,
        then: "2N + 11 store lookups",
    };
    measured.expect("store lookups", bench::lookups, lookups);
    no_costly_run(&measured);
    let elements = |cost: &bench::Cost| cost.work.runs_of(Element::ID);
    measured.expect("element bodies", elements, Meets(Is(NONE)));
}
