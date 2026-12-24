//! I16. A constraint that does not bear leaves the rest stable.
//!
//! **The two ways.** A program whose instance owns the unknown `t`, with
//! bounds, a parameter `k` that `t` does not affect, and a cell reading
//! `t`; and the same program with one constraint added to the owner. It
//! is of three sorts. One that does not read `t` does not count in `t`'s
//! solve (docs/solve-specification.md 1, "Counts"); it is violated, so
//! an implementation that let it bear would leave `t` undecided. One that
//! reads `t` where one candidate alone fits, and holds at that value,
//! counts and changes nothing. One that reads `t` where no candidate fits
//! counts, and `t` stays undecided.
//!
//! **The map.** The same path on both sides, except the owner's
//! constraints where the new one is written first: `X/constraint[k]` is
//! `X/constraint[k+1]`. Held: `t`, `k`, the cell, each of the owner's
//! constraints, its verdict on arguments where it is a sub, and the
//! summary at every level; and that the right program runs no more solve
//! bodies than the left.
//!
//! **Left out.** The new constraint's verdict, which only the right
//! program has: every summary at or above it counts it in the constraints
//! group, as the right program answers it (`LeftOut::added`). `/problem`,
//! which lists the new constraint.
//!
//! **Side conditions.** The new constraint reads `t` plainly or not at
//! all: it is written with no guard, and the owner counts no collection,
//! so nothing but its own expression could let `t` affect it.
//!
//! **Varied.** The new constraint: `k` violated or holding, where one
//! candidate fits; `t` bounded at the value that fits, from above and from
//! below; `t` where no candidate fits, holding at one candidate or at
//! none. Written as the owner's first member and as its last. The owner:
//! the root, and a sub given nothing. Exactly one value or none fits, so
//! the reference, which tries every candidate, decides that value or finds
//! none.

use reify_ir::Value;

use crate::laws::Law;
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::program::{Program, mm, path};
use crate::reached::Reach;
use crate::said::values_said;

pub const LAW: Law = Law {
    entry: "I16",
    name: "a constraint that does not bear leaves the rest stable",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Satisfied,
        Reach::Undetermined,
        Reach::Solved,
        Reach::AddedViolated,
    ],
};

/// The owner's members: the unknown, bounds that 3 mm alone of the
/// candidates meets where one fits, a parameter it does not affect, and a
/// cell reading it. Its constraints are the third and fourth.
const OWNS: [&str; 5] = [
    "param t : Length = auto",
    "param k : Length = 5mm",
    "constraint t >= 2mm",
    "constraint t <= 4mm",
    "let w = t * 2",
];

/// The constraint added, and the candidates for `t` beside it.
struct Case {
    line: &'static str,
    candidates: fn() -> Vec<Value>,
}

/// 5 mm breaks a bound; 3 mm alone fits.
fn one_fits() -> Vec<Value> {
    vec![mm(5.0), mm(3.0)]
}

/// Each breaks a bound.
fn none_fits() -> Vec<Value> {
    vec![mm(1.0), mm(5.0)]
}

const CASES: [Case; 6] = [
    Case {
        line: "constraint k >= 10mm",
        candidates: one_fits,
    },
    Case {
        line: "constraint k >= 1mm",
        candidates: one_fits,
    },
    Case {
        line: "constraint t <= 3mm",
        candidates: one_fits,
    },
    Case {
        line: "constraint t >= 3mm",
        candidates: one_fits,
    },
    Case {
        line: "constraint t <= 3mm",
        candidates: none_fits,
    },
    Case {
        line: "constraint t >= 10mm",
        candidates: none_fits,
    },
];

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for case in &CASES {
        for first in [false, true] {
            for owner in ["Asm", "Asm.p"] {
                pairs.push(pair(case, first, owner));
            }
        }
    }
    pairs
}

/// The program with the owner at `owner` and the constraint of `case`,
/// where there is one, as its first member or its last.
fn program(owner: &str, case: Option<(&Case, bool)>) -> String {
    let mut lines: Vec<&str> = OWNS.to_vec();
    if let Some((case, first)) = case {
        lines.insert(if first { 0 } else { lines.len() }, case.line);
    }
    let members: String = lines.iter().map(|line| format!("    {line}\n")).collect();
    if owner == "Asm" {
        format!("structure def Asm {{\n{members}}}\n")
    } else {
        format!("structure def Part {{\n{members}}}\nstructure def Asm {{ sub p : Part }}\n")
    }
}

fn pair(case: &Case, first: bool, owner: &str) -> Pair {
    let tried = |text: String| {
        Program::new(text, &["Asm"]).trying(&format!("{owner}.t"), &(case.candidates)())
    };
    let moved = usize::from(first);
    let mut held: Vec<Held> = [".t", ".k", ".w", "/summary"]
        .iter()
        .map(|below| Held::at(&format!("{owner}{below}")))
        .collect();
    held.extend((0..2).map(|k| {
        Held::between(
            &format!("{owner}/constraint[{k}]"),
            &format!("{owner}/constraint[{}]", k + moved),
        )
    }));
    if owner != "Asm" {
        held.push(Held::at(&format!("{owner}/arguments")));
        held.push(Held::at("Asm/summary"));
    }
    held.push(Held::NoMoreSolves);
    let new_one = if first { 0 } else { 2 };
    Pair {
        what: format!(
            "`{}` added {} in `{owner}`, `t` tried at {}",
            case.line,
            if first { "first" } else { "last" },
            values_said(&(case.candidates)())
        ),
        left: tried(program(owner, None)),
        right: tried(program(owner, Some((case, first)))),
        held,
        left_out: LeftOut {
            class: false,
            added: vec![Added::Verdict(path(&format!(
                "{owner}/constraint[{new_one}]"
            )))],
        },
    }
}
