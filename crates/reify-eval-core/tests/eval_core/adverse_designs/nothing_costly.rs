//! Group A of the designs file, "Nothing costly: cells and scopes only":
//! on these the rule must cost what the plain walk costs. In every row
//! h = g / 100 and the edit takes g from 30 to 31, so that h stays 0,
//! unless the row says otherwise; every part reads an input of its own,
//! a_i = i, so that no part's result is found in the store for another.
//! Each row's form is a test of its own, named by the row's scratch label.
//! Counted: index entries touched for S2, and no section starts; and, on
//! the designs group E's row "Nothing waits, N paths demanded" names (S4,
//! S7, S8, S9, WIDTH and WIDTH-xk), bookkeeping steps (`nothing_waits`).

use reify_eval_core::{Binding, Declaration, Input, InputKey, Path};

use super::bench::{
    self, Design, Expect, Figure, Growth, Kinds, NONE, Owner, Point, SIZES, at, chain, growth,
    hundredth, inputs_each, int, r, r_each, r_inputs, sib, two_hundredth,
};
use crate::toy;

use Expect::{Meets, Pinned};
use Figure::{Grows, Is};

/// Touched does not grow with the size.
const FLAT: Expect = Meets(Grows(NONE));

/// The depths of the chain designs.
const DEPTHS: [Point; 3] = [at(10), at(100), at(1000)];

/// The sizes of the designs with chains of thirty: the designs file's
/// 100 / 1,000 / 10,000 lowered fiftyfold, since each chain is thirty
/// cells.
const UNDER_THIRTY: [Point; 3] = [at(2), at(20), at(200)];

/// `design` at each of `points` on a core of cells and scopes: the entries
/// touched hold `touched`, and no section starts. What was measured, for a
/// test to hold to more.
fn nothing_costly(
    points: &[Point],
    design: impl Fn(Point) -> Design,
    touched: Expect,
) -> bench::Measured {
    let measured = bench::measured(&Kinds::CELLS, points, design);
    measured.expect("index entries touched", bench::touched, touched);
    measured.expect("sections started", bench::sections, Meets(Is(NONE)));
    measured
}

/// The bound of the designs file's group E row "Nothing waits, N paths
/// demanded" on a design of this group: bookkeeping steps linear in N, so
/// at most a constant for each demanded path. Asserted here by leaf β,
/// task #11524.
fn nothing_waits(measured: &bench::Measured) {
    let linear = Meets(Figure::Linear);
    measured.expect("bookkeeping steps", bench::bookkeeping, linear);
}

/// g = 30, the divisors, and a_i = i for each of `n` parts.
fn g_and_parts(n: u64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("g", 30_i64)];
    inputs.extend(bench::divisors());
    inputs.extend(inputs_each("a", n, int));
    inputs
}

/// The edit of every row unless it says otherwise.
fn g_edited() -> Vec<(InputKey, Input)> {
    vec![toy::named("g", 31_i64)]
}

/// The member h = g / 100.
fn h() -> (String, Declaration) {
    (String::from("h"), hundredth("g"))
}

/// The order a total reads its parts in.
#[derive(Clone, Copy)]
enum Order {
    LastToFirst,
    FirstToLast,
}

/// h; N parts p_i = h + a_i; a total over the parts, read in `order`; and
/// `more` beside them, as the inputs of S1.
fn fan_out(n: u64, order: Order, more: Vec<(String, Declaration)>) -> Vec<(InputKey, Input)> {
    let mut members = vec![h()];
    for i in 0..n {
        let part = toy::cell_over([sib("h"), toy::input(&format!("a{i}"))]);
        members.push((format!("p{i}"), part));
    }
    let read: Vec<u64> = match order {
        Order::LastToFirst => (0..n).rev().collect(),
        Order::FirstToLast => (0..n).collect(),
    };
    let total = toy::cell_over(read.iter().map(|i| sib(&format!("p{i}"))));
    members.push((String::from("total"), total));
    members.extend(more);
    let mut inputs = g_and_parts(n);
    inputs.extend(r_inputs(members));
    inputs
}

/// Every part, then each of `then`.
fn parts_then(n: u64, then: &[&str]) -> Vec<Path> {
    let mut paths = r_each("p", n);
    paths.extend(then.iter().map(|name| r(name)));
    paths
}

