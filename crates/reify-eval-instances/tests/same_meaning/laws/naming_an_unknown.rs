//! I2. Naming an unknown changes nothing, and the call form and the braces
//! form of one sub agree.
//!
//! **The two ways.** An `auto` written as a sub's argument, in its braces
//! form `sub a : Beam { len = auto }` or its call form
//! `sub a = Beam(len: auto)`, and the same unknown named first,
//! `let n : Length = auto` with `sub a : Beam { len = n }`. And, with no
//! unknown at all, one argument written in the braces form and in the call
//! form.
//!
//! **The map.** The same path on both sides, except for the unknown itself:
//! unnamed it is `Asm/auto[a.len]`, named it is `Asm.n`. The candidates the
//! reference tries are listed at whichever of the two the program has.
//!
//! **Left out.** `/problem`, which lists the unknown where it is written.
//!
//! **Side condition.** The braces capture no bare name: an argument reads
//! the writer's members through `self`, which names the writer in both
//! forms.
//!
//! **Varied.** The candidates and their order, so the problem is forced or
//! has no answer. A constraint of the owner that agrees with the child's
//! bounds, contradicts them, or is absent. Whether the owner is the root or
//! a sub whose parent's constraint only checks. The unknown has the same
//! owner on both sides, so the same constraints bear; the reference tries
//! every candidate against them, on both sides alike.
//!
//! **Out of reach.** How a real solver chooses among several feasible
//! values (the solve plan, docs/prds/solve-on-the-core.md).

use reify_ir::Value;

use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::program::{Program, mm};
use crate::reached::Reach;
use crate::said::values_said;

pub const LAW: Law = Law {
    entry: "I2",
    name: "naming an unknown",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Satisfied,
        Reach::Violated,
        Reach::SummaryViolated,
        Reach::Solved,
    ],
};

const BEAM: &str = "structure def Beam { param len : Length = 50mm   constraint len >= 10mm   constraint len <= 100mm }\n";

/// How the unknown is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    Braces,
    Call,
    Named,
}

impl Written {
    fn members(self) -> &'static str {
        match self {
            Written::Braces => "    sub a : Beam { len = auto }\n",
            Written::Call => "    sub a = Beam(len: auto)\n",
            Written::Named => "    let n : Length = auto\n    sub a : Beam { len = n }\n",
        }
    }

    /// The unknown's path below its owner.
    fn unknown(self) -> &'static str {
        match self {
            Written::Braces | Written::Call => "/auto[a.len]",
            Written::Named => ".n",
        }
    }
}

/// A constraint of the owner over the beam's length, as a member line.
const OWNERS_CONSTRAINTS: [&str; 3] = [
    "",
    "    constraint self.a.len == 70mm\n",
    "    constraint self.a.len >= 200mm\n",
];

fn pairs() -> Vec<Pair> {
    let lists: [&[Value]; 6] = [
        &[mm(70.0)],
        &[mm(5.0), mm(70.0)],
        &[mm(50.0), mm(70.0)],
        &[mm(70.0), mm(50.0)],
        &[mm(200.0)],
        &[mm(5.0), mm(200.0)],
    ];
    let ways = [
        (Written::Braces, Written::Named),
        (Written::Call, Written::Named),
        (Written::Braces, Written::Call),
    ];
    let mut pairs = Vec::new();
    for (left, right) in ways {
        for owners in OWNERS_CONSTRAINTS {
            for under_a_parent in [false, true] {
                for tried in lists {
                    pairs.push(unknown(left, right, owners, under_a_parent, tried));
                }
            }
        }
    }
    for argument in ["8mm", "self.k", "self.k * 20", "self.u", "undef"] {
        pairs.push(either_form(argument));
    }
    pairs
}

fn unknown(
    left: Written,
    right: Written,
    owners: &str,
    under_a_parent: bool,
    tried: &[Value],
) -> Pair {
    // The owner is the root `Asm`, or the sub `asm` of a root whose own
    // constraint reads the unknown and only checks.
    let (root, owner) = if under_a_parent {
        ("Top", "Top.asm")
    } else {
        ("Asm", "Asm")
    };
    let program = |written: Written| {
        let parent = if under_a_parent {
            "structure def Top { sub asm : Asm   constraint self.asm.a.len == 70mm }\n"
        } else {
            ""
        };
        let text = format!(
            "{BEAM}structure def Asm {{\n{}{owners}}}\n{parent}",
            written.members()
        );
        Program::new(text, &[root]).trying(&format!("{owner}{}", written.unknown()), tried)
    };
    let mut held = vec![Held::between(
        &format!("{owner}{}", left.unknown()),
        &format!("{owner}{}", right.unknown()),
    )];
    let mut same = vec![
        ".a.len",
        ".a/constraint[0]",
        ".a/constraint[1]",
        ".a/arguments",
        ".a/summary",
        ".a/as-value",
        "/summary",
    ];
    if !owners.is_empty() {
        same.push("/constraint[0]");
    }
    held.extend(
        same.iter()
            .map(|below| Held::at(&format!("{owner}{below}"))),
    );
    if under_a_parent {
        held.push(Held::at("Top/constraint[0]"));
        held.push(Held::at("Top/summary"));
    }
    Pair {
        what: format!(
            "an unknown written {left:?} and {right:?}, tried at {}, its owner {}{}",
            values_said(tried),
            if under_a_parent { "a sub" } else { "the root" },
            if owners.is_empty() {
                String::new()
            } else {
                format!(" with `{}`", owners.trim())
            }
        ),
        left: program(left),
        right: program(right),
        held,
        left_out: LeftOut::nothing(),
    }
}

/// One argument with no unknown, in the braces form and in the call form.
fn either_form(argument: &str) -> Pair {
    let program = |sub: String| {
        Program::new(
            format!(
                "{BEAM}structure def Asm {{\n    param k : Length = 8mm\n    param u : Length\n    \
                 {sub}\n}}\n"
            ),
            &["Asm"],
        )
    };
    Pair {
        what: format!("the argument {argument} in the braces form and in the call form"),
        left: program(format!("sub a : Beam {{ len = {argument} }}")),
        right: program(format!("sub a = Beam(len: {argument})")),
        held: [
            "Asm.a.len",
            "Asm.a/constraint[0]",
            "Asm.a/constraint[1]",
            "Asm.a/arguments",
            "Asm.a/summary",
            "Asm.a/as-value",
            "Asm/summary",
        ]
        .into_iter()
        .map(Held::at)
        .collect(),
        left_out: LeftOut::nothing(),
    }
}
