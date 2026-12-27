//! Group C of the designs file, "A costly value waits, and its reader
//! comes for it": here the rule costs more than the plain walk. Each test
//! pins the figure the designs file's column "After γ" gives, owned by
//! leaf δ (task #12118), and names in `then` δ's target (leaf δ then flips
//! it). The sections started and the costly kind's runs are pinned as γ
//! shows them, owned by δ too: no later column gives an exact figure for
//! them here. S7q-big is a control, whose constants alone were to differ
//! between the leaves: its figures are owned by leaf ε (task #10926).

use reify_eval_core::{Declaration, Input, InputKey, Kind, KindId, Path};

use super::bench::{
    self, AS_GAMMA_SHOWS, Design, Expect, Figure, Growth, ONCE, Owner, Point, chain, growth,
    inputs_each, int, r, r_each, r_inputs, sib,
};
use super::kinds::{self, Alike, Changing};
use crate::toy;

use Expect::Pinned;
use Figure::Grows;

/// The sizes of the designs with chains of thirty: the designs file's
/// 100 / 1,000 / 10,000 lowered fiftyfold, since each value lies under
/// thirty cells (as group A's MANY at d = 30).
const UNDER_THIRTY: [Point; 3] = [bench::at(2), bench::at(20), bench::at(200)];

/// CHG-K's sizes at d = 30, half of `UNDER_THIRTY`: every one of the K
/// times thirty cells runs again, and at `UNDER_THIRTY` the test took
/// 14.6 s alone in the dev profile.
const CHANGING_UNDER_THIRTY: [Point; 3] = [bench::at(1), bench::at(10), bench::at(100)];

/// The costly node over the input `src`: its answer alike after the edit,
/// or changed.
fn costly_over(src: &str, alike: bool) -> Declaration {
    match alike {
        true => kinds::costly_alike(toy::input(src)),
        false => kinds::costly(toy::input(src)),
    }
}

/// The kind of `costly_over`.
fn costly_kind(alike: bool) -> KindId {
    match alike {
        true => Alike::ID,
        false => Changing::ID,
    }
}

/// Touched pinned at `shown`, γ's figure, owned by `owner`, which brings it
/// to `then`.
fn touched(measured: &bench::Measured, shown: Growth, owner: Owner, then: &'static str) {
    let pinned = Pinned {
        shown: Grows(shown),
        owner,
        then,
    };
    measured.expect("index entries touched", bench::touched, pinned);
}

/// Touched pinned at `shown`, γ's figure, owned by leaf δ, which flips it
/// to the target `then` names.
fn touched_then_delta(measured: &bench::Measured, shown: Growth, then: &'static str) {
    touched(measured, shown, Owner::Delta, then);
}

/// Sections started and the costly kind's tally, where γ runs the costly
/// part `runs` times; pinned as γ shows them to `owner`.
fn costly_runs(measured: &bench::Measured, alike: bool, runs: Growth, owner: Owner) {
    let kind = costly_kind(alike);
    bench::costly_runs(measured, kind, runs, owner, AS_GAMMA_SHOWS);
}

/// K costly runs.
const K_RUNS: Growth = growth("K", |at| at.n);

/// SAME-N and CHG-N: v costly over g (3000, edited to 3001); N parts over
/// [v, a_i]; a total over the parts, the only demand of S1 and S2.
fn one_value_read_by_n(n: u64, alike: bool) -> Design {
    let mut members = vec![(String::from("v"), costly_over("g", alike))];
    for i in 0..n {
        let part = toy::cell_over([sib("v"), toy::input(&format!("a{i}"))]);
        members.push((format!("p{i}"), part));
    }
    let total = toy::cell_over((0..n).map(|i| sib(&format!("p{i}"))));
    members.push((String::from("total"), total));
    let mut inputs = vec![toy::named("g", 3000_i64)];
    inputs.extend(inputs_each("a", n, int));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("total")]],
        changed: vec![toy::named("g", 3001_i64)],
        second: vec![r("total")],
    }
}

/// SAME-N, at N readers: v's answer alike. γ's figure is 2N + 5, v's
/// cheap part run twice (the designs file; main showed 4 at every N, the
/// plain walk's 3 plus one).
#[test]
fn same_n_n_readers_of_one_costly_value_its_answer_alike() {
    let measured = bench::on_bench(&bench::SIZES, |at| one_value_read_by_n(at.n, true));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    let then = "N + c, the target of δ";
    touched_then_delta(&measured, growth("2N", |at| 2 * at.n), then);
    costly_runs(&measured, true, ONCE, Owner::Delta);
}

