//! I14. A member under a false guard changes nothing outside itself.
//!
//! **The two ways.** A root whose unknown `n` the candidates force, with
//! one member written under the false guard `where off`; and the same
//! root with that member's declaration replaced by another under the same
//! guard, or with something only that member reads changed. The guard
//! that is not true is the last one read (instances PRD 5.4), so the
//! member is never evaluated, nothing below it runs, and a constraint in
//! it bears on no solve.
//!
//! **The map.** The same path on both sides. Held: every path outside the
//! member (the unknown and its constraints, the other members, the guard
//! cells, the root's summary) and the member's own path, absent on both
//! sides; and, where the two declarations are of one kind, that the two
//! programs run the same bodies, kind by kind.
//!
//! **Left out.** `/problem`, which lists a guarded constraint where it is
//! written. A `let` that only the member reads, where it is what changed.
//! And the body runs where the member is a `let` on one side and a sub on
//! the other: the member's own node runs one body of its kind to read its
//! guard and answer absent (measured on main, 2026-12-14), so the two
//! programs differ by one cell's body and one instance's, and by nothing
//! below the member.
//!
//! **Varied.** The replacement: a `let` by one reading the unknown, or
//! making an instance from it; a sub by a sub of another definition; a
//! `let` by a sub of the same name, and back; a constraint over the
//! unknown violated at its value by one satisfied there, and back, so a
//! false-guarded constraint that bore would move the unknown on one side
//! only; the `let` the member alone reads. Each in a `where off` block and
//! with `where off` on the member itself. And a guard nested under the
//! false one, `where on` against a cell on a ring and against a parameter
//! with no value. The candidates are a list exactly one value fits.

use reify_ir::Value;

use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::program::Program;
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I14",
    name: "a member under a false guard changes nothing outside itself",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Absent,
        Reach::Satisfied,
        Reach::Solved,
    ],
};

/// One replacement of the member under the false guard.
struct Replaced {
    what: &'static str,
    left: &'static str,
    right: &'static str,
    /// The member's path below the root.
    at: &'static str,
    /// The value of the `let` the member alone may read, on each side.
    only: (&'static str, &'static str),
    /// Whether the two declarations are of one kind, so the two programs
    /// run the same bodies.
    same_kind: bool,
}

const REPLACED: [Replaced; 8] = [
    Replaced {
        what: "a let by a let reading the unknown",
        left: "let x = 1",
        right: "let x = n + 1",
        at: ".x",
        only: ("1", "1"),
        same_kind: true,
    },
    Replaced {
        what: "a let by a let making an instance from the unknown",
        left: "let x = 1",
        right: "let x = Tag(k: n).k",
        at: ".x",
        only: ("1", "1"),
        same_kind: true,
    },
    Replaced {
        what: "a sub by a sub of another definition",
        left: "sub s : Tag",
        right: "sub s : Gear",
        at: ".s",
        only: ("1", "1"),
        same_kind: true,
    },
    Replaced {
        what: "a let by a sub",
        left: "let s = 7",
        right: "sub s : Tag",
        at: ".s",
        only: ("1", "1"),
        same_kind: false,
    },
    Replaced {
        what: "a sub by a let",
        left: "sub s : Tag",
        right: "let s = 7",
        at: ".s",
        only: ("1", "1"),
        same_kind: false,
    },
    Replaced {
        what: "a constraint violated at the unknown's value by one satisfied there",
        left: "constraint n >= 5",
        right: "constraint n <= 4",
        at: "/constraint[2]",
        only: ("1", "1"),
        same_kind: true,
    },
    Replaced {
        what: "a constraint satisfied at the unknown's value by one violated there",
        left: "constraint n <= 4",
        right: "constraint n >= 5",
        at: "/constraint[2]",
        only: ("1", "1"),
        same_kind: true,
    },
    Replaced {
        what: "the let only the member reads changed",
        left: "let x = only + 1",
        right: "let x = only + 1",
        at: ".x",
        only: ("1", "2"),
        same_kind: true,
    },
];

/// The root, with `guarded` the lines of the member under the false guard
/// and `only` the value of the `let` it alone may read.
fn program(guarded: &str, only: &str) -> Program {
    Program::new(
        format!(
            "structure def Tag {{ param k : Int = 7 }}\n\
             structure def Gear {{ param k : Int = 9   constraint k >= 0 }}\n\
             structure def Asm {{\n    param on : Bool = true\n    param off : Bool = false\n    \
             param ub : Bool\n    let rc : Bool = not rd\n    let rd : Bool = not rc\n    \
             param n : Int = auto\n    constraint n >= 2\n    constraint n <= 4\n    \
             let only = {only}\n{guarded}    let r = n * 2\n}}\n"
        ),
        &["Asm"],
    )
    .trying("Asm.n", &[Value::Int(5), Value::Int(3)])
}

/// The paths outside the member that every pair holds.
const OUTSIDE: [&str; 9] = [
    "Asm.n",
    "Asm/constraint[0]",
    "Asm/constraint[1]",
    "Asm.off",
    "Asm.rc",
    "Asm.rd",
    "Asm.r",
    "Asm/guard[0]",
    "Asm/summary",
];

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for replaced in &REPLACED {
        for in_a_block in [true, false] {
            pairs.push(replacement(replaced, in_a_block));
        }
    }
    for nested in ["rc", "ub"] {
        pairs.push(nested_guard(nested));
    }
    pairs
}

fn under_off(member: &str, in_a_block: bool) -> String {
    if in_a_block {
        format!("    where off {{\n        {member}\n    }}\n")
    } else {
        format!("    {member} where off\n")
    }
}

fn replacement(replaced: &Replaced, in_a_block: bool) -> Pair {
    let mut held: Vec<Held> = OUTSIDE.iter().map(|path| Held::at(path)).collect();
    held.push(Held::at(&format!("Asm{}", replaced.at)));
    if replaced.only.0 == replaced.only.1 {
        held.push(Held::at("Asm.only"));
    }
    if replaced.same_kind {
        held.push(Held::SameBodyRuns);
    }
    Pair {
        what: format!(
            "{}, `{}` against `{}`, {}",
            replaced.what,
            replaced.left,
            replaced.right,
            if in_a_block {
                "in a `where off` block"
            } else {
                "each with `where off`"
            }
        ),
        left: program(&under_off(replaced.left, in_a_block), replaced.only.0),
        right: program(&under_off(replaced.right, in_a_block), replaced.only.1),
        held,
        left_out: LeftOut::nothing(),
    }
}

/// `let x = 1 where on` in a `where off` block, against the same with the
/// nested guard reading `condition`.
fn nested_guard(condition: &str) -> Pair {
    let mut held: Vec<Held> = OUTSIDE.iter().map(|path| Held::at(path)).collect();
    held.extend(
        ["Asm.only", "Asm.x", "Asm/guard[1]"]
            .iter()
            .map(|path| Held::at(path)),
    );
    held.push(Held::SameBodyRuns);
    Pair {
        what: format!("a guard nested under `where off`, `where on` against `where {condition}`"),
        left: program(&under_off("let x = 1 where on", true), "1"),
        right: program(
            &under_off(&format!("let x = 1 where {condition}"), true),
            "1",
        ),
        held,
        left_out: LeftOut::nothing(),
    }
}
