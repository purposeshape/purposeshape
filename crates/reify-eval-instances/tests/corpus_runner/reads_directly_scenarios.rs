//! Which unknowns the default chooses, where the objectives below their
//! owner decide it (docs/solve-specification.md 1, "Reads directly", and
//! 2.2, "Third"; introduced by #13160): the default chooses a real unknown
//! only where no used objective reads it directly, and an objective reads
//! it directly where its value can reach the objective without passing
//! through another unknown some solve decides. That holds by whatever route
//! the value comes: an argument by name or by path, its guard, whether the
//! sub is there, what its braces read, one instance down or several.

use reify_eval_instances::{DecisionAnswer, HostAnswer, ReasonAnswer, SettledBy};
use reify_ir::Value;

use crate::decision_nodes::decision_node;
use crate::ordered_answers::{answers, candidates, mm};
use crate::scenario_builders::path;
use crate::solving::solve_kinds;

/// What the models are made of: `Beam` decides its own `k` from the `len`
/// it is given. `Follows` minimises the length it is given. `Flat`
/// minimises a value that is 5 mm for every length of 5 mm or more, so it
/// reads the length and tells none of the allowed ones apart, and `Bolted`
/// does the same of a structure value. The others hold these one or two
/// subs down, or have no objective.
const DEFINITIONS: &str = "structure def Beam { param len : Length  param k : Length = auto  \
                           constraint k >= 0mm  constraint k <= len  minimize k }\n\
                           pub structure def Follows { param t : Length = 1mm  minimize t }\n\
                           pub structure def Flat { param t : Length = 5mm  minimize min(t, 5mm) }\n\
                           structure def MidF { sub leaf : Follows }\n\
                           structure def MidFlat { sub leaf : Flat }\n\
                           structure def HoldF { sub m : MidF }\n\
                           structure def HoldFlat { sub m : MidFlat }\n\
                           structure def LeafD { param t : Length = 1mm }\n\
                           structure def Bolt { param d : Length = 1mm }\n\
                           pub structure def Bolted { param b : Bolt  minimize min(b.d, 5mm) }\n";

/// `Top` with its own unknown `u`, from 10 to 100 mm, and `rest`.
fn top_with_u(rest: &str) -> String {
    format!(
        "structure def Top {{ param u : Length = auto  constraint u >= 10mm  constraint u <= \
         100mm  {rest} }}\n"
    )
}

/// `Top` with its own unknown `u` given to an `Inner` as `v`, and that
/// `Inner`, which holds `rest`.
fn top_with_inner(rest: &str) -> String {
    format!(
        "structure def Inner {{ param v : Length = 20mm  {rest} }}\n{}",
        top_with_u("sub o : Inner { v = self.u }")
    )
}

/// The decision of `unknown` in [`DEFINITIONS`] and `written`, which
/// defines `Top`, the reference trying 5, 10, 55, 100 and 105 mm for it and
/// 0 and 5 mm for each of `inner`: the same whether the unknown or its
/// decision is asked first, each on a fresh host.
fn decision(written: &str, unknown: &str, inner: &[&str]) -> DecisionAnswer {
    let source = format!("{DEFINITIONS}{written}");
    let tried = [5.0, 10.0, 55.0, 100.0, 105.0].map(mm);
    let tried_inside = [0.0, 5.0].map(mm);
    let lists: Vec<(&str, &[Value])> = [(unknown, tried.as_slice())]
        .into_iter()
        .chain(inner.iter().map(|at| (*at, tried_inside.as_slice())))
        .collect();
    let listed = candidates(&lists);
    let node = decision_node(&path(unknown))
        .unwrap_or_else(|| panic!("`{unknown}` is an unknown's path"))
        .to_string();
    let asked = |paths: &[&str]| answers(&source, "Top", &solve_kinds(), Some(&listed), paths);
    let in_order = asked(&[unknown, &node]);
    let mut in_reverse = asked(&[&node, unknown]);
    in_reverse.reverse();
    assert_eq!(in_order, in_reverse, "asked in either order of\n{written}");
    match in_order.into_iter().next_back() {
        Some(HostAnswer::Decision(decision)) => decision,
        other => panic!("`{node}` answers a decision, not {other:?}, in\n{written}"),
    }
}