/// S1 and S1f: the fan-out; S1 demands every part and the total, S2 the
/// total.
fn s1(n: u64, order: Order) -> Design {
    Design {
        inputs: fan_out(n, order, Vec::new()),
        first: vec![parts_then(n, &["total"])],
        changed: g_edited(),
        second: vec![r("total")],
    }
}

/// S1, at N parts: the control that the first attempt failed (2N + 3).
#[test]
fn s1_a_fan_out_read_last_to_first() {
    nothing_costly(&SIZES, |at| s1(at.n, Order::LastToFirst), FLAT);
}

/// S1f, at N parts.
#[test]
fn s1f_a_fan_out_read_first_to_last() {
    nothing_costly(&SIZES, |at| s1(at.n, Order::FirstToLast), FLAT);
}

/// S3: p over h; N readers w_i over [p, a_i]; S1 demands every w_i, S2
/// the first or the last of them.
fn s3(n: u64, last: bool) -> Design {
    let mut members = vec![h(), (String::from("p"), toy::cell_over([sib("h")]))];
    for i in 0..n {
        let reader = toy::cell_over([sib("p"), toy::input(&format!("a{i}"))]);
        members.push((format!("w{i}"), reader));
    }
    let mut inputs = g_and_parts(n);
    inputs.extend(r_inputs(members));
    let kept = if last { n - 1 } else { 0 };
    Design {
        inputs,
        first: vec![r_each("w", n)],
        changed: g_edited(),
        second: vec![r(&format!("w{kept}"))],
    }
}

/// S3's growth: one entry per reader let go when the demand shrinks.
const S3: Expect = Pinned {
    shown: Grows(growth("N", |at| at.n)),
    owner: Owner::NarrowedDemand,
    then: "N + 2 plain, after γ and after ε; flipped by task #12070",
};

/// S3, S2 demanding the last reader, at N readers.
#[test]
fn s3_narrowed_demand_keeps_the_last_reader() {
    nothing_costly(&SIZES, |at| s3(at.n, true), S3);
}

/// S3, S2 demanding the first reader, at N readers.
#[test]
fn s3_narrowed_demand_keeps_the_first_reader() {
    nothing_costly(&SIZES, |at| s3(at.n, false), S3);
}

/// The forms of S4.
#[derive(Clone, Copy, PartialEq)]
enum S4 {
    /// q = g / 200.
    Flat,
    /// q over a cell of its own, q0 = g / 200.
    Deep,
    /// q = g / 200, S1 asking h first.
    FlatHFirst,
}

/// S4: q; m_i = h + a_i; N parts over [q, m_i], all demanded.
fn s4(n: u64, form: S4) -> Design {
    let mut members = vec![h()];
    match form {
        S4::Flat | S4::FlatHFirst => members.push((String::from("q"), two_hundredth("g"))),
        S4::Deep => {
            members.push((String::from("q0"), two_hundredth("g")));
            members.push((String::from("q"), toy::cell_over([sib("q0")])));
        }
    }
    for i in 0..n {
        let m = toy::cell_over([sib("h"), toy::input(&format!("a{i}"))]);
        members.push((format!("m{i}"), m));
        let part = toy::cell_over([sib("q"), sib(&format!("m{i}"))]);
        members.push((format!("part{i}"), part));
    }
    let mut inputs = g_and_parts(n);
    inputs.extend(r_inputs(members));
    let parts = r_each("part", n);
    let mut first = vec![parts.clone()];
    if form == S4::FlatHFirst {
        first.insert(0, vec![r("h")]);
    }
    Design {
        inputs,
        first,
        changed: g_edited(),
        second: parts,
    }
}

/// S4, q flat, at N parts.
#[test]
fn s4_parts_over_a_flat_clean_value_and_a_changed_one() {
    nothing_waits(&nothing_costly(&SIZES, |at| s4(at.n, S4::Flat), FLAT));
}

/// S4, q over a cell of its own, at N parts.
#[test]
fn s4_parts_over_a_deep_clean_value_and_a_changed_one() {
    nothing_waits(&nothing_costly(&SIZES, |at| s4(at.n, S4::Deep), FLAT));
}

