//! Group D of the designs file, "The repair of task #10926 beside
//! something that waits". On the first three rows the repair's gain is
//! lost while an entry waits below the model, unless waiting entries may
//! be left out of "everything unresolved" (leaf ε's open question); the
//! last row is a cost of the rule itself that the same question removes.
//! Each test pins the figure the designs file's column "After γ" gives,
//! owned by leaf ε (task #10926), and names in `then` the columns of ε's
//! open question. The sections started and the costly kind's runs are
//! pinned as γ shows them, owned by ε too: where the reader leaves, the
//! costly node waits and starts no section.

use reify_eval_core::{Declaration, Input, InputKey, Kind};

use super::bench::{
    self, AS_GAMMA_SHOWS, Design, Expect, Figure, NONE, ONCE, Owner, Point, chain, growth,
    inputs_each, int, r, r_each, r_inputs, sib,
};
use super::branch::{deep_arms, leaving, picker_inputs, picker_members, src, src_edited};
use super::kinds::{self, Changing};
use crate::toy;

use Expect::Pinned;
use Figure::Grows;

/// WAIT-WIDE and its forms: task #10926's model (N parts p_i over a_i, a
/// total over them, x over xin, r over [total, x]) beside the branch
/// `branch::deep_arms` builds at depth 3, under the picker pick. `lift`
/// cells over the input one = 0 stand below each part, which keeps every
/// value and lifts the parts above the costly node: 2 lift them above it
/// (WAIT-WIDE), 1 puts it above the parts and below the total, 0 above
/// the whole model. pick, every part and r are demanded in both
/// snapshots. With `leave`, the edit changes xin, turns pick to the
/// estimate and changes the costly node's source; without
/// (WAIT-WIDE-wanted), pick is left as it was.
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
    ]);
    members.extend(picker_members("pick"));
    let mut inputs = picker_inputs(deep_arms(3));
    inputs.extend([src(), toy::named("xin", 7_i64), toy::named("one", 0_i64)]);
    inputs.extend(inputs_each("a", n, int));
    inputs.extend(r_inputs(members));
    let mut demand = vec![r("pick")];
    demand.extend(r_each("p", n));
    demand.push(r("r"));
    let mut changed = match leave {
        true => leaving(),
        false => vec![src_edited()],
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
/// to ε, which brings it to `then`; no section, the costly node under the
/// branch left waiting.
fn wait_wide_left(lift: u64, then: &'static str) {
    let measured = bench::on_bench(&bench::SIZES, |at: Point| wait_wide(at.n, lift, true));
    bench::cheap_parts(&measured, bench::NONE, bench::ONCE, bench::ONCE);
    let pinned = Pinned {
        shown: Grows(growth("N", |at| at.n)),
        owner: Owner::Epsilon,
        then,
    };
    measured.expect("index entries touched", bench::touched, pinned);
    bench::costly_runs(
        &measured,
        Changing::ID,
        NONE,
        Owner::Epsilon,
        AS_GAMMA_SHOWS,
    );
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

/// WAIT-WIDE-wanted: the first row, the reader staying, at N parts: N + 21
/// after γ (plain N + 18; main showed N + 22), pinned to ε. The costly node
/// runs once.
#[test]
fn wait_wide_wanted_the_reader_stays() {
    let measured = bench::on_bench(&bench::SIZES, |at: Point| wait_wide(at.n, 2, false));
    bench::cheap_parts(&measured, bench::ONCE, bench::NONE, bench::ONCE);
    let pinned = Pinned {
        shown: Grows(growth("N", |at| at.n)),
        owner: Owner::Epsilon,
        then: "19 with waiting entries left out, N + 19 kept in",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    bench::costly_runs(
        &measured,
        Changing::ID,
        ONCE,
        Owner::Epsilon,
        AS_GAMMA_SHOWS,
    );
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
            src_edited(),
            toy::named("sel", 1_i64),
        ],
        second: demand,
    }
}

/// READ-ALL in `costly_first`'s order, at N nodes: sentence R12. 2N + 13
/// after γ in both orders (plain 11; main showed 13 at every N), pinned to
/// ε; the costly node, under the branch left, starts no section. Two
/// cheap parts are set aside at a costly step, and nobody comes for
/// either.
fn read_all_test(costly_first: bool) {
    let measured = bench::on_bench(&bench::SIZES, |at: Point| read_all(at.n, costly_first));
    bench::cheap_parts(&measured, bench::NONE, bench::TWO, bench::TWO);
    let pinned = Pinned {
        shown: Grows(growth("2N", |at| 2 * at.n)),
        owner: Owner::Epsilon,
        then: "10 with waiting entries left out, 2N + 12 kept in",
    };
    measured.expect("index entries touched", bench::touched, pinned);
    bench::costly_runs(
        &measured,
        Changing::ID,
        NONE,
        Owner::Epsilon,
        AS_GAMMA_SHOWS,
    );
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
