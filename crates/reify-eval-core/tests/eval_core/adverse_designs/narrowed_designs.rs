//! The narrowed-demand designs of task #12070, as `narrowed`'s tests and
//! the timing harness (tests/eval_core/narrowing_timing.rs) both build
//! them, with the one builder of S3 of group A, which `nothing_costly`'s
//! tests build too. Each edit of this group changes an input no member
//! reads. It holds no test, so no test file imports from a test file.

use reify_eval_core::{Declaration, Input, InputKey, Path};

use super::bench::{self, Design, int, r, r_each, r_inputs, sib};
use crate::toy;

/// The input no member reads, as S1 holds it.
fn unused() -> (InputKey, Input) {
    toy::named("unused", 0_i64)
}

/// The edit of every design: the input no member reads, changed.
fn unused_edited() -> Vec<(InputKey, Input)> {
    vec![toy::named("unused", 1_i64)]
}

/// Members of R, each at its step's name, and the inputs they read.
type Members = (Vec<(String, Declaration)>, Vec<(InputKey, Input)>);

/// The cells `{prefix}i`, each over the input `{prefix}.in{i}` = i, for
/// each i of `range`, and those inputs.
fn cells(prefix: &str, range: std::ops::Range<u64>) -> Members {
    let input = |i: u64| format!("{prefix}.in{i}");
    let members = range
        .clone()
        .map(|i| {
            let cell = toy::cell_over([toy::input(&input(i))]);
            (format!("{prefix}{i}"), cell)
        })
        .collect();
    let inputs = range.map(|i| toy::named(&input(i), int(i))).collect();
    (members, inputs)
}

/// The cell `name` over the members `{prefix}i`, i in `range`.
fn total(name: &str, prefix: &str, range: std::ops::Range<u64>) -> (String, Declaration) {
    let parts = range.map(|i| sib(&format!("{prefix}{i}")));
    (name.to_owned(), toy::cell_over(parts))
}

/// The paths of R's members `{prefix}i`, i in `range`.
fn r_range(prefix: &str, range: std::ops::Range<u64>) -> Vec<Path> {
    range.map(|i| r(&format!("{prefix}{i}"))).collect()
}

/// S1 of `members` over `inputs`, with the input no member reads, making
/// the requests `first`; S2 its edit, demanding `second`.
fn design(
    members: Vec<(String, Declaration)>,
    mut inputs: Vec<(InputKey, Input)>,
    first: Vec<Vec<Path>>,
    second: Vec<Path>,
) -> Design {
    inputs.push(unused());
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first,
        changed: unused_edited(),
        second,
    }
}

/// p over the input "g" = 30, and N readers w_i over [p, w.in_i], each
/// input w.in_i = i: designs (a) and (g).
fn readers_of_p(n: u64) -> Members {
    let p = (String::from("p"), toy::cell_over([toy::input("g")]));
    let mut members = vec![p];
    let mut inputs = vec![toy::named("g", 30_i64)];
    for i in 0..n {
        let input = format!("w.in{i}");
        let reader = toy::cell_over([sib("p"), toy::input(&input)]);
        members.push((format!("w{i}"), reader));
        inputs.push(toy::named(&input, int(i)));
    }
    (members, inputs)
}

/// (a): p over the input "g"; N readers w_i over [p, w.in_i]; a total
/// over every reader. S1 demands the total alone, which keeps everything;
/// S2 demands the last reader alone, so that the total and every other
/// reader are let go.
pub(crate) fn one_reader_of_a_total(n: u64) -> Design {
    let (mut members, inputs) = readers_of_p(n);
    members.push(total("total", "w", 0..n));
    let last = r(&format!("w{}", n - 1));
    design(members, inputs, vec![vec![r("total")]], vec![last])
}

/// N parts p_i, each over its own input, and a total over the parts.
fn parts_and_total(n: u64) -> Members {
    let (mut members, inputs) = cells("p", 0..n);
    members.push(total("total", "p", 0..n));
    (members, inputs)
}

/// (b): N parts and their total. S1 demands every part and the total; S2
/// the total alone. What S1 kept starts from the total, which S2 demands:
/// S2 keeps it all.
pub(crate) fn a_total_and_every_part(n: u64) -> Design {
    let (members, inputs) = parts_and_total(n);
    let mut first = r_each("p", n);
    first.push(r("total"));
    design(members, inputs, vec![first], vec![r("total")])
}

