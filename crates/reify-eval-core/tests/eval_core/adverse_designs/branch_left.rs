//! Group B of the designs file, "A branch is left": on these, with leaf γ
//! (task #11515), no section starts and no body of another node starts, at
//! any size. In every row r = picker(detailed, arms) is demanded, arms/[1]
//! is an estimate, and one edit turns the picker to the estimate and
//! changes what the branch arms/[0] reads. Every test asserts no section,
//! on the core's count and on the costly kind's tally, and index entries
//! touched at the designs file's column "After γ".

use std::collections::BTreeMap;

use reify_eval_core::{Declaration, Input, InputKey, Kind, Step};

use super::bench::{
    self, Design, Expect, Figure, NONE, Point, at, chain, growth, inputs_each, int, pair, r,
    r_each, r_inputs, sib,
};
use super::branch::{arms, branch_members, deep_arms, leaving, picker_inputs, picker_members, src};
use super::kinds::{self, Changing, Element};
use crate::toy::{self, Call};

use Expect::Meets;
use Figure::{Grows, Is, Linear};

/// A design of one r over `arms` and `more_inputs`, r demanded in both
/// snapshots, edited by `changed`.
fn left_branch(
    arms: BTreeMap<Step, Declaration>,
    more_inputs: Vec<(InputKey, Input)>,
    changed: Vec<(InputKey, Input)>,
) -> Design {
    let mut inputs = picker_inputs(arms);
    inputs.extend(more_inputs);
    inputs.extend(r_inputs(picker_members("r")));
    Design {
        inputs,
        first: vec![vec![r("r")]],
        changed,
        second: vec![r("r")],
    }
}

/// No section starts, and none on the costly kind's tally: γ's figure for
/// every row of this group.
fn no_costly_run(measured: &bench::Measured) {
    measured.expect("sections started", bench::sections, Meets(Is(NONE)));
    let tally = |cost: &bench::Cost| cost.tally(Changing::ID);
    measured.expect("sections of the costly kind", tally, Meets(Is(NONE)));
}

/// S2: arms/[0] a chain of d cells over a costly node, at depth d. Depths
/// 1, 2 and 3 are scenario 1 of the PRD.
#[test]
fn s2_a_costly_node_under_a_chain_under_a_reader_that_leaves() {
    let design = |at: Point| left_branch(deep_arms(at.n), vec![src()], leaving());
    let measured = bench::on_bench(&[at(10), at(100), at(1000)], design);
    bench::cheap_parts(&measured, bench::NONE, bench::ONCE, bench::ONCE);
    no_costly_run(&measured);
    measured.expect("index entries touched", bench::touched, S2_TOUCHED);
}

/// S2's touched: 2d + 7, the designs file's figure plain and after γ
/// (main showed 3d + 7).
const S2_TOUCHED: Expect = Meets(Grows(growth("2d", |at| 2 * at.n)));

