//! I13. A purpose changes no value.
//!
//! **The two ways.** A program in which an instance owns the unknown `b`
//! and a definition applies the purpose `fine`, which holds; and the same
//! program with one `purpose robust(...)` line written before `fine`'s.
//! `robust`'s constraint reads `b` and is violated at the value `b`
//! takes, so an implementation that let it bear on the solve would leave
//! `b` undecided (a purpose only checks, PRD 5.6 item 10; nothing at or
//! below a purpose instance is part of any solve's problem,
//! docs/solve-specification.md 1, "Inside an instance").
//!
//! **The map.** The same path on both sides, except the purposes of the
//! definition that applies them: `fine` is `X/purpose[0]` on the left and
//! `X/purpose[1]` on the right. Held: every path outside the new purpose
//! instance's subtree that reads the unknown or counts what it reaches:
//! `b`, the cell reading it, the owner's constraints, summary and problem,
//! the applier's problem, `fine` and its verdict, and the summary at every
//! level; and that the right program runs no more solve bodies than the
//! left.
//!
//! **Left out.** The new purpose instance, which only the right program
//! has: every summary at or above it counts what its summary counts, in
//! the purposes group, as the right program answers it (`LeftOut::added`).
//! So the summaries differ only in that group.
//!
//! **Varied.** Where the line is written: the root applying it to its sub
//! that owns `b`; a sub's definition applying it to its own sub; the owner
//! applying it to itself, inside the owner by path. Its guard: none, true,
//! false (the purpose instance is absent and counts nothing), and a
//! parameter with no value (its presence is undetermined, counted once).
//! How its constraint reads `b`: directly; through an instance its
//! expression makes, whose own constraint is the one violated; through a
//! constraint definition it applies. The candidates are a list exactly one
//! value fits, so the test solver and a solver that tries every candidate
//! decide alike.

use crate::laws::Law;
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::program::{Program, mm, path};
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I13",
    name: "a purpose changes no value",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Satisfied,
        Reach::Solved,
        Reach::AddedViolated,
        Reach::LeftOutApplied,
    ],
};

const DEFINITIONS: &str = "\
structure def Gauge { param t : Length   constraint t >= 5mm }
constraint def AtLeast {
    param v : Length
    param lo : Length
    v >= lo
}
purpose fine(subject : Structure) { constraint subject.b >= 1mm }
";

/// The parameters a guard of the applier reads.
const GUARDS: &str =
    "    param on : Bool = true\n    param off : Bool = false\n    param ub : Bool\n";

/// The owner's own members: the unknown, bounds that 3 mm alone of the
/// candidates meets, and a cell reading it.
const OWNS: &str = "    param b : Length = auto\n    constraint b >= 2mm\n    constraint b <= 4mm\n    \
                    pub let w = b * 2\n";

/// Which definition writes the purpose lines, and what it applies them to.
#[derive(Debug, Clone, Copy)]
enum Applier {
    /// The root, to its sub that owns `b`.
    Root,
    /// A sub's definition, to its own sub that owns `b`.
    Sub,
    /// The owner, to itself.
    Owner,
}

impl Applier {
    /// The program's definitions, with `purposes` the purpose lines the
    /// applier writes after its own members.
    fn definitions(self, purposes: &str) -> String {
        match self {
            Applier::Root => format!(
                "structure def Pair {{\n{OWNS}}}\n\
                 structure def Asm {{\n{GUARDS}    sub i : Pair\n{purposes}}}\n"
            ),
            Applier::Sub => format!(
                "structure def Pair {{\n{OWNS}}}\n\
                 structure def Mid {{\n{GUARDS}    sub i : Pair\n{purposes}}}\n\
                 structure def Asm {{ sub m : Mid }}\n"
            ),
            Applier::Owner => format!(
                "structure def Pair {{\n{OWNS}{GUARDS}{purposes}}}\n\
                 structure def Asm {{ sub i : Pair }}\n"
            ),
        }
    }

    /// The applier's path.
    fn at(self) -> &'static str {
        match self {
            Applier::Root => "Asm",
            Applier::Sub => "Asm.m",
            Applier::Owner => "Asm.i",
        }
    }

    /// The owner's path.
    fn owner(self) -> &'static str {
        match self {
            Applier::Root | Applier::Owner => "Asm.i",
            Applier::Sub => "Asm.m.i",
        }
    }

    /// How the applier names the owner as a purpose's subject.
    fn subject(self) -> &'static str {
        match self {
            Applier::Root | Applier::Sub => "self.i",
            Applier::Owner => "self",
        }
    }
}

/// How `robust`'s constraint reads `b`, as its body's line.
const READS: [&str; 3] = [
    "constraint subject.b >= 5mm",
    "constraint Gauge(t: subject.b).t > 0mm",
    "constraint AtLeast(v: subject.b, lo: 5mm)",
];

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for applier in [Applier::Root, Applier::Sub, Applier::Owner] {
        for guard in ["", " where on", " where off", " where ub"] {
            for read in READS {
                pairs.push(pair(applier, guard, read));
            }
        }
    }
    pairs
}

fn pair(applier: Applier, guard: &str, read: &str) -> Pair {
    let subject = applier.subject();
    let fine = format!("    purpose fine({subject})\n");
    let program = |purposes: &str| {
        Program::new(
            format!(
                "{DEFINITIONS}purpose robust(subject : Structure) {{ {read} }}\n{}",
                applier.definitions(purposes)
            ),
            &["Asm"],
        )
        .trying(&format!("{}.b", applier.owner()), &[mm(5.0), mm(3.0)])
    };
    let (at, owner) = (applier.at(), applier.owner());
    let mut held: Vec<Held> = [".b", ".w", "/constraint[0]", "/constraint[1]", "/problem"]
        .iter()
        .map(|below| Held::at(&format!("{owner}{below}")))
        .collect();
    held.extend(["", "/constraint[0]", "/summary"].iter().map(|below| {
        Held::between(
            &format!("{at}/purpose[0]{below}"),
            &format!("{at}/purpose[1]{below}"),
        )
    }));
    let mut levels = vec!["Asm", at, owner];
    levels.dedup();
    held.extend(
        levels
            .iter()
            .map(|level| Held::at(&format!("{level}/summary"))),
    );
    if at != owner {
        held.push(Held::at(&format!("{at}/problem")));
    }
    held.push(Held::NoMoreSolves);
    Pair {
        what: format!(
            "`purpose robust({subject}){guard}` added in `{at}`, owner `{owner}`, \
             robust's body `{read}`"
        ),
        left: program(&fine),
        right: program(&format!("    purpose robust({subject}){guard}\n{fine}")),
        held,
        left_out: LeftOut {
            class: false,
            added: vec![Added::Purpose(path(&format!("{at}/purpose[0]")))],
        },
    }
}