/// S4, q flat and S1 asking h first, at N parts.
#[test]
fn s4_parts_over_a_clean_value_and_a_changed_one_asked_first() {
    let measured = nothing_costly(&SIZES, |at| s4(at.n, S4::FlatHFirst), FLAT);
    nothing_waits(&measured);
}

/// S5: a chain of d cells c_1 … c_d over g, each content changing with
/// it; with `own`, each cell above the first also adds an input of its
/// own, b_k = 1000 k; S1 and S2 demand the top or every cell.
fn s5(d: u64, own: bool, all: bool) -> Design {
    let mut members = chain("c", d, toy::cell(&["g"]));
    let mut inputs = vec![toy::named("g", 30_i64)];
    if own {
        for (k, (_, cell)) in (1..).zip(members.iter_mut()).skip(1) {
            let below = sib(&format!("c{}", k - 1));
            *cell = toy::cell_over([below, toy::input(&format!("b{k}"))]);
            inputs.push(toy::named(&format!("b{k}"), 1000 * int(k)));
        }
    }
    inputs.extend(r_inputs(members));
    let demand = match all {
        true => (1..=d).map(|k| r(&format!("c{k}"))).collect(),
        false => vec![r(&format!("c{d}"))],
    };
    Design {
        inputs,
        first: vec![demand.clone()],
        changed: g_edited(),
        second: demand,
    }
}

/// The two forms of S5 with only the top demanded: main was measured at
/// 3d there.
const S5_TOP: Expect = Pinned {
    shown: Grows(growth("3d", |at| 3 * at.n)),
    owner: Owner::Gamma,
    then: "2d + 1, by a constant factor on the two forms with only the top demanded",
};

/// The two forms of S5 with every cell demanded: 2d + 1.
const S5_ALL: Expect = Meets(Grows(growth("2d", |at| 2 * at.n)));

/// S5, the top demanded, at depth d.
#[test]
fn s5_a_changing_chain_its_top_demanded() {
    nothing_costly(&DEPTHS, |at| s5(at.n, false, false), S5_TOP);
}

/// S5, every cell demanded, at depth d.
#[test]
fn s5_a_changing_chain_every_cell_demanded() {
    nothing_costly(&DEPTHS, |at| s5(at.n, false, true), S5_ALL);
}

/// S5 with inputs of their own, the top demanded, at depth d.
#[test]
fn s5_a_changing_chain_of_own_inputs_its_top_demanded() {
    nothing_costly(&DEPTHS, |at| s5(at.n, true, false), S5_TOP);
}

/// S5 with inputs of their own, every cell demanded, at depth d.
#[test]
fn s5_a_changing_chain_of_own_inputs_every_cell_demanded() {
    nothing_costly(&DEPTHS, |at| s5(at.n, true, true), S5_ALL);
}

/// S6: the fan-out read last to first, plus top over [x, total], x the
/// input xin itself or a node over it; S1 asks every part, the total and
/// top, S2 top.
fn s6(n: u64, x_a_node: bool) -> Design {
    let x = match x_a_node {
        true => sib("x"),
        false => toy::input("xin"),
    };
    let mut more = vec![(String::from("top"), toy::cell_over([x, sib("total")]))];
    if x_a_node {
        more.push((String::from("x"), toy::cell(&["xin"])));
    }
    let mut inputs = fan_out(n, Order::LastToFirst, more);
    inputs.push(toy::named("xin", 7_i64));
    Design {
        inputs,
        first: vec![parts_then(n, &["total", "top"])],
        changed: g_edited(),
        second: vec![r("top")],
    }
}

/// S6, x an input, at N parts.
#[test]
fn s6_a_top_over_an_input_and_the_total() {
    nothing_costly(&SIZES, |at| s6(at.n, false), FLAT);
}

/// S6, x a node, at N parts.
#[test]
fn s6_a_top_over_a_node_and_the_total() {
    nothing_costly(&SIZES, |at| s6(at.n, true), FLAT);
}

/// q, a clean chain of three over the input u: q0 over u, q1 over q0, q
/// over q1. Nothing in it reads g.
fn tall_clean_q() -> Vec<(String, Declaration)> {
    vec![
        (String::from("q0"), toy::cell(&["u"])),
        (String::from("q1"), toy::cell_over([sib("q0")])),
        (String::from("q"), toy::cell_over([sib("q1")])),
    ]
}