/// S2xN: the branch of depth M under N pickers r_i = a_i +
/// arms/[detailed], all demanded, at points (N, M).
fn s2_times_n(n: u64, m: u64) -> Design {
    let mut members = branch_members();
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

/// S2xN, at points (N, M): touched 2N + 2M + 5, the designs file's
/// figure after γ (main showed 3N + 3M + c). Bookkeeping steps are linear
/// in N and in M (the designs file's row).
#[test]
fn s2xn_n_demanded_readers_leave_one_deep_branch() {
    let points = [pair(10, 10), pair(100, 10), pair(100, 100), pair(1000, 100)];
    let measured = bench::on_bench(&points, |at| s2_times_n(at.n, at.m()));
    bench::cheap_parts(&measured, bench::NONE, bench::ONCE, bench::ONCE);
    let touched = Meets(Grows(growth("2N + 2M", |at| 2 * at.n + 2 * at.m())));
    no_costly_run(&measured);
    measured.expect("bookkeeping steps", bench::bookkeeping, Meets(Linear));
    measured.expect("index entries touched", bench::touched, touched);
}

/// LEFT-CHAIN: the branch of depth M under r, and a chain t_1 … t_K over
/// r; r and t_K demanded, at points (K, M).
fn left_chain(k: u64, m: u64) -> Design {
    let mut members = picker_members("r");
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

/// LEFT-CHAIN, at points (K, M): touched 2K + 2M + 7, the designs file's
/// figure after γ (main showed 3K + 3M + c). Bookkeeping steps are linear
/// in K and in M (`Figure::Linear`; the designs file's row has them
/// independent of K).
#[test]
fn left_chain_a_branch_left_then_k_entries_decided_one_at_a_time() {
    let points = [pair(10, 10), pair(100, 100), pair(1000, 100)];
    let measured = bench::on_bench(&points, |at| left_chain(at.n, at.m()));
    bench::cheap_parts(&measured, bench::NONE, bench::ONCE, bench::ONCE);
    let touched = Meets(Grows(growth("2K + 2M", |at| 2 * at.n + 2 * at.m())));
    no_costly_run(&measured);
    measured.expect("bookkeeping steps", bench::bookkeeping, Meets(Linear));
    measured.expect("index entries touched", bench::touched, touched);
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

/// DECLARED-big, at N calls: no section, and N call bodies, each dropped
/// before its costly step, the designs file's column after γ (main ran one
/// call body).
#[test]
fn declared_big_contract_example_7_s_shape() {
    let measured = bench::on_bench(&bench::SIZES, |at| declared(at.n));
    bench::cheap_parts(&measured, bench::NONE, bench::EACH, bench::EACH);
    let touched = Meets(Grows(growth("4N", |at| 4 * at.n)));
    no_costly_run(&measured);
    measured.expect("index entries touched", bench::touched, touched);
    let calls = |cost: &bench::Cost| cost.work.runs_of(Call::ID);
    let each_call = Meets(Is(growth("N", |at| at.n)));
    measured.expect("call bodies", calls, each_call);
}

/// COUNT-LEFT: arms/[0] reads a count and declares and reads that many
/// elements; the edit also raises the count by 10. At N elements: touched
/// N + 9 and no element body, the designs file's figures after γ (main
/// showed 2N + c touched).
#[test]
fn count_left_a_count_changes_under_a_branch_left() {
    let design = |at: Point| {
        let branch = kinds::elements(toy::input("count"));
        let count = vec![toy::named("count", int(at.n))];
        let changed = vec![toy::named("d", 1_i64), toy::named("count", int(at.n + 10))];
        left_branch(arms(branch, Vec::new()), count, changed)
    };
    let measured = bench::on_bench(&bench::SIZES, design);
    bench::cheap_parts(&measured, bench::NONE, bench::ONCE, bench::ONCE);
    no_costly_run(&measured);
    let touched = Meets(Grows(growth("N", |at| at.n)));
    measured.expect("index entries touched", bench::touched, touched);
    let elements = |cost: &bench::Cost| cost.work.runs_of(Element::ID);
    measured.expect("element bodies", elements, Meets(Is(NONE)));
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

/// STORE-N, at N nodes read: 2N + 12 touched and 2N + 11 store lookups,
/// with no body of the N nodes, the designs file's figures after γ. They
/// are the stated cost "A cheap part's reads are not bounded" (PRD
/// docs/prds/evaluation-core-one-cheap-look.md, 5.3). The N nodes are
/// answered from the store, not by a body, so the one cheap part nobody
/// came for is arms/[0]'s, set aside at its costly child: the counter does
/// not count a cheap part's store lookups (Q7).
#[test]
fn store_n_n_stored_reads_under_a_branch_left() {
    let measured = bench::on_bench(&bench::SIZES, |at| store_n(at.n));
    bench::cheap_parts(&measured, bench::NONE, bench::ONCE, bench::ONCE);
    no_costly_run(&measured);
    let twice_each = Meets(Grows(growth("2N", |at| 2 * at.n)));
    measured.expect("index entries touched", bench::touched, twice_each);
    let lookups = twice_each;
    measured.expect("store lookups", bench::lookups, lookups);
    let elements = |cost: &bench::Cost| cost.work.runs_of(Element::ID);
    measured.expect("element bodies", elements, Meets(Is(NONE)));
}
