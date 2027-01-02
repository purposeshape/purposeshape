//! What a solve is given by a path argument (docs/prds/solve-on-the-core.md
//! leaf ψ₄, #12087) is read before its first trial at its own instance,
//! whatever decides whether the subs on the path are there: a guard on the
//! path that an unknown of the solve's own group decides does not make the
//! solve wait on itself. So a value given by path is given as one given by
//! name is, and what depends on the solve's own answer is a cycle by path
//! as by name. Only what a constraint or an objective the solve uses can
//! read is read so: a claim is there only where the subs on its path are,
//! so a claim nothing of the solve reads does not make it wait.

use reify_core::{PathName, PathStep};
use reify_eval_instances::{
    AnswerFailure, BlockedAt, Class, HostAnswer, SolveFailure, VerdictAnswer,
};
use reify_ir::Value;

use crate::ordered_answers::{answers, assert_in_both_orders, candidates, mm, satisfied, violated};
use crate::placed_shapes::{cube, re_expressed};
use crate::scenario_builders::failed;
use crate::solving::solve_kinds;

/// Instances with a sub below them: under a guard their own unknown
/// decides (`MidX`, `MidOn`, `MidZ`), under one the writer decides
/// (`MidG`, handed `Outer`'s unknown), under one that is false (`MidO`),
/// and under none (`MidY`); and leaves a claim is written for, which hold
/// no constraint (`LeafN`, `LeafD`), one (`LeafB`), or one below them
/// (`Holds`).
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
                           constraint x >= 6mm  constraint x == p + 2mm }\n\
                           structure def LeafN { param t : Length = auto }\n\
                           structure def LeafD { param t : Length = 1mm }\n\
                           structure def LeafB { param t : Length = auto  constraint t <= 9mm }\n\
                           structure def Holds { sub inner : LeafB { t = self.t }  param t : \
                           Length = auto }\n";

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

