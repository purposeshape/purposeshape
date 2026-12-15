//! Group D of the designs file, "The repair of task #10926 beside
//! something that waits". On the first three rows the repair's gain is
//! lost while an entry waits below the model, unless waiting entries may
//! be left out of "everything unresolved" (leaf ε's open question); the
//! last row is a cost of the rule itself that the same question removes.
//! On main nothing waits: each test pins main's figure, owned by ε, or by
//! γ where the designs file says γ pins, and names in `then` the columns
//! of ε's open question. Main shows the plain walk's growth on every row,
//! with a constant a few entries higher; the costly node runs once on
//! every row, pinned as main shows it, owned by γ.

use reify_eval_core::{Declaration, Input, InputKey, Kind};

use super::bench::{
    self, Design, Expect, Figure, Growth, Kinds, Owner, Point, chain, growth, inputs_each, int, r,
    r_each, r_inputs, sib,
};
use super::branch_left::{deep_arms, leaving, picker_inputs, src};
use super::kinds::{self, Changing};
use crate::toy;

use Expect::Pinned;
use Figure::{Grows, Is};

/// One costly run.
const ONCE: Growth = growth("1", |_| 1);

/// Sections started and the costly kind's tally, as main shows them,
/// pinned to γ.
fn costly_runs(measured: &bench::Measured, runs: Growth) {
    let pinned = Pinned {
        shown: Is(runs),
        owner: Owner::Gamma,
        then: "as main shows; γ re-pins",
    };
    measured.expect("sections started", bench::sections, pinned);
    let tally = |cost: &bench::Cost| cost.tally(Changing::ID);
    measured.expect("sections of the costly kind", tally, pinned);
}

/// WAIT-WIDE and its forms: task #10926's model (N parts p_i over a_i, a
/// total over them, x over xin, r over [total, x]) beside the branch of
/// group B at depth 3 under the picker pick. `lift` cells over the input
/// one = 0 stand below each part, which keeps every value and lifts the
/// parts above the costly node: 2 lift them above it (WAIT-WIDE), 1 puts
/// it above the parts and below the total, 0 above the whole model. pick,
/// every part and r are demanded in both snapshots. With `leave`, the
/// edit changes xin, turns pick to the estimate and changes the costly
/// node's source; without (WAIT-WIDE-wanted), pick is left as it was.
fn wait_wide(n: u64, lift: u64, leave: bool) -> Design {
    let mut members = match lift {
        0 => Vec::new(),
        _ => chain("lift", lift, toy::cell(&["one"])),
    };
    for i in 0..n {
        let own = toy::input(&format!("a{i}"));
        let part = match lift {
            0 => toy::cell_over([own]),
            _ => toy::cell_over([sib(&format!("lift{lift}")), own]),
        };
        members.push((format!("p{i}"), part));
    }
    let total = toy::cell_over((0..n).map(|i| sib(&format!("p{i}"))));
    members.extend([
        (String::from("total"), total),
        (String::from("x"), toy::cell(&["xin"])),
        (String::from("r"), toy::cell_over([sib("total"), sib("x")])),
        (String::from("detailed"), toy::cell(&["d"])),
        (String::from("arms"), toy::scope("arms.members")),
        (
            String::from("pick"),
            toy::picker(sib("detailed"), sib("arms")),
        ),
    ]);
    let mut inputs = picker_inputs(deep_arms(3));
    inputs.extend([src(), toy::named("xin", 7_i64), toy::named("one", 0_i64)]);
    inputs.extend(inputs_each("a", n, int));
    inputs.extend(r_inputs(members));
    let mut demand = vec![r("pick")];
    demand.extend(r_each("p", n));
    demand.push(r("r"));
    let mut changed = match leave {
        true => leaving(),
        false => vec![toy::named("src", 19_i64)],
    };
    changed.push(toy::named("xin", 8_i64));
    Design {
        inputs,
        first: vec![demand.clone()],
        changed,
        second: demand,
    }
}

/// The columns of ε's open question on WAIT-WIDE's first row.
const WAIT_WIDE_THEN: &str = "18 with waiting entries left out, N + 18 kept in";

/// The columns of ε's open question on WAIT-WIDE's two other forms.
const OTHER_FORMS_THEN: &str = "18 with waiting entries left out, 18 kept in";

/// `wait_wide` at `lift`, the reader leaving, at N parts: touched pinned
/// to ε, which brings it to `then`.
fn wait_wide_left(lift: u64, then: &'static str) {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at: Point| {
        wait_wide(at.n, lift, true)
    });
    let pinned = Pinned {
        shown: Grows(growth("N", |at| at.n)),
        owner: Owner::Epsilon,
        then,
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, ONCE);
}

