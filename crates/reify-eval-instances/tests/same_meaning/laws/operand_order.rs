//! I7. Operand order never matters, and a failure is never absorbed.
//!
//! **The two ways.** An expression, and the same expression with the
//! operands of one `+`, `*`, `==`, `and` or `or` changed places, or with the
//! list of one quantifier reversed.
//!
//! **The map.** The same path on both sides: the cell holding the
//! expression, the constraint over it where it is a `Bool`, and the root's
//! summary.
//!
//! **Left out.** Nothing: values, verdict states, classes and which cells
//! fail are all compared. Regrouping (`(a + b) + c` against `a + (b + c)`)
//! is no part of the law.
//!
//! **Varied.** Each operand is a parameter with a value, one with none, a
//! cell that reads a ring, or a literal, so an operand that fails or is
//! undefined stands on either side of one that decides the result alone
//! (`off and rc`, `on or ub`). Each such expression is also walked under a
//! second operator, under a `not`, as a condition and in an arm.

use crate::bench::{self, BOOLS, Case, INTS, Member};
use crate::expr::{BOUND, Expr, Op, Quantifier, Type, over_atoms};
use crate::laws::Law;
use crate::pair::Pair;
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I7",
    name: "operand order",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Blocked,
        Reach::Satisfied,
        Reach::Violated,
        Reach::Undetermined,
        Reach::SummaryViolated,
        Reach::SummaryUndetermined,
    ],
};

const PER_PROGRAM: usize = 16;

fn pairs() -> Vec<Pair> {
    let mut cases = Vec::new();
    for (of, expression) in expressions() {
        for swapped in expression.with_operands_swapped() {
            // Each swap of two atoms comes up from both orders; one is enough.
            if expression.to_string() < swapped.to_string() {
                cases.push(case(cases.len(), of, &expression, &swapped));
            }
        }
    }
    bench::pairs("", &cases, PER_PROGRAM, false)
}

fn expressions() -> Vec<(Type, Expr)> {
    let over = |of| {
        over_atoms(of, &INTS, &BOOLS)
            .into_iter()
            .map(move |expression| (of, expression))
    };
    let mut expressions: Vec<(Type, Expr)> = over(Type::Int).chain(over(Type::Bool)).collect();
    expressions.extend(quantified());
    let nested: Vec<(Type, Expr)> = expressions.iter().flat_map(placed_deeper).collect();
    expressions.extend(nested);
    expressions
}

/// Each quantifier over each two-element list of the bench's `Int`s.
fn quantified() -> Vec<(Type, Expr)> {
    let positive = Expr::binary(Op::Less, Expr::atom("0"), Expr::atom(BOUND));
    let mut expressions = Vec::new();
    for quantifier in [Quantifier::Forall, Quantifier::Exists] {
        for first in INTS {
            for second in INTS {
                let list = vec![Expr::atom(first), Expr::atom(second)];
                expressions.push((
                    Type::Bool,
                    Expr::quantified(quantifier, list, positive.clone()),
                ));
            }
        }
    }
    expressions
}

/// `expression` under a second operator, under a `not`, as a condition and
/// in an arm.
fn placed_deeper((of, expression): &(Type, Expr)) -> Vec<(Type, Expr)> {
    let inner = expression.clone();
    let one = || Expr::atom("1");
    match of {
        Type::Int => vec![
            (Type::Int, Expr::binary(Op::Sub, inner.clone(), one())),
            (Type::Bool, Expr::binary(Op::Less, one(), inner.clone())),
            (
                Type::Int,
                Expr::if_then_else(Expr::atom("on"), inner, one()),
            ),
        ],
        Type::Bool => vec![
            (Type::Bool, Expr::not(inner.clone())),
            (
                Type::Bool,
                Expr::binary(Op::And, inner.clone(), Expr::atom("on")),
            ),
            (Type::Int, Expr::if_then_else(inner, one(), Expr::atom("0"))),
        ],
    }
}

fn case(k: usize, of: Type, expression: &Expr, swapped: &Expr) -> Case {
    let cell = format!("x{k}");
    let members = |written: &Expr| {
        let mut members = vec![Member::cell(&cell, written)];
        if of == Type::Bool {
            members.push(Member::constraint(written));
        }
        members
    };
    Case {
        what: format!("{cell}: {expression} against {swapped}"),
        left: members(expression),
        right: members(swapped),
        also: Vec::new(),
    }
}
