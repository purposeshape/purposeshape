//! I6. A constraint in a sub's braces equals the same constraint in a copy
//! of the definition.
//!
//! **The two ways.** `sub m : D { constraint C }`, and `sub m : D2` where
//! `D2` is `D` with `C` added as its last member.
//!
//! **The map.** The same path on both sides, except for the constraint
//! itself: `Asm.m/braces/constraint[0]` is `Asm.m/constraint[k]`, with `k`
//! the number of constraints `D` has.
//!
//! **Left out.** The sub read as a value, which names its definition, and
//! `/problem`, which lists the constraint where it is written.
//!
//! **Side condition.** `C` is over `D`'s members only. It reads them by
//! bare name, which in a sub's braces means the instance's own member
//! first.
//!
//! **Varied.** Whether the constraint holds, is broken, or reads a member
//! given an undefined argument. Whether `D` has an unknown the constraint
//! bears on, under each list of candidates: the braces' constraint is
//! inside the instance, as the copy's is, so both decide alike.

use reify_ir::Value;

use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::program::{Program, mm};
use crate::reached::Reach;
use crate::said::values_said;

pub const LAW: Law = Law {
    entry: "I6",
    name: "a constraint in a sub's braces, or in a copy of the definition",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Satisfied,
        Reach::Violated,
        Reach::Undetermined,
        Reach::SummaryViolated,
        Reach::SummaryUndetermined,
        Reach::Solved,
    ],
};

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for argument in ["", "x = 8mm", "x = 2mm", "x = self.u", "x = undef"] {
        for constraint in ["x >= 5mm", "x <= 5mm", "x * 2 >= 5mm"] {
            pairs.push(over_a_parameter(argument, constraint));
        }
    }
    let lists: [&[Value]; 5] = [
        &[mm(12.0), mm(25.0), mm(20.0)],
        &[mm(20.0)],
        &[mm(12.0)],
        &[mm(25.0), mm(12.0)],
        &[mm(20.0), mm(12.0)],
    ];
    for constraint in ["s >= 20mm", "s <= 12mm", "s >= 30mm"] {
        for tried in lists {
            pairs.push(over_an_unknown(constraint, tried));
        }
    }
    pairs
}

/// The two programs: `body` is `D`'s members, `braces` what the sub's
/// braces hold beside the constraint, which may be nothing.
fn programs(body: &str, braces: &str, constraint: &str) -> (Program, Program) {
    let asm = |sub: String| format!("structure def Asm {{\n    param u : Length\n    {sub}\n}}\n");
    let left = format!(
        "structure def D {{ {body} }}\n{}",
        asm(format!(
            "sub m : D {{ {braces}   constraint {constraint} }}"
        ))
    );
    let sub = if braces.is_empty() {
        "sub m : D2".to_owned()
    } else {
        format!("sub m : D2 {{ {braces} }}")
    };
    let right = format!(
        "structure def D2 {{ {body}   constraint {constraint} }}\n{}",
        asm(sub)
    );
    (Program::new(left, &["Asm"]), Program::new(right, &["Asm"]))
}

fn over_a_parameter(argument: &str, constraint: &str) -> Pair {
    let (left, right) = programs(
        "param x : Length = 6mm   constraint x >= 1mm",
        argument,
        constraint,
    );
    let mut held: Vec<Held> = [
        "Asm.m.x",
        "Asm.m/constraint[0]",
        "Asm.m/arguments",
        "Asm.m/summary",
        "Asm/summary",
    ]
    .into_iter()
    .map(Held::at)
    .collect();
    held.push(Held::between(
        "Asm.m/braces/constraint[0]",
        "Asm.m/constraint[1]",
    ));
    Pair {
        what: format!(
            "`constraint {constraint}` in the braces of a sub given `{argument}`, and in a copy \
             of its definition"
        ),
        left,
        right,
        held,
        left_out: LeftOut::nothing(),
    }
}

fn over_an_unknown(constraint: &str, tried: &[Value]) -> Pair {
    let (left, right) = programs(
        "param s : Length = auto   constraint s >= 4mm   constraint s <= 22mm",
        "",
        constraint,
    );
    let mut held: Vec<Held> = [
        "Asm.m.s",
        "Asm.m/constraint[0]",
        "Asm.m/constraint[1]",
        "Asm.m/summary",
        "Asm/summary",
    ]
    .into_iter()
    .map(Held::at)
    .collect();
    held.push(Held::between(
        "Asm.m/braces/constraint[0]",
        "Asm.m/constraint[2]",
    ));
    Pair {
        what: format!(
            "`constraint {constraint}` over the sub's own unknown, tried at {}, in the braces \
             and in a copy of the definition",
            values_said(tried)
        ),
        left: left.trying("Asm.m.s", tried),
        right: right.trying("Asm.m.s", tried),
        held,
        left_out: LeftOut::nothing(),
    }
}