/// WAIT-WIDE: the waiting node lowest, below every part. Main shows
/// N + 24 (plain N + 20).
#[test]
fn wait_wide_the_model_beside_a_branch_left_the_waiting_node_lowest() {
    wait_wide_left(2, WAIT_WIDE_THEN);
}

/// WAIT-WIDE, the waiting node above the parts and below the total. Main
/// shows N + 23 (plain N + 19).
#[test]
fn wait_wide_the_waiting_node_above_the_parts() {
    wait_wide_left(1, OTHER_FORMS_THEN);
}

/// WAIT-WIDE, the waiting node above the whole model. Main shows N + 22
/// (plain N + 18).
#[test]
fn wait_wide_the_waiting_node_above_the_whole_model() {
    wait_wide_left(0, OTHER_FORMS_THEN);
}

/// WAIT-WIDE-wanted: the first row, the reader staying, at N parts. Main
/// shows N + 22 (plain N + 18).
#[test]
fn wait_wide_wanted_the_reader_stays() {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at: Point| {
        wait_wide(at.n, 2, false)
    });
    let pinned = Pinned {
        shown: Grows(growth("N", |at| at.n)),
        owner: Owner::Gamma,
        then: "N + 21 after γ; after ε 19 with waiting entries left out, N + 19 kept in",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, ONCE);
}

/// READ-ALL: u over a; w over [u]; a costly node over src; x, which reads
/// sel and then w and the costly node in one `read_all` (`costly_first`:
/// the costly node first); a cell over x is arms/[0] of a reader r that
/// leaves (r = if detail then arm0 else est); N nodes q_i over [w, qa_i];
/// t over them; r and t demanded. The edit turns r away and changes sel
/// and the costly node's source. At N nodes.
fn read_all(n: u64, costly_first: bool) -> Design {
    let (zero, one) = match costly_first {
        false => (sib("w"), sib("costly")),
        true => (sib("costly"), sib("w")),
    };
    let r_choose = toy::choose(toy::input("detail"), sib("arm0"), toy::input("est"));
    let mut members: Vec<(String, Declaration)> = vec![
        (String::from("u"), toy::cell(&["a"])),
        (String::from("w"), toy::cell_over([sib("u")])),
        (String::from("costly"), kinds::costly(toy::input("src"))),
        (
            String::from("x"),
            kinds::read_then_both(toy::input("sel"), zero, one),
        ),
        (String::from("arm0"), toy::cell_over([sib("x")])),
        (String::from("r"), r_choose),
    ];
    for i in 0..n {
        let q = toy::cell_over([sib("w"), toy::input(&format!("qa{i}"))]);
        members.push((format!("q{i}"), q));
    }
    let t = toy::cell_over((0..n).map(|i| sib(&format!("q{i}"))));
    members.push((String::from("t"), t));
    let mut inputs: Vec<(InputKey, Input)> = vec![
        toy::named("a", 5_i64),
        src(),
        toy::named("sel", 0_i64),
        toy::named("detail", true),
        toy::named("est", 3_i64),
    ];
    inputs.extend(inputs_each("qa", n, int));
    inputs.extend(r_inputs(members));
    let demand = vec![r("r"), r("t")];
    Design {
        inputs,
        first: vec![demand.clone()],
        changed: vec![
            toy::named("detail", false),
            toy::named("src", 19_i64),
            toy::named("sel", 1_i64),
        ],
        second: demand,
    }
}

/// READ-ALL in `costly_first`'s order, at N nodes: sentence R12. Main
/// shows 13 at every N in both orders (plain 11).
fn read_all_test(costly_first: bool) {
    let measured = bench::measured(&Kinds::BENCH, &bench::SIZES, |at: Point| {
        read_all(at.n, costly_first)
    });
    let pinned = Pinned {
        shown: Grows(bench::NONE),
        owner: Owner::Gamma,
        then: "2N + 13 after γ; after ε 10 with waiting entries left out, 2N + 12 kept in",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    costly_runs(&measured, ONCE);
}

/// READ-ALL, the entry at rest read first.
#[test]
fn read_all_an_untouched_entry_and_a_costly_node_in_one_read() {
    read_all_test(false);
}

/// READ-ALL, the costly node read first.
#[test]
fn read_all_a_costly_node_and_an_untouched_entry_in_one_read() {
    read_all_test(true);
}
