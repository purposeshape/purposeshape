//! What a solve is given by a path argument (docs/prds/solve-on-the-core.md
//! leaf ψ₄, #12087) is read before its first trial at its own instance,
//! whatever decides whether the subs on the path are there: a guard on the
//! path that an unknown of the solve's own group decides does not make the
//! solve wait on itself. So a value given by path is given as one given by
//! name is, and what depends on the solve's own answer is a cycle by path
//! as by name.

use reify_eval_instances::{AnswerFailure, HostAnswer};
use reify_ir::Value;

use crate::ordered_answers::{assert_in_both_orders, candidates, mm, satisfied};
use crate::solving::solve_kinds;

/// Instances with a sub below them: under a guard their own unknown
/// decides (`MidX`, `MidOn`, `MidZ`), under one the writer decides
/// (`MidG`, handed `Outer`'s unknown), under one that is false (`MidO`),
/// and under none (`MidY`).
const DEFINITIONS: &str = "structure def Leaf { param t : Length = 3mm  constraint t <= 9mm }\n\
                           structure def Tied { param t : Length = 1mm  param w : Length = 1mm  \
                           constraint w == t + 2mm }\n\
                           structure def MidX { param x : Length = auto  constraint x >= 6mm  \
                           constraint x <= 9mm  sub leaf : Leaf where x > 5mm }\n\
                           structure def MidOn { param on : Bool = true  param x : Length = auto  \
                           constraint x >= 6mm  constraint x <= 9mm  sub leaf : Leaf where x > \
                           5mm }\n\
                           structure def MidG { param has_leaf : Bool = true  sub leaf : Leaf \
                           where has_leaf }\n\
                           structure def Outer { param x : Length = auto  constraint x >= 6mm  \
                           constraint x <= 9mm  sub mid : MidG { has_leaf = self.x > 5mm } }\n\
                           structure def MidY { param x : Length = auto  constraint x >= 6mm  \
                           sub leaf : Tied { w = self.x } }\n\
                           structure def MidZ { param x : Length = auto  constraint x >= 6mm  \
                           where x > 5mm { sub leaf : Tied { w = self.x } } }\n\
                           structure def MidO { param has_leaf : Bool = false  param x : Length \
                           = auto  constraint x >= 6mm  where has_leaf { sub leaf : Tied { w = \
                           self.x } } }\n\
                           structure def MidQ { param p : Length = 1mm  param x : Length = auto  \
                           constraint x >= 6mm  constraint x == p + 2mm }\n";

/// Asserts what [`DEFINITIONS`] and `written`, which defines `root`, answer
/// with the reference trying `tried` at each path of `solved`, each of
/// `expected` asked in order and in reverse on a fresh host.
fn assert_given(
    written: &str,
    root: &str,
    solved: &[&str],
    tried: &[f64],
    expected: &[(&str, HostAnswer)],
) {
    let tried: Vec<Value> = tried.iter().copied().map(mm).collect();
    let lists: Vec<(&str, &[Value])> = solved.iter().map(|at| (*at, tried.as_slice())).collect();
    assert_in_both_orders(
        &format!("{DEFINITIONS}{written}\n"),
        root,
        &solve_kinds(),
        Some(&candidates(&lists)),
        expected,
    );
}

fn millimetres(value: f64) -> HostAnswer {
    HostAnswer::Value(mm(value))
}

fn cycle() -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Cycle)
}

/// A length given through a sub its own instance's unknown decides is there
/// is read before that unknown is tried, and reaches the leaf the answer
/// makes present.
#[test]
fn a_length_given_through_a_hop_the_instance_s_own_unknown_guards() {
    assert_given(
        "structure def Top { sub m : MidX { leaf.t = 4mm } }",
        "Top",
        &["Top.m.x"],
        &[4.0, 7.0],
        &[
            ("Top.m.x", millimetres(7.0)),
            ("Top.m.leaf.t", millimetres(4.0)),
            ("Top.m.leaf/constraint[0]", satisfied()),
        ],
    );
}

/// The same two levels down: the guard is on `MidG`'s sub, and reads the
/// argument `Outer` gives it from its own unknown.
#[test]
fn a_length_given_through_a_hop_two_levels_down_that_an_unknown_guards() {
    assert_given(
        "structure def Top { sub o : Outer { mid.leaf.t = 4mm } }",
        "Top",
        &["Top.o.x"],
        &[4.0, 7.0],
        &[
            ("Top.o.x", millimetres(7.0)),
            ("Top.o.mid.leaf.t", millimetres(4.0)),
            ("Top.o.mid.leaf/constraint[0]", satisfied()),
        ],
    );
}

