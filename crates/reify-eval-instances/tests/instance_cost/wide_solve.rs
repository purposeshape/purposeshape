//! What one real solve over M joined unknowns takes, in elapsed time: the
//! instance's `problem`, which lists what each unknown can affect, and then
//! the first unknown's cell, which waits on the whole solve. The time inside
//! a kind's body shows in no counter of the core, so the store lookups are
//! printed beside it. No figure is asserted: a wall-clock figure never
//! belongs in a merge gate, so every test here is `#[ignore]`d, and what
//! the bodies' work may grow by is held by the unit tests that count its
//! steps (`relation_steps`). On a busy host elapsed time was seen to be over
//! ten times what the thread ran, so read a growth from several runs. By
//! hand:
//!
//! ```text
//! cargo test -p reify-eval-instances --test instance_cost wide_solve -- --ignored --nocapture --test-threads=1
//! ```

use std::path::Path;
use std::time::Instant;

use reify_core::{DefinitionName, PathName};
use reify_eval_instances::{Host, HostAnswer, Loaded, MemberKinds, Registration, Settings};
use reify_eval_solve::ReferenceCandidates;
use reify_eval_source::compile_entry;
use reify_ir::Value;

use crate::models::path;

/// The members of a chain: `m` whole-number unknowns `n0`, `n1` and on,
/// each less than the next.
fn chain(m: usize) -> String {
    let unknowns: String = (0..m)
        .map(|i| format!("  let n{i} : Int = auto\n"))
        .collect();
    let links: String = (1..m)
        .map(|i| format!("  constraint n{} < n{i}\n", i - 1))
        .collect();
    unknowns + &links
}

/// An objective that adds the sum of the chain's `m` unknowns `m` times
/// over, each time scaled. A constant factor is distributed over a sum, so
/// it has `m` squared terms, each of one unknown.
fn dense_terms(m: usize) -> String {
    let joined = |parts: Vec<String>| parts.join(" + ");
    let sum = joined((0..m).map(|i| format!("n{i}")).collect());
    let terms = joined((1..=m).map(|k| format!("s * {k}")).collect());
    format!("  let s = {sum}\n  minimize {terms}\n")
}

/// The head of the table [`print_row`] prints rows of.
const TABLE_HEAD: &str = "| shape | M | problem ms | store lookups | n0 ms | store lookups |\n\
                          |---|---:|---:|---:|---:|---:|";

/// Prints what an `Asm` of `members`, whose chain holds `m` unknowns, takes,
/// each unknown with the one candidate that solves the chain.
fn print_row(shape: &str, m: usize, members: &str) {
    let source = format!("structure def Asm {{\n{members}}}\n");
    let definitions = compile_entry(Path::new("/nonexistent/wide-solve.ri"), &source)
        .unwrap_or_else(|refusal| panic!("the second output lowers {shape} at M={m}: {refusal:?}"))
        .definitions;
    let candidates = (0..m).map(|i| {
        let value = i64::try_from(i).expect("a small count");
        (path(&format!("Asm.n{i}")), vec![Value::Int(value)])
    });
    let inputs = ReferenceCandidates::new(candidates)
        .expect("one list for each unknown, all whole numbers")
        .snapshot_inputs();
    let mut host = Host::with_registration(reify_eval_solve::kinds(Registration::new()));
    let loaded = host.load_with_inputs(
        &definitions,
        &reify_eval_solve::with_solves(MemberKinds::built()),
        &[DefinitionName::new(
            None,
            PathName::new("Asm").expect("an identifier"),
        )],
        &Settings::default(),
        &inputs,
    );
    let (_, problem) = timed(&mut host, &loaded, "Asm/problem");
    let (first, solve) = timed(&mut host, &loaded, "Asm.n0");
    assert_eq!(
        first,
        HostAnswer::Value(Value::Int(0)),
        "{shape} at M={m} is solved, so its row is a figure of a solve"
    );
    println!("| {shape} | {m} | {problem} | {solve} |");
}

/// What `host` answers at `at`, and the milliseconds and the store lookups
/// it took, as two cells of a row.
fn timed(host: &mut Host, loaded: &Loaded, at: &str) -> (HostAnswer, String) {
    let at = path(at);
    let before = host.counts().store_lookups;
    let start = Instant::now();
    let answer = host.answer(loaded, &at);
    let elapsed = start.elapsed();
    let lookups = host.counts().store_lookups - before;
    let answer = answer.unwrap_or_else(|error| panic!("`{at}` can be asked: {error:?}"));
    let milliseconds = elapsed.as_secs_f64() * 1e3;
    (answer, format!("{milliseconds:.0} | {lookups}"))
}

#[test]
#[ignore = "a wall-clock figure, printed: run by hand"]
fn a_chain_of_unknowns() {
    println!("{TABLE_HEAD}");
    for m in [100, 200, 400] {
        print_row("chain", m, &chain(m));
    }
}

#[test]
#[ignore = "a wall-clock figure, printed: run by hand"]
fn a_chain_under_an_objective_of_m_squared_terms() {
    println!("{TABLE_HEAD}");
    for m in [25, 50, 100] {
        print_row("dense terms", m, &(chain(m) + &dense_terms(m)));
    }
}