/// `g_and_parts` with u = 5, which the tall clean q reads.
fn g_parts_and_u(n: u64) -> Vec<(InputKey, Input)> {
    let mut inputs = g_and_parts(n);
    inputs.push(toy::named("u", 5_i64));
    inputs
}

/// S7: h; q tall and clean; N parts over [q, h, a_i] (`q_first`) or over
/// [h, q, a_i], all demanded.
fn s7(n: u64, q_first: bool) -> Design {
    let mut members = vec![h()];
    members.extend(tall_clean_q());
    for i in 0..n {
        let own = toy::input(&format!("a{i}"));
        let terms = match q_first {
            true => [sib("q"), sib("h"), own],
            false => [sib("h"), sib("q"), own],
        };
        members.push((format!("p{i}"), toy::cell_over(terms)));
    }
    let mut inputs = g_parts_and_u(n);
    inputs.extend(r_inputs(members));
    let parts = r_each("p", n);
    Design {
        inputs,
        first: vec![parts.clone()],
        changed: g_edited(),
        second: parts,
    }
}

/// S7, q read first, at N parts: the defect Leo ruled on 2026-12-15.
#[test]
fn s7_parts_read_an_untouched_higher_value_first() {
    let pinned = Pinned {
        shown: Grows(growth("2N", |at| 2 * at.n)),
        owner: Owner::Gamma,
        then: "3: main was measured at 2N + 6 on the first order",
    };
    nothing_waits(&nothing_costly(&SIZES, |at| s7(at.n, true), pinned));
}

/// S7, h read first, at N parts (main was measured at 4).
#[test]
fn s7_parts_read_the_changed_value_first() {
    nothing_waits(&nothing_costly(&SIZES, |at| s7(at.n, false), FLAT));
}

/// S8: h; m_i = h + a_i, not demanded; q tall and clean; N parts over
/// [q, m_i], q read first, all demanded; at N parts.
#[test]
fn s8_all_parts_demanded_a_tall_clean_value_first() {
    let design = |at: Point| {
        let mut members = vec![h()];
        members.extend(tall_clean_q());
        for i in 0..at.n {
            let m = toy::cell_over([sib("h"), toy::input(&format!("a{i}"))]);
            members.push((format!("m{i}"), m));
            let part = toy::cell_over([sib("q"), sib(&format!("m{i}"))]);
            members.push((format!("part{i}"), part));
        }
        let mut inputs = g_parts_and_u(at.n);
        inputs.extend(r_inputs(members));
        let parts = r_each("part", at.n);
        Design {
            inputs,
            first: vec![parts.clone()],
            changed: g_edited(),
            second: parts,
        }
    };
    nothing_waits(&nothing_costly(&SIZES, design, FLAT));
}

/// S9, task #10926's model: N parts p_i over a_i; a total over them; x
/// over xin; r over [total, x]; the parts and r demanded; the edit changes
/// xin. At N parts.
#[test]
fn s9_task_10926_s_model() {
    let design = |at: Point| {
        let mut members: Vec<(String, Declaration)> = (0..at.n)
            .map(|i| (format!("p{i}"), toy::cell(&[format!("a{i}").as_str()])))
            .collect();
        let total = toy::cell_over((0..at.n).map(|i| sib(&format!("p{i}"))));
        members.push((String::from("total"), total));
        members.push((String::from("x"), toy::cell(&["xin"])));
        let r_cell = toy::cell_over([sib("total"), sib("x")]);
        members.push((String::from("r"), r_cell));
        let mut inputs = vec![toy::named("xin", 7_i64)];
        inputs.extend(inputs_each("a", at.n, int));
        inputs.extend(r_inputs(members));
        let demand = parts_then(at.n, &["r"]);
        Design {
            inputs,
            first: vec![demand.clone()],
            changed: vec![toy::named("xin", 8_i64)],
            second: demand,
        }
    };
    let pinned = Pinned {
        shown: Grows(growth("N", |at| at.n)),
        owner: Owner::Epsilon,
        then: "6",
    };
    nothing_waits(&nothing_costly(&SIZES, design, pinned));
}

/// The forms of WIDTH.
#[derive(Clone, Copy, PartialEq)]
enum Width {
    /// WIDTH.
    Plain,
    /// WIDTH-xk: the third cell of the last chain also reads x_0.
    Xk,
    /// WIDTH-chg: h = g and z = g + u, both changing.
    Changing,
}

