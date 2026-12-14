//! I8. A guard means the same however it is spelled.
//!
//! **The two ways.** A `where` block and the same guard on each member; a
//! `where` block with `else`, and the guard on one member with its negation
//! on the other; a covering `match` and one guard per arm.
//!
//! **The map.** The same path on both sides for every member, the
//! constraint, a cell that reads a guarded member, and the root's summary.
//!
//! **Left out.** Nothing of a member. A block has one guard cell,
//! `Asm/guard[0]`, and the members spelled apart have one each. The first
//! is held alike on both sides; the rest are cells the second spelling
//! adds, and a summary counts each of them where it failed. So a guard
//! whose condition fails is one failed member for each time it is written:
//! what was built for catalogue question Q-I2.
//!
//! **No pair of this law.** Two nested guards and one guard that is their
//! `and`. The approved rule reads the outermost guard first and stops at
//! the first that is not true, so the two differ where the outer guard is
//! undefined or false (catalogue question Q-I1, left as it was; the corpus
//! entry `guards-and-presence/inner-guard-unread-under-false-outer`).
//!
//! **Varied.** The guard: true, false, a root's parameter with no value,
//! and a cell that reads a ring.

use crate::laws::Law;
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::program::{Program, path};
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I8",
    name: "a guard, however it is spelled",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Absent,
        Reach::Present,
        Reach::Violated,
        Reach::PresenceUndetermined,
        Reach::SummaryViolated,
        Reach::SummaryUndetermined,
    ],
};

/// The guards: what a member is written under.
const GUARDS: [&str; 4] = ["on", "off", "ub", "rc"];

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for guard in GUARDS {
        pairs.push(block_and_each_member(guard));
        pairs.push(else_and_negation(guard));
    }
    for kind in [" = Kind.A", " = Kind.B", ""] {
        pairs.push(match_and_guards(kind));
    }
    pairs
}

fn program(before: &str, members: &str) -> Program {
    Program::new(
        format!(
            "{before}structure def Tag {{ param k : Int = 7 }}\n\
             structure def Asm {{\n    param n : Int = 2\n    param on : Bool = true\n    \
             param off : Bool = false\n    param ub : Bool\n    let rc : Bool = not rd\n    \
             let rd : Bool = not rc\n{members}}}\n"
        ),
        &["Asm"],
    )
}

fn held(paths: &[&str]) -> Vec<Held> {
    paths.iter().map(|path| Held::at(path)).collect()
}

/// What a pair leaves out whose second spelling has `guards` guard cells
/// where its first has one.
fn but_the_guards_written_again(guards: usize) -> LeftOut {
    LeftOut {
        class: false,
        added: (1..guards)
            .map(|k| Added::Cell(path(&format!("Asm/guard[{k}]"))))
            .collect(),
    }
}

fn block_and_each_member(guard: &str) -> Pair {
    Pair {
        what: format!("a `where {guard}` block, and `where {guard}` on each member"),
        left: program(
            "",
            &format!(
                "    where {guard} {{\n        let a = 1mm\n        sub s : Tag\n        \
                 constraint n > 5\n    }}\n    let r = a\n"
            ),
        ),
        right: program(
            "",
            &format!(
                "    let a = 1mm where {guard}\n    sub s : Tag where {guard}\n    \
                 constraint n > 5 where {guard}\n    let r = a\n"
            ),
        ),
        held: held(&[
            "Asm/guard[0]",
            "Asm.a",
            "Asm.s",
            "Asm.s.k",
            "Asm/constraint[0]",
            "Asm.r",
            "Asm/summary",
        ]),
        left_out: but_the_guards_written_again(3),
    }
}

fn else_and_negation(guard: &str) -> Pair {
    Pair {
        what: format!("`where {guard}` with `else`, and `where {guard}` with `where not {guard}`"),
        left: program(
            "",
            &format!(
                "    where {guard} {{\n        let a = 1mm\n        sub s : Tag\n    }} else {{\n        \
                 let e = 2mm\n        constraint n > 5\n    }}\n"
            ),
        ),
        right: program(
            "",
            &format!(
                "    let a = 1mm where {guard}\n    sub s : Tag where {guard}\n    \
                 let e = 2mm where not {guard}\n    constraint n > 5 where not {guard}\n"
            ),
        ),
        held: held(&[
            "Asm/guard[0]",
            "Asm.a",
            "Asm.s",
            "Asm.s.k",
            "Asm.e",
            "Asm/constraint[0]",
            "Asm/summary",
        ]),
        left_out: but_the_guards_written_again(4),
    }
}

/// A `match` covering both variants of `Kind`, and a guard per arm.
/// `default` is the parameter's default as written, or nothing.
fn match_and_guards(default: &str) -> Pair {
    let kind = format!("    param kind : Kind{default}\n");
    Pair {
        what: format!("a covering match on `kind{default}`, and a guard per arm"),
        left: program(
            "enum Kind { A, B }\n",
            &format!(
                "{kind}    match kind {{\n        A => sub x : Tag,\n        B => sub y : Tag\n    }}\n"
            ),
        ),
        right: program(
            "enum Kind { A, B }\n",
            &format!(
                "{kind}    sub x : Tag where kind == Kind.A\n    sub y : Tag where kind == Kind.B\n"
            ),
        ),
        held: held(&["Asm.x", "Asm.x.k", "Asm.y", "Asm.y.k", "Asm/summary"]),
        left_out: LeftOut::nothing(),
    }
}