/// The growth main shows on CHG-N and on S1-big: 3N, where the plain walk
/// is 2N + 5.
const THREE_N: Growth = growth("3N", |at| 3 * at.n);

/// What δ brings CHG-N and S1-big to, from γ's 3N + 6.
const CHG_N_THEN: &str = "2N + c, the target of δ";

/// CHG-N, at N readers: v's answer changed. γ's figure is 3N + 6, as main
/// showed.
#[test]
fn chg_n_n_readers_of_one_costly_value_its_answer_changed() {
    let measured = bench::on_bench(&bench::SIZES, |at| one_value_read_by_n(at.n, false));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    touched_then_delta(&measured, THREE_N, CHG_N_THEN);
    costly_runs(&measured, false, ONCE, Owner::Delta);
}

/// S1-big, the row's second form: S1 of group A with h costly over g
/// itself, so that its answer changes with g (30, edited to 31). N parts
/// over [h, a_i]; a total over the parts read last to first; S1 demands
/// every part and the total, S2 the total. At N parts.
fn s1_big(n: u64) -> Design {
    let mut members = vec![(String::from("h"), kinds::costly(toy::input("g")))];
    for i in 0..n {
        let part = toy::cell_over([sib("h"), toy::input(&format!("a{i}"))]);
        members.push((format!("p{i}"), part));
    }
    let total = toy::cell_over((0..n).rev().map(|i| sib(&format!("p{i}"))));
    members.push((String::from("total"), total));
    let mut inputs = vec![toy::named("g", 30_i64)];
    inputs.extend(inputs_each("a", n, int));
    inputs.extend(r_inputs(members));
    let mut first: Vec<Path> = r_each("p", n);
    first.push(r("total"));
    Design {
        inputs,
        first: vec![first],
        changed: vec![toy::named("g", 31_i64)],
        second: vec![r("total")],
    }
}

/// S1-big, at N parts.
#[test]
fn s1_big_a_fan_out_over_a_costly_value_its_answer_changed() {
    let measured = bench::on_bench(&bench::SIZES, |at| s1_big(at.n));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    touched_then_delta(&measured, THREE_N, CHG_N_THEN);
    costly_runs(&measured, false, ONCE, Owner::Delta);
}

/// SAME-K and CHG-K: K costly values v_j over g_j = 10,000 j + 3000
/// (edited by one, so that g_j / 100 stays alike), each under a chain of
/// depth d whose level l above the first reads [the level below, lvl_l =
/// 10^7 (l - 1)], so that no two cells read equal contents; one top over
/// every chain's top, the only demand; every g_j edited at once.
fn k_values_under_chains(k: u64, d: u64, alike: bool) -> Design {
    let mut members = Vec::new();
    for j in 0..k {
        let v = format!("v{j}");
        members.push((v.clone(), costly_over(&format!("g{j}"), alike)));
        let mut cells = chain(&format!("m{j}_"), d, toy::cell_over([sib(&v)]));
        for (l, (_, cell)) in (1..).zip(cells.iter_mut()).skip(1) {
            let terms = [
                sib(&format!("m{j}_{}", l - 1)),
                toy::input(&format!("lvl{l}")),
            ];
            *cell = toy::cell_over(terms);
        }
        members.extend(cells);
    }
    let tops = (0..k).map(|j| sib(&format!("m{j}_{d}")));
    members.push((String::from("top"), toy::cell_over(tops)));
    let mut inputs: Vec<(InputKey, Input)> = inputs_each("g", k, |j| 10_000 * int(j) + 3000);
    inputs.extend((2..=d).map(|l| toy::named(&format!("lvl{l}"), 10_000_000 * int(l - 1))));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("top")]],
        changed: inputs_each("g", k, |j| 10_000 * int(j) + 3001),
        second: vec![r("top")],
    }
}

/// What δ brings SAME-K to, from γ's K(2d + 3) + 2 with 2K body runs.
const SAME_K_THEN: &str = "K(d + c), the target of δ";

