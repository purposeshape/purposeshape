//! I10. A quantifier answers as its unrolled form, and the conjunction of a
//! `forall` block's verdicts equals the verdict of the `forall` expression.
//!
//! **The two ways.** First: `forall i in [e1, e2]: q(i)` and
//! `q(e1) and q(e2)`; `exists` and `or` likewise. Second: the block
//! `forall v in [e1, e2] : constraint q(v)` and the one constraint
//! `constraint forall v in [e1, e2]: q(v)`.
//!
//! **The map.** First: the same path on both sides for the cell, the
//! constraint and the root's summary. Second: the block's verdicts
//! `Top/constraint[k][0]`, `Top/constraint[k][1]` and so on, taken
//! together, are the expression's verdict `Top/constraint[k]`: failed if any failed, else violated if any is, else
//! undetermined if any is, else satisfied.
//!
//! **Left out.** First: nothing. Second: the summary, which counts one
//! verdict per element for the block and one for the expression, by ruling;
//! and the class.
//!
//! **Varied.** The quantifier, its body, and each element of a literal list
//! of one to three: a parameter with a value, one with none, a cell that
//! reads a ring, a literal. One body decides the quantifier by a literal at
//! an element that is 0 and reads a failing cell at every other, so a later
//! element is read after an earlier one decided.

use crate::bench::{self, Case, INTS, Member};
use crate::expr::{BOUND, Expr, Op, Quantifier};
use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I10",
    name: "a quantifier, or its unrolled form",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Blocked,
        Reach::Satisfied,
        Reach::Violated,
        Reach::Undetermined,
        Reach::SummaryViolated,
    ],
};

const PER_PROGRAM: usize = 16;

/// The most elements a list has.
const LONGEST: usize = 3;

fn pairs() -> Vec<Pair> {
    let lists = lists(LONGEST);
    let mut cases = Vec::new();
    for quantifier in [Quantifier::Forall, Quantifier::Exists] {
        for body in bodies(quantifier) {
            for list in &lists {
                let whole = Expr::quantified(quantifier, list.clone(), body.clone());
                cases.push(case(cases.len(), &whole));
            }
        }
    }
    let mut pairs = bench::pairs("", &cases, PER_PROGRAM, false);
    pairs.extend(blocks_and_expressions(&lists));
    pairs
}

/// What a body of `quantifier` says of its element. The last decides the
/// quantifier by a literal at an element that is 0, and reads a cell on a
/// ring at every other: a later element is read all the same.
fn bodies(quantifier: Quantifier) -> Vec<Expr> {
    let element = || Expr::atom(BOUND);
    let deciding = match quantifier {
        Quantifier::Forall => "false",
        Quantifier::Exists => "true",
    };
    vec![
        Expr::binary(Op::Less, Expr::atom("0"), element()),
        Expr::binary(Op::Equal, element(), Expr::atom("a")),
        Expr::if_then_else(
            Expr::binary(Op::Equal, element(), Expr::atom("0")),
            Expr::atom(deciding),
            Expr::atom("rc"),
        ),
    ]
}

/// Every list of one to `longest` of the bench's `Int`s.
fn lists(longest: usize) -> Vec<Vec<Expr>> {
    let mut lists: Vec<Vec<Expr>> = Vec::new();
    let mut of_one_length: Vec<Vec<Expr>> = vec![Vec::new()];
    for _ in 0..longest {
        of_one_length = of_one_length
            .iter()
            .flat_map(|list| {
                INTS.iter().map(move |atom| {
                    let mut longer = list.clone();
                    longer.push(Expr::atom(atom));
                    longer
                })
            })
            .collect();
        lists.extend(of_one_length.iter().cloned());
    }
    lists
}

fn case(k: usize, quantified: &Expr) -> Case {
    let cell = format!("x{k}");
    let unrolled = quantified
        .unrolled()
        .expect("the expression is a quantifier");
    let members = |written: &Expr| vec![Member::cell(&cell, written), Member::constraint(written)];
    Case {
        what: format!("{cell}: {quantified} against {unrolled}"),
        left: members(quantified),
        right: members(&unrolled),
        also: Vec::new(),
    }
}

/// How many blocks one program holds.
const BLOCKS_PER_PROGRAM: usize = 12;

/// The block form of `0 < v` over each of `lists`, and its expression
/// form, several lists to a program.
fn blocks_and_expressions(lists: &[Vec<Expr>]) -> Vec<Pair> {
    let root = bench::ROOT;
    lists
        .chunks(BLOCKS_PER_PROGRAM)
        .map(|lists| {
            let written: Vec<String> = lists.iter().map(|list| listed(list)).collect();
            let held = lists
                .iter()
                .enumerate()
                .map(|(k, list)| {
                    let each: Vec<String> = (0..list.len())
                        .map(|element| format!("{root}/constraint[{k}][{element}]"))
                        .collect();
                    Held::together(&each, &format!("{root}/constraint[{k}]"))
                })
                .collect();
            let blocks: Vec<Member> = written
                .iter()
                .map(|list| Member::Block(format!("forall v in [{list}] : constraint 0 < v")))
                .collect();
            let expressions: Vec<Member> = written
                .iter()
                .map(|list| Member::constraint(format!("forall v in [{list}]: 0 < v")))
                .collect();
            Pair {
                what: format!(
                    "a forall block and the forall expression, over each of [{}]",
                    written.join("], [")
                ),
                left: bench::program("", blocks.iter()),
                right: bench::program("", expressions.iter()),
                held,
                left_out: LeftOut::class(),
            }
        })
        .collect()
}

fn listed(list: &[Expr]) -> String {
    let elements: Vec<String> = list.iter().map(ToString::to_string).collect();
    elements.join(", ")
}