/// WIDTH: z = g / 200; y over h; x_i over [z, a_i]; N chains of four cells,
/// chain i over its own input e_i = 7 i; s over their tops; N nodes P_i
/// over [s, y, x_i]. S1 asks h, z, then every P_i; S2 every P_i.
fn width(n: u64, form: Width) -> Design {
    let (h, z) = match form {
        Width::Changing => (toy::cell(&["g"]), toy::cell(&["g", "u"])),
        Width::Plain | Width::Xk => (hundredth("g"), two_hundredth("g")),
    };
    let mut members = vec![
        (String::from("h"), h),
        (String::from("z"), z),
        (String::from("y"), toy::cell_over([sib("h")])),
    ];
    for i in 0..n {
        let x = toy::cell_over([sib("z"), toy::input(&format!("a{i}"))]);
        members.push((format!("x{i}"), x));
        let mut cells = chain(&format!("c{i}_"), 4, toy::cell(&[format!("e{i}").as_str()]));
        if form == Width::Xk && i == n - 1 {
            cells[2].1 = toy::cell_over([sib(&format!("c{i}_2")), sib("x0")]);
        }
        members.extend(cells);
    }
    let tops = (0..n).map(|i| sib(&format!("c{i}_4")));
    members.push((String::from("s"), toy::cell_over(tops)));
    for i in 0..n {
        let p = toy::cell_over([sib("s"), sib("y"), sib(&format!("x{i}"))]);
        members.push((format!("P{i}"), p));
    }
    let mut inputs = g_parts_and_u(n);
    inputs.extend(inputs_each("e", n, |i| 7 * int(i)));
    inputs.extend(r_inputs(members));
    let parts = r_each("P", n);
    Design {
        inputs,
        first: vec![vec![r("h")], vec![r("z")], parts.clone()],
        changed: g_edited(),
        second: parts,
    }
}

/// WIDTH, at N nodes: the "certain" ordering cost 4N + 11.
#[test]
fn width_a_wide_untouched_aggregate_read_first() {
    let measured = nothing_costly(&SIZES, |at| width(at.n, Width::Plain), FLAT);
    nothing_waits(&measured);
}

/// WIDTH-xk, at N nodes.
#[test]
fn width_xk_a_wide_aggregate_one_chain_over_a_changed_value() {
    nothing_waits(&nothing_costly(&SIZES, |at| width(at.n, Width::Xk), FLAT));
}

/// WIDTH-chg, at N nodes. The designs file expects main at 8N + 8 (its
/// "Plain" and "After γ" columns); main shows 10N + 10, a different
/// growth, so it is pinned to γ, which must meet its column.
#[test]
fn width_chg_a_wide_aggregate_with_contents_changing() {
    let pinned = Pinned {
        shown: Grows(growth("10N", |at| 10 * at.n)),
        owner: Owner::Gamma,
        then: "8N + 8 after γ, 4N + 8 after ε (#10926)",
    };
    nothing_costly(&SIZES, |at| width(at.n, Width::Changing), pinned);
}

/// DEPTH: z = g / 200; a chain a_1 … a_M over h and a chain b_1 … b_M
/// over z; with `cross_at` j, a_j reads [a_(j-1), b_(j-1)]; D over
/// [a_M, b_M], the only demand. With `h_changes`, h = g.
fn depth(m: u64, h_changes: bool, cross_at: Option<u64>) -> Design {
    let h = match h_changes {
        true => toy::cell(&["g"]),
        false => hundredth("g"),
    };
    let mut a = chain("a", m, toy::cell_over([sib("h")]));
    if let Some(j) = cross_at {
        let terms = [sib(&format!("a{}", j - 1)), sib(&format!("b{}", j - 1))];
        let index = usize::try_from(j - 1).expect("depths are small");
        a[index].1 = toy::cell_over(terms);
    }
    let mut members = vec![
        (String::from("h"), h),
        (String::from("z"), two_hundredth("g")),
    ];
    members.extend(a);
    members.extend(chain("b", m, toy::cell_over([sib("z")])));
    let top = toy::cell_over([sib(&format!("a{m}")), sib(&format!("b{m}"))]);
    members.push((String::from("D"), top));
    let mut inputs = g_and_parts(0);
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("D")]],
        changed: g_edited(),
        second: vec![r("D")],
    }
}

