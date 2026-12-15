//! Group C of the designs file, "A costly value waits, and its reader
//! comes for it": here the rule costs more than the plain walk. On main
//! nothing waits, so the "Plain" column is the nearest guide; each test
//! pins main's figure with leaf γ, which re-pins it, and names in `then`
//! the figure γ brings and δ's target (leaf δ then flips it). S7q-big is a
//! control: its constants alone differ between the leaves.

use reify_eval_core::{Declaration, Input, InputKey, Kind};

use super::bench::{
    self, Design, Expect, Figure, Growth, Kinds, Owner, Point, at, chain, growth, inputs_each, int,
    r, r_each, r_inputs, sib,
};
use super::kinds::{self, Alike, Changing};
use crate::toy;

use Expect::{Meets, Pinned};
use Figure::{Grows, Is};

/// The costly node over `src`: its answer alike after the edit, or changed.
fn costly_over(src: &str, alike: bool) -> Declaration {
    match alike {
        true => kinds::costly_alike(toy::input(src)),
        false => kinds::costly(toy::input(src)),
    }
}

/// The kind of `costly_over`.
fn costly_kind(alike: bool) -> reify_eval_core::KindId {
    match alike {
        true => Alike::ID,
        false => Changing::ID,
    }
}

/// Sections started and the costly kind's tally, where main runs the
/// costly part `runs` times; pinned to γ, which re-pins them.
fn costly_runs(measured: &bench::Measured, alike: bool, runs: Growth, then: &'static str) {
    let pinned = Pinned {
        shown: Is(runs),
        owner: Owner::Gamma,
        then,
    };
    measured.expect("sections started", bench::sections, pinned);
    let kind = costly_kind(alike);
    measured.expect("sections of the costly kind", |cost| cost.tally(kind), pinned);
}

/// SAME-N and CHG-N: v costly over g (3000, edited to 3001); N parts over
/// [v, a_i]; a demanded total over the parts.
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

/// One costly run.
const ONCE: Growth = growth("1", |_| 1);

/// SAME-N, at N readers: v's answer alike.
#[test]
fn same_n_n_readers_of_one_costly_value_its_answer_alike() {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at| {
        one_value_read_by_n(at.n, true)
    });
    let pinned = Pinned {
        shown: Grows(bench::NONE),
        owner: Owner::Gamma,
        then: "2N + 5 after γ (v's cheap part twice), N + c the target of δ (#12118)",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, true, ONCE, "v's cheap part twice after γ");
}

/// CHG-N, S1-big, at N readers: v's answer changed.
#[test]
fn chg_n_n_readers_of_one_costly_value_its_answer_changed() {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at| {
        one_value_read_by_n(at.n, false)
    });
    let pinned = Pinned {
        shown: Grows(growth("2N", |at| 2 * at.n)),
        owner: Owner::Gamma,
        then: "3N + 6 after γ, 2N + c the target of δ (#12118)",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, false, ONCE, "as main shows; γ re-pins");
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
            let terms = [sib(&format!("m{j}_{}", l - 1)), toy::input(&format!("lvl{l}"))];
            *cell = toy::cell_over(terms);
        }
        members.extend(cells);
    }
    let tops = (0..k).map(|j| sib(&format!("m{j}_{d}")));
    members.push((String::from("top"), toy::cell_over(tops)));
    let mut inputs = inputs_each("g", k, |j| 10_000 * int(j) + 3000);
    inputs.extend((2..=d).map(|l| toy::named(&format!("lvl{l}"), 10_000_000 * int(l - 1))));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("top")]],
        changed: inputs_each("g", k, |j| 10_000 * int(j) + 3001),
        second: vec![r("top")],
    }
}

/// K costly runs.
const K_RUNS: Growth = growth("K", |at| at.n);

/// SAME-K at d = 3, at K values.
#[test]
fn same_k_k_costly_values_alike_under_chains_of_three() {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at| {
        k_values_under_chains(at.n, 3, true)
    });
    let pinned = Pinned {
        shown: Grows(growth("2K", |at| 2 * at.n)),
        owner: Owner::Gamma,
        then: "K(2d + 3) + 2 after γ, K(d + c) the target of δ (#12118)",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, true, K_RUNS, "2K body runs after γ");
}

/// SAME-K at d = 30, at K values.
#[test]
fn same_k_k_costly_values_alike_under_chains_of_thirty() {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at| {
        k_values_under_chains(at.n, 30, true)
    });
    let pinned = Pinned {
        shown: Grows(growth("2K", |at| 2 * at.n)),
        owner: Owner::Gamma,
        then: "K(2d + 3) + 2 after γ, K(d + c) the target of δ (#12118)",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, true, K_RUNS, "2K body runs after γ");
}

/// CHG-K at d = 3, at K values.
#[test]
fn chg_k_k_costly_values_changed_under_chains_of_three() {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at| {
        k_values_under_chains(at.n, 3, false)
    });
    let pinned = Pinned {
        shown: Grows(growth("8K", |at| 8 * at.n)),
        owner: Owner::Gamma,
        then: "12K + 3 after γ, the plain figure plus c per value the target of δ (#12118)",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, false, K_RUNS, "as main shows; γ re-pins");
}

/// CHG-K at d = 30, at K values.
#[test]
fn chg_k_k_costly_values_changed_under_chains_of_thirty() {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at| {
        k_values_under_chains(at.n, 30, false)
    });
    let pinned = Pinned {
        shown: Grows(growth("62K", |at| 62 * at.n)),
        owner: Owner::Gamma,
        then: "93K + 3 after γ, the plain figure plus c per value the target of δ (#12118)",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, false, K_RUNS, "as main shows; γ re-pins");
}

/// S7q-big: S7 with q read first and h costly over g itself, so that its
/// answer changes with g: N parts over [q, h, a_i], q a clean chain of
/// three over u, all demanded. At N parts. A control: 2N + 6 plain, 2N + 7
/// after γ; ε brings it to 2N + 6.
#[test]
fn s7q_big_parts_over_a_clean_chain_and_a_costly_value() {
    let design = |at: Point| {
        let mut members = vec![
            (String::from("h"), kinds::costly(toy::input("g"))),
            (String::from("q0"), toy::cell(&["u"])),
            (String::from("q1"), toy::cell_over([sib("q0")])),
            (String::from("q"), toy::cell_over([sib("q1")])),
        ];
        for i in 0..at.n {
            let terms = [sib("q"), sib("h"), toy::input(&format!("a{i}"))];
            members.push((format!("p{i}"), toy::cell_over(terms)));
        }
        let mut inputs: Vec<(InputKey, Input)> = vec![toy::named("g", 30_i64), toy::named("u", 5_i64)];
        inputs.extend(inputs_each("a", at.n, int));
        inputs.extend(r_inputs(members));
        let parts = r_each("p", at.n);
        Design {
            inputs,
            first: vec![parts.clone()],
            changed: vec![toy::named("g", 31_i64)],
            second: parts,
        }
    };
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, design);
    let touched = Meets(Grows(growth("2N", |at| 2 * at.n)));
    measured.expect("index entries touched", bench::touched, touched);
    costly_runs(&measured, false, ONCE, "as main shows; γ re-pins");
    let _ = at;
}