// Reproduces followup:12087:469b2a825e206479.
/// `u` reaches the objective only through the answer of `a`'s solve, so no
/// objective reads it directly and the default chooses it: by name, by
/// path, one or two subs down, in a keyed entry, through the argument's
/// guard or the sub's own, through a `let` or a sibling's member that a sub's
/// braces read, and where `a` and what reads it are one instance below the
/// owner of `u`.
#[test]
fn an_objective_reached_only_through_another_solve_leaves_the_unknown_to_the_default() {
    let beside = [
        "sub p : Follows { t = self.a.k }",
        "sub m : MidF { leaf.t = self.a.k }",
        "sub h : HoldF { m.leaf.t = self.a.k }",
        "sub xs : Keyed<MidF> { \"k\" => { leaf.t = self.a.k } }",
        "sub m : MidF { leaf.t = 1mm where self.a.k < 3mm }",
        "sub p : Follows where self.a.k < 3mm",
    ]
    .map(|rest| {
        (
            top_with_u(&format!("sub a : Beam {{ len = self.u }}  {rest}")),
            "Top.a.k",
        )
    });
    let inside = [
        "sub p : Follows { t = self.a.k }",
        "let w = self.a.k  sub p : Follows { t = self.w }",
        "sub m : MidF { leaf.t = self.a.k }",
        "let w = self.a.k  sub p : LeafD { constraint t >= self.w - 200mm  minimize min(self.w, \
         5mm) }",
        "sub leaf : LeafD { t = self.a.k }  sub p : LeafD { minimize self.leaf.t }",
    ]
    .map(|rest| {
        (
            top_with_inner(&format!("sub a : Beam {{ len = self.v }}  {rest}")),
            "Top.o.a.k",
        )
    });
    for (written, inner) in beside.iter().chain(&inside) {
        match decision(written, "Top.u", &[inner]) {
            DecisionAnswer::Decided {
                value,
                settled_by: SettledBy::Default { .. },
                ..
            } => assert!(
                value
                    .as_f64()
                    .is_some_and(|metres| (metres - 0.055).abs() < 1e-9),
                "the default chooses the middle, 55 mm, not {value:?}, in\n{written}"
            ),
            other => panic!("the default decides `u`, not {other:?}, in\n{written}"),
        }
    }
}

/// An objective that reads the unknown directly, by any one route, leaves
/// what it does not tell apart not unique: the default does not choose it.
/// Each of these minimises a value that is 5 mm for every length allowed.
/// By the argument's value and by its guard, by name and by path; by
/// whether the sub is there; one instance down; by both kinds of route at
/// once; and for an unknown that is an `auto` written for a sub, as the
/// whole argument, by path, or inside a constructor's call. No ruling
/// covers the rows with a `where`: specification 1 gives the route through
/// a guard or a count as PROPOSED, and its Part 5, point 21, leaves it open.
#[test]
fn an_unknown_an_objective_reads_directly_is_not_left_to_the_default() {
    let beside = [
        "sub p : Flat { t = self.u }",
        "sub m : MidFlat { leaf.t = self.u }",
        "sub h : HoldFlat { m.leaf.t = self.u }",
        "sub p : Flat { t = 6mm where self.u > 50mm }",
        "sub m : MidFlat { leaf.t = 6mm where self.u > 50mm }",
        "sub p : Flat where self.u > 1mm",
    ]
    .map(|rest| (top_with_u(rest), "Top.u", &[][..]));
    let inside = [
        "sub p : Flat { t = self.v }",
        "sub m : MidFlat { leaf.t = self.v }",
        "sub p : LeafD { constraint t >= self.v - 200mm  minimize min(self.v, 5mm) }",
        "sub leaf : LeafD { t = self.v }  sub p : LeafD { minimize min(self.leaf.t, 5mm) }",
    ]
    .map(|rest| (top_with_inner(rest), "Top.u", &[][..]));
    let by_both = [(
        top_with_u("sub a : Beam { len = self.u }  sub m : MidFlat { leaf.t = self.a.k + self.u }"),
        "Top.u",
        &["Top.a.k"][..],
    )];
    let written_auto = [
        ("sub p : Flat { t = auto }", "Top/auto[p.t]", "p.t"),
        (
            "sub m : MidFlat { leaf.t = auto }",
            "Top/auto[m.leaf.t]",
            "m.leaf.t",
        ),
        (
            "sub h : HoldFlat { m.leaf.t = auto }",
            "Top/auto[h.m.leaf.t]",
            "h.m.leaf.t",
        ),
        (
            "sub p = Bolted(b: Bolt(d: auto))",
            "Top/auto[p.b#0.d]",
            "p.b.d",
        ),
    ]
    .map(|(sub, unknown, read)| {
        let written = format!(
            "structure def Top {{ {sub}  constraint self.{read} >= 10mm  constraint self.{read} \
             <= 100mm }}\n"
        );
        (written, unknown, &[][..])
    });
    for (written, unknown, inner) in beside
        .iter()
        .chain(&inside)
        .chain(&by_both)
        .chain(&written_auto)
    {
        assert_eq!(
            decision(written, unknown, inner),
            DecisionAnswer::NotDecided(ReasonAnswer::NotUnique {
                shown: Box::new([mm(10.0), mm(55.0)]),
            }),
            "`{unknown}` in\n{written}"
        );
    }
}