/// DEPTH, at M cells a chain: the "certain" ordering cost 3M + 7.
#[test]
fn depth_two_chains_under_one_top() {
    nothing_costly(&DEPTHS, |at| depth(at.n, false, None), FLAT);
}

/// DEPTH crossed half way up, at M cells a chain.
#[test]
fn depth_two_chains_crossed_half_way_under_one_top() {
    nothing_costly(&DEPTHS, |at| depth(at.n, false, Some(at.n / 2)), FLAT);
}

/// DEPTH crossed below the top, at M cells a chain.
#[test]
fn depth_two_chains_crossed_below_the_top_under_one_top() {
    nothing_costly(&DEPTHS, |at| depth(at.n, false, Some(at.n - 1)), FLAT);
}

/// DEPTH-chg, at M cells a chain. The designs file expects main at 3M + 7
/// (its "Plain" and "After γ" columns); main shows 4M + 9, a different
/// growth, so it is pinned to γ, which must meet its column.
#[test]
fn depth_chg_two_chains_with_content_changing() {
    let pinned = Pinned {
        shown: Grows(growth("4M", |at| 4 * at.n)),
        owner: Owner::Gamma,
        then: "3M + 7 after γ, 2M + 8 after ε (#10926)",
    };
    nothing_costly(&DEPTHS, |at| depth(at.n, true, None), pinned);
}

/// Where the second edited value k, over g2 (50, edited to 51), is read.
#[derive(Clone, Copy)]
enum Second {
    /// k = g2 / 100, demanded first in S1 so that it is filed before h.
    Low,
    /// k the top of a chain of five cells over k1 = g2 / 100.
    High,
}

impl Second {
    fn members(self) -> Vec<(String, Declaration)> {
        match self {
            Second::Low => vec![(String::from("k"), hundredth("g2"))],
            Second::High => chain("k", 5, hundredth("g2")),
        }
    }

    fn read(self) -> Binding {
        match self {
            Second::Low => sib("k"),
            Second::High => sib("k5"),
        }
    }

    /// S1's requests: k's first where it is low, then `then`.
    fn first(self, then: Vec<Path>) -> Vec<Vec<Path>> {
        match self {
            Second::Low => vec![vec![r("k")], then],
            Second::High => vec![then],
        }
    }

    fn changed() -> Vec<(InputKey, Input)> {
        vec![toy::named("g", 31_i64), toy::named("g2", 51_i64)]
    }
}

/// s7q: S7 with q read first and the second value read last: N parts over
/// [q, h, a_i, k], all demanded.
fn s7q(n: u64, k: Second) -> Design {
    let mut members = vec![h()];
    members.extend(tall_clean_q());
    members.extend(k.members());
    for i in 0..n {
        let terms = [sib("q"), sib("h"), toy::input(&format!("a{i}")), k.read()];
        members.push((format!("p{i}"), toy::cell_over(terms)));
    }
    let mut inputs = g_parts_and_u(n);
    inputs.push(toy::named("g2", 50_i64));
    inputs.extend(r_inputs(members));
    let parts = r_each("p", n);
    Design {
        inputs,
        first: k.first(parts.clone()),
        changed: Second::changed(),
        second: parts,
    }
}

/// s1_with: S1 with the second value read last by the total, over
/// [p_(N-1) … p_0, k]; S1 demands every part then the total, S2 the
/// total.
fn s1_with(n: u64, k: Second) -> Design {
    let mut members = vec![h()];
    members.extend(k.members());
    for i in 0..n {
        let part = toy::cell_over([sib("h"), toy::input(&format!("a{i}"))]);
        members.push((format!("p{i}"), part));
    }
    let mut terms: Vec<Binding> = (0..n).rev().map(|i| sib(&format!("p{i}"))).collect();
    terms.push(k.read());
    members.push((String::from("total"), toy::cell_over(terms)));
    let mut inputs = g_and_parts(n);
    inputs.push(toy::named("g2", 50_i64));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: k.first(parts_then(n, &["total"])),
        changed: Second::changed(),
        second: vec![r("total")],
    }
}

