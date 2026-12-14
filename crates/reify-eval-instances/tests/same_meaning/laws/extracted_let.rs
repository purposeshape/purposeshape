//! I4. Extracting a subexpression into a `let` keeps values and cycles.
//!
//! **The two ways.** `let x = C[e]`, and `let t = e` with `let x = C[t]`,
//! for a subexpression `e` outside every arm of an `if` and every
//! quantifier's body. `e` may be the whole expression, or a constructor
//! call whose value a field is read out of.
//!
//! **The map.** The same path on both sides for the cell, the constraint
//! over it where it is a `Bool`, and the root's summary. An instance the
//! subexpression makes moves with it, from below the cell to below the new
//! `let`: `Top.x/made[0]` is `Top.t/made[0]`.
//!
//! **Left out.** The class of an undetermined verdict: a cell computes its
//! class from every undefined thing its unit read, so splitting a unit can
//! change it (instances PRD 5.4; catalogue question Q-I4, left as it was).
//! The summary's count of failed members is held exactly, with the new
//! `let` counted where it failed.
//!
//! **Varied.** The operator, and each operand: a parameter with a value,
//! one with none, a cell that reads a ring; the subexpression taken is the
//! whole, an operand, or a condition.

use crate::bench::{self, Case, Member};
use crate::expr::{Expr, Op, Type, over_atoms};
use crate::laws::Law;
use crate::pair::Pair;
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I4",
    name: "a subexpression extracted into a let",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Blocked,
        Reach::Satisfied,
        Reach::Violated,
        Reach::Undetermined,
        Reach::SummaryViolated,
        Reach::SummaryFailed,
    ],
};

const PER_PROGRAM: usize = 16;

const PLATE: &str =
    "structure def Plate { param t : Length   constraint t >= 3mm   pub let double = t * 2 }\n";

fn pairs() -> Vec<Pair> {
    let mut cases = Vec::new();
    for (of, expression) in expressions(&bench::INTS, &bench::BOOLS) {
        for place in 0..expression.extractions("t").len() {
            let k = cases.len();
            let (part, rest) = expression.extractions(&format!("t{k}")).swap_remove(place);
            cases.push(case(k, of, &expression, &part, &rest));
        }
    }
    for argument in ["5mm", "1mm", "lu"] {
        cases.push(made(cases.len(), argument));
    }
    bench::pairs(PLATE, &cases, PER_PROGRAM, true)
}

fn expressions(ints: &[&str], bools: &[&str]) -> Vec<(Type, Expr)> {
    let over = |of| {
        over_atoms(of, ints, bools)
            .into_iter()
            .map(move |expression| (of, expression))
    };
    let mut expressions: Vec<(Type, Expr)> = over(Type::Int).chain(over(Type::Bool)).collect();
    for condition in bools {
        let arms = (Expr::atom("a"), Expr::atom("u"));
        expressions.push((
            Type::Int,
            Expr::if_then_else(Expr::atom(condition), arms.0, arms.1),
        ));
        expressions.push((Type::Bool, Expr::not(Expr::atom(condition))));
    }
    for inner in over_atoms(Type::Int, ints, bools) {
        expressions.push((Type::Bool, Expr::binary(Op::Less, inner, Expr::atom("1"))));
    }
    expressions
}

fn case(k: usize, of: Type, expression: &Expr, part: &Expr, rest: &Expr) -> Case {
    let cell = format!("x{k}");
    let members = |written: &Expr| {
        let mut members = vec![Member::cell(&cell, written)];
        if of == Type::Bool {
            members.push(Member::constraint(written));
        }
        members
    };
    let mut right = vec![Member::cell(&format!("t{k}"), part)];
    right.extend(members(rest));
    Case {
        what: format!("{cell}: {expression}, with {part} extracted as t{k}: {rest}"),
        left: members(expression),
        right,
        also: Vec::new(),
    }
}

/// A constructor call a field is read out of, inline and named first.
fn made(k: usize, argument: &str) -> Case {
    let (cell, named) = (format!("x{k}"), format!("t{k}"));
    let call = format!("Plate(t: {argument})");
    let below = |holder: &str| {
        ["", ".t", "/constraint[0]", "/arguments"].map(|rest| format!(".{holder}/made[0]{rest}"))
    };
    Case {
        what: format!("{cell}: {call}.double, with the call extracted as {named}"),
        left: vec![Member::cell(&cell, format!("{call}.double"))],
        right: vec![
            Member::cell(&named, &call),
            Member::cell(&cell, format!("{named}.double")),
        ],
        also: below(&cell).into_iter().zip(below(&named)).collect(),
    }
}
