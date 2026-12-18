//! I3. Inline or wrapped in a function, the same answer.
//!
//! **The two ways.** A call of a user function, and the function's body
//! with the arguments written in place of its parameters.
//!
//! **The map.** The same path on both sides for the cell, the constraint
//! over it where it is a `Bool`, and the root's summary. An instance the
//! body makes is one call deeper when the body is wrapped:
//! `Top.d/made[0,0]` for the call is `Top.d/made[0]` for the body.
//!
//! **Left out.** Nothing. The class is compared too: a function's parameter
//! keeps the class of the argument it was bound to (instances PRD D10(d)).
//!
//! **Side condition.** Each parameter is used exactly once, outside any
//! arm of an `if` and any quantifier's body. The functions here are one
//! operator over their parameters, an operator under an operator, and a
//! constructor call.
//!
//! **Varied.** The operator, and each argument: a parameter with a value,
//! one with none, a cell that reads a ring, a literal. One family passes an
//! unknown on trial through the function into a made instance whose
//! constraint bears on it.

use reify_ir::Value;

use crate::bench::{self, BOOLS, Case, INTS, Member};
use crate::expr::{Expr, Op, Type};
use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::program::{Program, mm};
use crate::reached::Reach;
use crate::said::values_said;

pub const LAW: Law = Law {
    entry: "I3",
    name: "a function call, or its body written out",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Blocked,
        Reach::Satisfied,
        Reach::Violated,
        Reach::Undetermined,
        Reach::SummaryViolated,
        Reach::Solved,
    ],
};

const PER_PROGRAM: usize = 16;

const PLATE: &str = "structure def Plate { param t : Length   constraint t >= 3mm   pub let w = 40mm }\n\
     fn mk(t : Length) -> Plate { Plate(t: t) }\n";

/// A function of two parameters `p` and `q`.
struct Function {
    name: String,
    takes: Type,
    gives: Type,
    body: Expr,
}

impl Function {
    fn text(&self) -> String {
        let (takes, gives) = (type_name(self.takes), type_name(self.gives));
        format!(
            "fn {}(p : {takes}, q : {takes}) -> {gives} {{ {} }}\n",
            self.name, self.body
        )
    }

    fn inlined(&self, p: &Expr, q: &Expr) -> Expr {
        // Neither argument reads a name `p` or `q`: the bench declares none.
        self.body.substituted("p", p).substituted("q", q)
    }
}

fn type_name(of: Type) -> &'static str {
    match of {
        Type::Int => "Int",
        Type::Bool => "Bool",
    }
}

/// One function per operator, `p op q`, and two with an operator under a
/// second one.
fn functions() -> Vec<Function> {
    let (p, q) = (Expr::atom("p"), Expr::atom("q"));
    let mut functions: Vec<Function> = Op::ALL
        .into_iter()
        .enumerate()
        .map(|(k, op)| Function {
            name: format!("f{k}"),
            takes: op.takes(),
            gives: op.gives(),
            body: Expr::binary(op, p.clone(), q.clone()),
        })
        .collect();
    functions.push(Function {
        name: "g0".to_owned(),
        takes: Type::Int,
        gives: Type::Bool,
        body: Expr::binary(
            Op::Less,
            Expr::binary(Op::Mul, p.clone(), Expr::atom("2")),
            Expr::binary(Op::Add, q.clone(), Expr::atom("1")),
        ),
    });
    functions.push(Function {
        name: "g1".to_owned(),
        takes: Type::Bool,
        gives: Type::Bool,
        body: Expr::not(Expr::binary(Op::And, p, q)),
    });
    functions
}

fn pairs() -> Vec<Pair> {
    let functions = functions();
    let mut cases = Vec::new();
    for function in &functions {
        let atoms: &[&str] = match function.takes {
            Type::Int => &INTS,
            Type::Bool => &BOOLS,
        };
        for p in atoms {
            for q in atoms {
                cases.push(case(cases.len(), function, &Expr::atom(p), &Expr::atom(q)));
            }
        }
    }
    for argument in ["5mm", "1mm", "lu"] {
        cases.push(made(cases.len(), argument));
    }
    let mut before: String = functions.iter().map(Function::text).collect();
    before.push_str(PLATE);
    let mut pairs = bench::pairs(&before, &cases, PER_PROGRAM, false);
    pairs.extend(an_unknown_passed_through());
    pairs
}

fn case(k: usize, function: &Function, p: &Expr, q: &Expr) -> Case {
    let cell = format!("x{k}");
    let call = Expr::Call(function.name.clone(), vec![p.clone(), q.clone()]);
    let body = function.inlined(p, q);
    let members = |written: &Expr| {
        let mut members = vec![Member::cell(&cell, written)];
        if function.gives == Type::Bool {
            members.push(Member::constraint(written));
        }
        members
    };
    Case {
        what: format!(
            "{cell}: {call} against {body}, with {}",
            function.text().trim_end()
        ),
        left: members(&call),
        right: members(&body),
        also: Vec::new(),
    }
}

/// A constructor call wrapped in `mk`, and written inline.
fn made(k: usize, argument: &str) -> Case {
    let (cell, read) = (format!("d{k}"), format!("w{k}"));
    let below = |chain: &str| {
        ["", ".t", "/constraint[0]", "/arguments"]
            .map(|rest| format!(".{cell}/made[{chain}]{rest}"))
    };
    let members = |call: String| {
        vec![
            Member::cell(&cell, call),
            Member::cell(&read, format!("{cell}.w")),
        ]
    };
    Case {
        what: format!("{cell}: mk({argument}) against Plate(t: {argument})"),
        left: members(format!("mk({argument})")),
        right: members(format!("Plate(t: {argument})")),
        also: below("0,0").into_iter().zip(below("0")).collect(),
    }
}

/// An unknown of the root passed through `mk` into a made plate, whose
/// `t >= 3mm` is inside the root either way and so bears on it; under each
/// list of candidates.
fn an_unknown_passed_through() -> Vec<Pair> {
    let program = |call: &str| {
        format!(
            "{PLATE}structure def Asm {{\n    let s : Length = auto\n    constraint s >= 1mm\n    \
             let d = {call}\n}}\n"
        )
    };
    let lists: [&[Value]; 4] = [
        &[mm(3.0)],
        &[mm(2.0), mm(3.0)],
        &[mm(0.5), mm(2.0)],
        &[mm(4.0), mm(3.0)],
    ];
    lists
        .into_iter()
        .map(|tried| Pair {
            what: format!(
                "an unknown passed through mk, tried at {}",
                values_said(tried)
            ),
            left: Program::new(program("mk(s)"), &["Asm"]).trying("Asm.s", tried),
            right: Program::new(program("Plate(t: s)"), &["Asm"]).trying("Asm.s", tried),
            held: vec![
                Held::at("Asm.s"),
                Held::at("Asm/constraint[0]"),
                Held::at("Asm/summary"),
                Held::between("Asm.d/made[0,0].t", "Asm.d/made[0].t"),
                Held::between(
                    "Asm.d/made[0,0]/constraint[0]",
                    "Asm.d/made[0]/constraint[0]",
                ),
            ],
            left_out: LeftOut::nothing(),
        })
        .collect()
}