/// (c): N parts, their total, and a small value v over its own input. S1
/// demands the total and v; S2 the total alone, so that v alone is let go.
pub(crate) fn a_total_and_a_small_value(n: u64) -> Design {
    let (mut members, mut inputs) = parts_and_total(n);
    members.push((String::from("v"), toy::cell_over([toy::input("v.in")])));
    inputs.push(toy::named("v.in", 7_i64));
    let first = vec![r("total"), r("v")];
    design(members, inputs, vec![first], vec![r("total")])
}

/// (g): p over the input "g"; N readers w_i over [p, w.in_i]. S1 demands
/// every reader. S2 demands every reader but the last where `drop_one`,
/// so that one root of S1's demand is dropped and the other N - 1 stay;
/// otherwise it demands every reader again, the control, in which nothing
/// is dropped and S2 takes what S1 kept whole.
pub(crate) fn readers_all_but_one(n: u64, drop_one: bool) -> Design {
    let (members, inputs) = readers_of_p(n);
    let every = r_each("w", n);
    let kept = if drop_one { n - 1 } else { n };
    let second = every[..usize::try_from(kept).expect("a size fits")].to_vec();
    design(members, inputs, vec![every], second)
}

/// Two totals: A over the readers x_i, i in `a`, and B over the readers
/// y_i, i in `b`, each reader over its own input. S1 demands A and B; S2
/// demands A where `keep_a`, otherwise B. What leaves: the total S2 does
/// not demand and its readers; what stays: the other total and its
/// readers, and the root scope R their own declarations read.
pub(crate) struct TwoTotals {
    pub design: Design,
    pub leaves: Vec<Path>,
    pub stays: Vec<Path>,
}

pub(crate) fn two_totals(
    a: std::ops::Range<u64>,
    b: std::ops::Range<u64>,
    keep_a: bool,
) -> TwoTotals {
    let (mut members, mut inputs) = cells("x", a.clone());
    let (y_members, y_inputs) = cells("y", b.clone());
    members.extend(y_members);
    inputs.extend(y_inputs);
    members.push(total("A", "x", a.clone()));
    members.push(total("B", "y", b.clone()));
    let mut a_side = r_range("x", a);
    a_side.push(r("A"));
    let mut b_side = r_range("y", b);
    b_side.push(r("B"));
    let (second, leaves, stays) = match keep_a {
        true => (r("A"), b_side, a_side),
        false => (r("B"), a_side, b_side),
    };
    TwoTotals {
        design: design(members, inputs, vec![vec![r("A"), r("B")]], vec![second]),
        leaves,
        stays,
    }
}

/// (f), not a narrowed demand: Finding 1 of the task's research, the
/// comparison of what an answer filed again read with what the answer it
/// replaces read. N parts p_i, each over its own input, and their total;
/// S1 and S2 each demand every part and the total. The edit changes the
/// input of p_0 alone, to a value no part reads on S1, so that p_0's
/// content changes and the total is answered again, with N reads, in place
/// of a kept answer that read the same N places.
pub(crate) fn a_total_answered_again(n: u64) -> Design {
    let (members, mut inputs) = parts_and_total(n);
    let mut first = r_each("p", n);
    first.push(r("total"));
    inputs.extend(r_inputs(members));
    Design {
        inputs,
        first: vec![first.clone()],
        changed: vec![toy::named("p.in0", 1_000_000_i64)],
        second: first,
    }
}

/// S3 of group A (the designs file's row): h = g / 100, p over h, and N
/// readers w_i over [p, a_i], a_i = i; S1 demands every reader, S2 the
/// last of them where `last`, else the first; the edit takes g from 30 to
/// 31, so that h stays 0. The one builder of S3: group A's tests
/// (`nothing_costly`), this group's ticks (`with_the_unused_edit`) and the
/// timing harness build it here, from group A's h, inputs and edit
/// (`bench::h`, `bench::g_and_parts`, `bench::g_edited`).
pub(crate) fn s3(n: u64, last: bool) -> Design {
    let p = (String::from("p"), toy::cell_over([sib("h")]));
    let mut members = vec![bench::h(), p];
    for i in 0..n {
        let reader = toy::cell_over([sib("p"), toy::input(&format!("a{i}"))]);
        members.push((format!("w{i}"), reader));
    }
    let mut inputs = bench::g_and_parts(n);
    inputs.extend(r_inputs(members));
    let kept = if last { n - 1 } else { 0 };
    Design {
        inputs,
        first: vec![r_each("w", n)],
        changed: bench::g_edited(),
        second: vec![r(&format!("w{kept}"))],
    }
}

/// `design` with this group's edit in place of its own: the input no
/// member reads, added to S1's inputs, is what changes.
pub(crate) fn with_the_unused_edit(mut design: Design) -> Design {
    design.inputs.push(unused());
    design.changed = unused_edited();
    design
}