/// Asserts that `Top`, whose own unknown `u` is given by path to the leaf
/// of `m`, whose own unknown reaches `Top`'s constraint, decides both, the
/// inner solve nested inside the outer one's trials: `u` is 6 mm, the most
/// it may be, `x` 8 mm, the least that ties to it.
fn assert_nested(written: &str, inner: &str) {
    let given = format!("{inner}.leaf.t");
    let tie = format!("{inner}.leaf/constraint[0]");
    let x = format!("{inner}.x");
    assert_given(
        written,
        "Top",
        &["Top.u", &x],
        &[5.0, 6.0, 7.0, 8.0, 9.0],
        &[
            ("Top.u", millimetres(6.0)),
            (&x, millimetres(8.0)),
            (&given, millimetres(6.0)),
            (&tie, satisfied()),
        ],
    );
}

/// The value given reads an unknown of its writer, behind a guard the inner
/// unknown decides: the inner solve takes in the outer trial before it
/// opens a view of its own (contract section 6, "A view inside a view"), so
/// neither waits on the other.
#[test]
fn a_value_of_its_writer_s_unknown_given_through_a_guarded_hop_nests() {
    assert_nested(
        "structure def Top { param u : Length = auto  constraint u <= 6mm  constraint self.m.x \
         >= 8mm  sub m : MidZ { leaf.t = self.u } }",
        "Top.m",
    );
}

/// The same with the line written one instance further out, handed on
/// through `Holder`.
#[test]
fn a_value_of_an_outer_writer_s_unknown_given_through_a_guarded_hop_nests() {
    assert_nested(
        "structure def Holder { sub m : MidZ }\n\
         structure def Top { param u : Length = auto  constraint u <= 6mm  constraint self.h.m.x \
         >= 8mm  sub h : Holder { m.leaf.t = self.u } }",
        "Top.h.m",
    );
}

/// The nested order holds through a hop under no guard too.
#[test]
fn a_value_of_its_writer_s_unknown_given_through_an_unguarded_hop_nests() {
    assert_nested(
        "structure def Top { param u : Length = auto  constraint u <= 6mm  constraint self.m.x \
         >= 8mm  sub m : MidY { leaf.t = self.u } }",
        "Top.m",
    );
}

/// A length given by path under a braces guard: read under that guard
/// before the first trial, the parameter its own default while it is false.
#[test]
fn a_length_given_by_path_under_a_braces_guard_through_a_guarded_hop() {
    for (written, t) in [
        (
            "structure def Top { sub m : MidOn { on = false  leaf.t = 4mm where on } }",
            3.0,
        ),
        (
            "structure def Top { sub m : MidOn { leaf.t = 4mm where on } }",
            4.0,
        ),
    ] {
        assert_given(
            written,
            "Top",
            &["Top.m.x"],
            &[4.0, 7.0],
            &[
                ("Top.m.x", millimetres(7.0)),
                ("Top.m.leaf.t", millimetres(t)),
            ],
        );
    }
}

/// What a solve is given that depends on its own answer is a cycle (ruled
/// 2026-12-08, "Reported Cycle"), by path as by name, and by path even where
/// the sub it passes through is absent (`MidO`): what is given is what the
/// constraints can read.
#[test]
fn a_value_that_reads_the_solve_s_own_answer_is_a_cycle_by_path_as_by_name() {
    for written in [
        "structure def Top { sub m : MidZ { leaf.t = self.m.x - 2mm } }",
        "structure def Top { sub m : MidQ { p = self.m.x - 2mm } }",
        "structure def Top { sub m : MidO { leaf.t = self.m.x - 2mm } }",
    ] {
        assert_given(
            written,
            "Top",
            &["Top.m.x"],
            &[5.0, 6.0, 7.0, 8.0, 9.0],
            &[("Top.m.x", cycle())],
        );
    }
}

/// A path written under the hop's own guard gives nothing where that guard
/// is false, so nothing read before the first trial waits on the answer.
#[test]
fn a_path_under_its_hop_s_false_guard_gives_nothing() {
    assert_given(
        "structure def Top { sub m : MidO { leaf.t = self.m.x - 2mm where has_leaf } }",
        "Top",
        &["Top.m.x"],
        &[4.0, 7.0],
        &[
            ("Top.m.x", millimetres(7.0)),
            ("Top.m.leaf.t", HostAnswer::Absent),
        ],
    );
}