/// Where main shows a growth on a row of four forms the designs file
/// expects at 5 in every column: pinned to γ, which must meet its column.
const fn second_pinned(shown: Growth) -> Expect {
    Pinned {
        shown: Grows(shown),
        owner: Owner::Gamma,
        then: "5, the figure of every column",
    }
}

/// s7q, the second value low, at N parts: main shows 3N + 8.
#[test]
fn s7q_a_second_changed_value_read_low() {
    let pinned = second_pinned(growth("3N", |at| 3 * at.n));
    nothing_costly(&SIZES, |at| s7q(at.n, Second::Low), pinned);
}

/// s7q, the second value high, at N parts: main shows 2N + 13.
#[test]
fn s7q_a_second_changed_value_read_high() {
    let pinned = second_pinned(growth("2N", |at| 2 * at.n));
    nothing_costly(&SIZES, |at| s7q(at.n, Second::High), pinned);
}

/// s1_with, the second value low, at N parts: main shows N + 8.
#[test]
fn s1_with_a_second_changed_value_read_low() {
    let pinned = second_pinned(growth("N", |at| at.n));
    nothing_costly(&SIZES, |at| s1_with(at.n, Second::Low), pinned);
}

/// s1_with, the second value high, at N parts.
#[test]
fn s1_with_a_second_changed_value_read_high() {
    nothing_costly(&SIZES, |at| s1_with(at.n, Second::High), FLAT);
}

/// MANY: K inputs g_j = 1000 j + 30, each under its own chain of depth d
/// whose bottom is g_j / 100 (with `changes`, g_j itself) and whose level
/// l above it reads [the level below, lvl_l = 10^7 (l - 1)], so that no
/// two cells read equal contents; one top over every chain's top, the only
/// demand; every input edited by one.
fn many(k: u64, d: u64, changes: bool) -> Design {
    let mut members = Vec::new();
    for j in 0..k {
        let g = format!("g{j}");
        let bottom = match changes {
            true => toy::cell(&[g.as_str()]),
            false => hundredth(&g),
        };
        let mut cells = chain(&format!("m{j}_"), d, bottom);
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
    let mut inputs = vec![toy::named("hundred", 100_i64)];
    inputs.extend(inputs_each("g", k, |j| 1000 * int(j) + 30));
    inputs.extend((2..=d).map(|l| toy::named(&format!("lvl{l}"), 10_000_000 * int(l - 1))));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![vec![r("top")]],
        changed: inputs_each("g", k, |j| 1000 * int(j) + 31),
        second: vec![r("top")],
    }
}

/// MANY on main: 3K + 1 at both depths, where the designs file expects
/// 2K + 1 in every column; pinned to γ, which must meet its column.
const MANY: Expect = Pinned {
    shown: Grows(growth("3K", |at| 3 * at.n)),
    owner: Owner::Gamma,
    then: "2K + 1, the figure of every column",
};

/// MANY at d = 3, at K chains.
#[test]
fn many_k_changed_values_under_chains_of_three() {
    nothing_costly(&SIZES, |at| many(at.n, 3, false), MANY);
}

/// MANY at d = 30, at K chains.
#[test]
fn many_k_changed_values_under_chains_of_thirty() {
    nothing_costly(&UNDER_THIRTY, |at| many(at.n, 30, false), MANY);
}

/// MANY-chg at d = 3, at K chains. The designs file expects 6K + 3 in
/// every column; main shows 9K + 3, a different growth, so it is pinned
/// to γ, which must meet its column.
#[test]
fn many_chg_k_changing_contents_under_chains_of_three() {
    let pinned = Pinned {
        shown: Grows(growth("9K", |at| 9 * at.n)),
        owner: Owner::Gamma,
        then: "6K + 3, the figure of every column",
    };
    nothing_costly(&SIZES, |at| many(at.n, 3, true), pinned);
}

/// MANY-chg at d = 30, at K chains. The designs file expects 60K + 3 in
/// every column; main shows 90K + 3, a different growth, so it is pinned
/// to γ, which must meet its column.
#[test]
fn many_chg_k_changing_contents_under_chains_of_thirty() {
    let pinned = Pinned {
        shown: Grows(growth("90K", |at| 90 * at.n)),
        owner: Owner::Gamma,
        then: "60K + 3, the figure of every column",
    };
    nothing_costly(&UNDER_THIRTY, |at| many(at.n, 30, true), pinned);
}