/// SAME-K at d = 3, at K values: γ's figure K(2d + 3) + 2 is 9K + 2 here
/// (main showed 3K + 1, the plain walk 2K + 1).
#[test]
fn same_k_k_costly_values_alike_under_chains_of_three() {
    let measured = bench::on_bench(&bench::SIZES, |at| k_values_under_chains(at.n, 3, true));
    bench::cheap_parts(&measured, bench::EACH, bench::NONE, bench::EACH);
    touched_then_delta(&measured, growth("9K", |at| 9 * at.n), SAME_K_THEN);
    costly_runs(&measured, true, K_RUNS, Owner::Delta);
}

/// SAME-K at d = 30, at K values: γ's figure K(2d + 3) + 2 is 63K + 2
/// here.
#[test]
fn same_k_k_costly_values_alike_under_chains_of_thirty() {
    let measured = bench::on_bench(&UNDER_THIRTY, |at| k_values_under_chains(at.n, 30, true));
    bench::cheap_parts(&measured, bench::EACH, bench::NONE, bench::EACH);
    touched_then_delta(&measured, growth("63K", |at| 63 * at.n), SAME_K_THEN);
    costly_runs(&measured, true, K_RUNS, Owner::Delta);
}

/// CHG-K at d = 3, at K values: 12K + 3, γ's figure, as main showed,
/// where the plain walk is 8K + 3.
#[test]
fn chg_k_k_costly_values_changed_under_chains_of_three() {
    let measured = bench::on_bench(&bench::SIZES, |at| k_values_under_chains(at.n, 3, false));
    bench::cheap_parts(&measured, bench::EACH, bench::NONE, bench::EACH);
    let then = "the plain figure (8K + 3) plus c per value, the target of δ";
    touched_then_delta(&measured, growth("12K", |at| 12 * at.n), then);
    costly_runs(&measured, false, K_RUNS, Owner::Delta);
}

/// CHG-K at d = 30, at K values: 93K + 3, γ's figure, as main showed,
/// where the plain walk is 62K + 3.
#[test]
fn chg_k_k_costly_values_changed_under_chains_of_thirty() {
    let measured = bench::on_bench(&CHANGING_UNDER_THIRTY, |at| {
        k_values_under_chains(at.n, 30, false)
    });
    bench::cheap_parts(&measured, bench::EACH, bench::NONE, bench::EACH);
    let then = "the plain figure (62K + 3) plus c per value, the target of δ";
    touched_then_delta(&measured, growth("93K", |at| 93 * at.n), then);
    costly_runs(&measured, false, K_RUNS, Owner::Delta);
}

/// S7q-big: S7 of group A, q read first, with h costly over g itself, so
/// that its answer changes with g (30, edited to 31): q a clean chain of
/// three over the input u; N parts over [q, h, a_i], all demanded. At N
/// parts.
fn s7q_big(n: u64) -> Design {
    let mut members = vec![
        (String::from("h"), kinds::costly(toy::input("g"))),
        (String::from("q0"), toy::cell(&["u"])),
        (String::from("q1"), toy::cell_over([sib("q0")])),
        (String::from("q"), toy::cell_over([sib("q1")])),
    ];
    for i in 0..n {
        let terms = [sib("q"), sib("h"), toy::input(&format!("a{i}"))];
        members.push((format!("p{i}"), toy::cell_over(terms)));
    }
    let mut inputs = vec![toy::named("g", 30_i64), toy::named("u", 5_i64)];
    inputs.extend(inputs_each("a", n, int));
    inputs.extend(r_inputs(members));
    let parts = r_each("p", n);
    Design {
        inputs,
        first: vec![parts.clone()],
        changed: vec![toy::named("g", 31_i64)],
        second: parts,
    }
}

/// S7q-big, at N parts: a control, 2N + 6 plain and 2N + 7 after γ (main
/// showed 3N + 6, one more entry per part, as on S7 of group A, the defect
/// Leo ruled on 2026-12-15). Pinned at γ's figure to leaf ε, which brings
/// it back to the plain figure.
#[test]
fn s7q_big_parts_over_a_clean_chain_and_a_costly_value() {
    let measured = bench::on_bench(&bench::SIZES, |at| s7q_big(at.n));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    let then = "2N + 6, the plain figure";
    touched(&measured, growth("2N", |at| 2 * at.n), Owner::Epsilon, then);
    costly_runs(&measured, false, ONCE, Owner::Epsilon);
}