/// The nested order holds where the hop is declared in both arms of a
/// `where` the inner unknown decides, whichever arm is written first: the
/// arm that holds is the one whose definition reads `t`, in a constraint
/// below it, and the other's reads only `w`. `x` has no constraint of its
/// own: `t` would reach one through the solve of `x`, and be given for it.
#[test]
fn a_value_given_through_a_hop_declared_in_two_arms_nests() {
    for (guard, first, second) in [
        ("x < 5mm", "ReadsW", "ReadsBoth"),
        ("x >= 5mm", "ReadsBoth", "ReadsW"),
    ] {
        assert_given(
            &format!(
                "structure def ReadsW {{ param t : Length = 1mm  param w : Length = 1mm  \
                 constraint w <= 20mm }}\n\
                 structure def ReadsBoth {{ param t : Length = 1mm  param w : Length = 1mm  sub \
                 inner : Tied {{ t = self.t  w = self.w }} }}\n\
                 structure def MidTwo {{ param x : Length = auto  where {guard} {{ sub leaf : {first} {{ w = self.x }} }} else {{ sub leaf : {second} \
                 {{ w = self.x }} }} }}\n\
                 structure def Top {{ param u : Length = auto  constraint u <= 6mm  constraint \
                 self.m.x >= 8mm  sub m : MidTwo {{ leaf.t = self.u }} }}"
            ),
            "Top",
            &["Top.u", "Top.m.x"],
            &[5.0, 6.0, 7.0, 8.0, 9.0],
            &[
                ("Top.u", millimetres(6.0)),
                ("Top.m.x", millimetres(8.0)),
                ("Top.m.leaf.t", millimetres(6.0)),
                ("Top.m.leaf.inner/constraint[0]", satisfied()),
            ],
        );
    }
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

/// A claim through a sub its own instance's unknown decides is there: no
/// constraint of `m` reads `t`, so `m`'s solve does not wait on it, and
/// the claim waits on `m`'s answer alone. Written under the hop's own guard
/// it is the same (for a parameter whose own default is no `auto`: #13092).
#[test]
fn a_claim_through_a_hop_the_instance_s_own_unknown_guards() {
    for (leaf, claim) in [
        ("LeafN where x > 5mm", "leaf.t = auto"),
        ("LeafN where has_leaf", "leaf.t = auto"),
        ("LeafD where has_leaf", "leaf.t = auto where has_leaf"),
    ] {
        assert_given(
            &format!(
                "structure def MidN {{ param x : Length = auto  constraint x >= 6mm  constraint \
                 x <= 9mm  param has_leaf : Bool = x > 5mm  sub leaf : {leaf} }}\n\
                 structure def Top {{ sub m : MidN {{ {claim} }}  constraint self.m.leaf.t >= \
                 4mm  constraint self.m.leaf.t <= 5mm }}"
            ),
            "Top",
            &["Top.m.x", "Top/auto[m.leaf.t]"],
            &[4.0, 7.0],
            &[
                ("Top.m.x", millimetres(7.0)),
                ("Top/auto[m.leaf.t]", millimetres(4.0)),
                ("Top.m.leaf.t", millimetres(4.0)),
                ("Top.m/arguments", satisfied()),
            ],
        );
    }
}

/// The same two levels down: `Holder`'s unknown decides the guard on the
/// sub of `mid`, through an argument.
#[test]
fn a_claim_through_a_hop_two_levels_down_that_an_unknown_guards() {
    assert_given(
        "structure def MidH { param has_leaf : Bool = true  sub leaf : LeafN where has_leaf }\n\
         structure def Holder { param x : Length = auto  constraint x >= 6mm  constraint x <= \
         9mm  sub mid : MidH { has_leaf = self.x > 5mm } }\n\
         structure def Top { sub o : Holder { mid.leaf.t = auto }  constraint self.o.mid.leaf.t \
         <= 5mm  constraint self.o.mid.leaf.t >= 4mm }",
        "Top",
        &["Top.o.x", "Top/auto[o.mid.leaf.t]"],
        &[4.0, 7.0],
        &[
            ("Top.o.x", millimetres(7.0)),
            ("Top/auto[o.mid.leaf.t]", millimetres(4.0)),
            ("Top.o.mid.leaf.t", millimetres(4.0)),
        ],
    );
}

/// Where that unknown's answer leaves the sub out, there is no claimed
/// unknown, and the verdict on the arguments of the sub the braces are
/// written on is violated (Leo, 2026-12-15, "Checked when evaluated"),
/// unless the claim is written under the hop's own guard.
#[test]
fn a_claim_through_a_hop_the_instance_s_own_unknown_leaves_out() {
    for (claim, arguments) in [
        ("leaf.t = auto", violated()),
        ("leaf.t = auto where has_leaf", satisfied()),
    ] {
        assert_given(
            &format!(
                "structure def MidOff {{ param x : Length = auto  constraint x >= 6mm  constraint \
                 x <= 9mm  param has_leaf : Bool = x < 5mm  sub leaf : LeafN where has_leaf }}\n\
                 structure def Top {{ sub m : MidOff {{ {claim} }} }}"
            ),
            "Top",
            &["Top.m.x", "Top/auto[m.leaf.t]"],
            &[4.0, 7.0],
            &[
                ("Top.m.x", millimetres(7.0)),
                ("Top/auto[m.leaf.t]", HostAnswer::Absent),
                ("Top.m.leaf.t", HostAnswer::Absent),
                ("Top.m/arguments", arguments),
            ],
        );
    }
}

/// A claim a constraint of the inner unknown reads is given to its solve,
/// which nests inside the trials of the claimer's: `x` is tied to it, and the claimer's objective chooses `t`.
#[test]
fn a_claim_an_inner_unknown_is_tied_to_nests() {
    assert_given(
        "structure def MidT { param x : Length = auto  constraint x >= 6mm  sub leaf : LeafN  \
         constraint self.leaf.t + 2mm <= x  minimize x }\n\
         structure def Top { sub m : MidT { leaf.t = auto }  constraint self.m.x <= 6mm  minimize \
         self.m.leaf.t }",
        "Top",
        &["Top.m.x", "Top/auto[m.leaf.t]"],
        &[3.0, 5.0, 6.0, 8.0],
        &[
            ("Top.m.x", millimetres(6.0)),
            ("Top/auto[m.leaf.t]", millimetres(3.0)),
            ("Top.m.leaf.t", millimetres(3.0)),
        ],
    );
}

/// A claim is given only where the inner solve's answer makes its sub
/// present, so where something that solve uses reads the claim, the solve
/// is given what depends on its own answer: a cycle, as the same value by
/// name is (ruled 2026-12-08, "Reported Cycle"). What reads it is a
/// constraint of the leaf, one below the leaf, one the braces of the leaf
/// hold, or an objective of the instance.
#[test]
fn a_claim_the_solve_that_decides_its_hop_reads_is_a_cycle() {
    for (leaf, objective) in [
        ("sub leaf : LeafB where x > 5mm", ""),
        ("sub leaf : Holds where x > 5mm", ""),
        ("sub leaf : LeafN where x > 5mm { constraint t <= 9mm }", ""),
        ("sub leaf : LeafN where x > 5mm", "minimize self.leaf.t"),
    ] {
        assert_given(
            &format!(
                "structure def MidC {{ param x : Length = auto  constraint x >= 6mm  constraint x \
                 <= 9mm  {leaf}  {objective} }}\n\
                 structure def Top {{ sub m : MidC {{ leaf.t = auto }} }}"
            ),
            "Top",
            &["Top.m.x", "Top/auto[m.leaf.t]"],
            &[4.0, 7.0],
            &[("Top.m.x", cycle()), ("Top/auto[m.leaf.t]", cycle())],
        );
    }
    // The same by name: `t` is given only under a guard that reads `x`.
    assert_given(
        "structure def ByName { param t : Length = 1mm  param x : Length = auto  constraint x >= \
         6mm  constraint t <= x }\n\
         structure def Top { sub m : ByName { t = auto where x > 5mm } }",
        "Top",
        &["Top.m.x", "Top/auto[m.t]"],
        &[4.0, 7.0],
        &[("Top.m.x", cycle())],
    );
}

/// A value given by path, and a claim, that only an objective of the inner
/// instance reads beside its own unknown: written in the braces of the sub
/// on the path, in the instance's own body, or in the braces of a sub one
/// level further down. Each is given to the inner
/// solve, which nests in the trials of the writer's, as the same value given
/// by name is: `u` is the most it may be, and `x` the most tried. So is a
/// value that objective reads through `self`, in the braces of another sub:
/// a name of the instance that wrote them, a `let` over one, or a member of
/// a sibling that is given it by name or by path (#13156).
#[test]
fn a_value_only_an_objective_reads_is_given_by_path_as_by_name() {
    const TWO: &str = "structure def LeafW { param t : Length = 1mm  param w : Length = 1mm }\n";
    for (mid, hop) in [
        ("sub leaf : LeafW { w = self.x  maximize t * w }", "leaf.t"),
        ("sub leaf : LeafD  maximize self.leaf.t * x", "leaf.t"),
        ("sub h : Deep { w = self.x }", "h.leaf.t"),
        (
            "param p : Length = 1mm  sub leaf : LeafW { t = self.p  w = self.x  maximize t * w }",
            "p",
        ),
        ("param p : Length = 1mm  maximize p * x", "p"),
        (
            "param p : Length = 1mm  sub other : LeafW { w = self.x  maximize self.p * w }",
            "p",
        ),
        (
            "param p : Length = 1mm  sub leaf : LeafD { t = self.p }  sub other : LeafW { w = \
             self.x  maximize self.leaf.t * w }",
            "p",
        ),
        (
            "sub leaf : LeafD  sub other : LeafW { w = self.x  maximize self.leaf.t * w }",
            "leaf.t",
        ),
        // The path replaces an argument the instance writes.
        (
            "sub leaf : LeafD { t = 3mm }  sub other : LeafW { w = self.x  maximize self.leaf.t \
             * w }",
            "leaf.t",
        ),
        (
            "param p : Length = 1mm  let q = p + 0mm  sub other : LeafW { w = self.x  maximize \
             self.q * w }",
            "p",
        ),
        (
            "param p : Length = 1mm  sub other : LeafD { maximize self.p * self.x }",
            "p",
        ),
        (
            "param p : Length = 1mm  sub others : Keyed<LeafW> { \"a\" => { w = self.x  maximize \
             self.p * w } }",
            "p",
        ),
    ] {
        let definitions = format!(
            "{TWO}pub structure def Deep {{ param w : Length = 1mm  sub leaf : LeafW {{ w = self.w  \
             maximize t * w }} }}\n\
             structure def Mid {{ param x : Length = auto  {mid} }}\n"
        );
        let claim = format!("Top/auto[m.{hop}]");
        let read = format!("Top.m.{hop}");
        for (written, u) in [
            (
                format!(
                    "structure def Top {{ param u : Length = auto  constraint u <= 6mm  \
                     constraint self.m.x >= 8mm  sub m : Mid {{ {hop} = self.u }} }}"
                ),
                "Top.u",
            ),
            (
                format!(
                    "structure def Top {{ sub m : Mid {{ {hop} = auto }}  constraint self.m.{hop} \
                     <= 6mm  constraint self.m.x >= 8mm }}"
                ),
                claim.as_str(),
            ),
        ] {
            assert_given(
                &format!("{definitions}{written}"),
                "Top",
                &[u, "Top.m.x"],
                &[5.0, 6.0, 7.0, 8.0, 9.0],
                &[
                    (u, millimetres(6.0)),
                    ("Top.m.x", millimetres(9.0)),
                    (&read, millimetres(6.0)),
                ],
            );
        }
    }
}

/// A leaf given shapes, and parts whose own solve reads how many it was
/// given: through a leaf with no `at` (`MidL`), through one below a sub of a
/// generic definition (`OuterL`), and as an argument by name (`ByNameL`).
const SHAPES: &str = "structure def LeafL { param l : List<Solid> = []  param n : Length = 1mm }\n\
                      structure def MidL { param x : Length = auto  sub leaf : LeafL  constraint \
                      x == 8mm * self.leaf.l.count }\n\
                      trait Tr {}\n\
                      structure def Foo : Tr {}\n\
                      structure def GenL<T: Tr> { param x : Length = auto  sub leaf : LeafL  \
                      constraint x == 8mm * self.leaf.l.count }\n\
                      structure def OuterL { sub g : GenL<Foo> }\n\
                      structure def ByNameL { param l : List<Solid> = []  param x : Length = auto  \
                      constraint x == 8mm * self.l.count }\n";

/// The move by `x` along the x axis.
fn moved_by(x: &str) -> String {
    format!("transform3(orient_identity(), vec3({x}, 0mm, 0mm))")
}

/// Asserts that `Top`, which moves a part by its own unknown `u` and gives
/// it a shape by path that the part's own solve reads, decides both, that
/// solve nested inside its own trials: `u` is 6 mm and the part's unknown,
/// at `x`, 8 mm. The list at `parameter` holds the shape re-expressed by the
/// placement at `at`.
fn assert_shape_nested(written: &str, x: &str, parameter: &str, at: &str) {
    const TRIED: &[f64] = &[5.0, 6.0, 7.0, 8.0];
    let written = format!("{SHAPES}{written}");
    let tried: Vec<Value> = TRIED.iter().copied().map(mm).collect();
    let answered = answers(
        &format!("{DEFINITIONS}{written}\n"),
        "Top",
        &solve_kinds(),
        Some(&candidates(&[("Top.u", &tried), (x, &tried)])),
        &[at],
    );
    let [HostAnswer::Value(at)] = answered.as_slice() else {
        panic!("`{at}` answers a placement, not {answered:?}");
    };
    let held = Value::Geometry(re_expressed(std::slice::from_ref(at), cube(1.0)));
    assert_given(
        &written,
        "Top",
        &["Top.u", x],
        TRIED,
        &[
            ("Top.u", millimetres(6.0)),
            (x, millimetres(8.0)),
            (parameter, HostAnswer::Value(Value::List(vec![held]))),
        ],
    );
}

/// A shape given by path to a sub that the giver's own unknown moves is
/// given to that sub's solve in the sub's frame, as one given by name is. So
/// that solve takes in the giver's trial before it opens a view of its own,
/// and neither waits on the other: with no guard and under one, written one
/// instance further out, and through a sub of a generic definition, where
/// the argument has no known type.
#[test]
fn a_shape_given_below_a_placement_an_outer_unknown_decides_nests() {
    let at = moved_by("self.u");
    for guard in ["", "where self.g"] {
        assert_shape_nested(
            &format!(
                "structure def Top {{ param g : Bool = true  param u : Length = auto  constraint \
                 self.m.x == u + 2mm  sub m : MidL {{ leaf.l = [box(1mm, 1mm, 1mm)] {guard} }} at \
                 {at} }}"
            ),
            "Top.m.x",
            "Top.m.leaf.l",
            "Top/at[m]",
        );
    }
    assert_shape_nested(
        &format!(
            "structure def HoldL {{ sub m : MidL }}\n\
             structure def Top {{ param u : Length = auto  constraint self.h.m.x == u + 2mm  sub \
             h : HoldL {{ m.leaf.l = [box(1mm, 1mm, 1mm)] }} at {at} }}"
        ),
        "Top.h.m.x",
        "Top.h.m.leaf.l",
        "Top/at[h]",
    );
    assert_shape_nested(
        &format!(
            "structure def Top {{ param u : Length = auto  constraint self.o.g.x == u + 2mm  sub \
             o : OuterL {{ g.leaf.l = [box(1mm, 1mm, 1mm)] }} at {at} }}"
        ),
        "Top.o.g.x",
        "Top.o.g.leaf.l",
        "Top/at[o]",
    );
}

/// A length given by path where its type is not known is never taken for a
/// shape that a placement cannot place.
#[test]
fn a_length_of_no_known_type_given_below_a_placement_is_as_given() {
    assert_given(
        &format!(
            "{SHAPES}structure def GenN<T: Tr> {{ param x : Length = auto  sub leaf : LeafL  \
             constraint x == 2 * self.leaf.n }}\n\
             structure def OuterN {{ sub g : GenN<Foo> }}\n\
             structure def Top {{ param u : Length = auto  constraint self.o.g.x == u + 2mm  sub \
             o : OuterN {{ g.leaf.n = 4mm }} at {} }}",
            moved_by("self.u")
        ),
        "Top",
        &["Top.u", "Top.o.g.x"],
        &[5.0, 6.0, 7.0, 8.0],
        &[
            ("Top.u", millimetres(6.0)),
            ("Top.o.g.x", millimetres(8.0)),
            ("Top.o.g.leaf.n", millimetres(4.0)),
        ],
    );
}

/// The other side of the same rule: a shape is given to a solve in the frame
/// of the solve's own instance, so the `at` of the sub it goes on to, which
/// that solve's own unknown decides here, is not waited on.
#[test]
fn a_shape_given_through_a_sub_the_instance_s_own_unknown_places() {
    assert_given(
        &format!(
            "{SHAPES}structure def MidOwn {{ param x : Length = auto  sub leaf : LeafL at {}  \
             constraint x == 6mm * self.leaf.l.count }}\n\
             structure def Top {{ sub m : MidOwn {{ leaf.l = [box(1mm, 1mm, 1mm)] }} }}",
            moved_by("self.x")
        ),
        "Top",
        &["Top.m.x"],
        &[5.0, 6.0, 7.0, 8.0],
        &[("Top.m.x", millimetres(6.0))],
    );
}

/// What the placement above a solve is decides what that solve is given: a
/// placement that waits on the solve's own answer is a cycle, one with no
/// value gives the solve none, and a failed one blocks it. By path each is
/// as by name.
#[test]
fn a_placement_with_no_value_above_a_solve_reaches_it_by_path_as_by_name() {
    let member = |name: &str| PathStep::Member(PathName::new(name).expect("an identifier"));
    for (mid, given, by) in [
        ("MidL", "leaf.l", vec![member("leaf"), member("l")]),
        ("ByNameL", "l", vec![member("l")]),
    ] {
        let below = |at: &str| {
            format!(
                "{SHAPES}structure def Top {{ param q : Length  sub m : {mid} {{ {given} = \
                 [box(1mm, 1mm, 1mm)] }} at {at} }}"
            )
        };
        let assert_below = |at: &str, expected: &[(&str, HostAnswer)]| {
            assert_given(&below(at), "Top", &["Top.m.x"], &[5.0, 8.0], expected);
        };
        assert_below(
            &moved_by("self.m.x"),
            &[("Top.m.x", cycle()), ("Top/at[m]", cycle())],
        );
        // `x` is left undecided, so its own constraint is undetermined of
        // the class of an undecided unknown.
        assert_below(
            &moved_by("self.q"),
            &[
                ("Top.m.x", HostAnswer::Value(Value::Undef)),
                (
                    "Top.m/constraint[0]",
                    HostAnswer::Verdict(VerdictAnswer::Undetermined(Class::Other)),
                ),
            ],
        );
        let blocked = SolveFailure::Blocked {
            by: BlockedAt::Below(by),
            constraints: Vec::new(),
        };
        assert_below(
            "auto",
            &[("Top.m.x", failed(AnswerFailure::Solve(blocked)))],
        );
    }
}
