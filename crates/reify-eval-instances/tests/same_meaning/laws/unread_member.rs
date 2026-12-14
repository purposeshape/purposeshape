//! I15. Adding a member nobody reads changes nothing.
//!
//! **The two ways.** A program whose root has parameters, a constraint
//! that holds and one that is broken, a sub of a definition it uses, and a
//! sub that owns the unknown `t`; and the same program with one member
//! added that nothing reads.
//!
//! **The map.** The same path on both sides for every path the left
//! program has: each member, each constraint's verdict by its index among
//! the constraints, the unknown and the cell reading it, the summaries.
//! Held too: the same default roots, and that the right program runs no
//! more solve bodies than the left.
//!
//! **Left out.** The added member, which only the right program has: a
//! summary at or above it counts what it answers there (`LeftOut::added`),
//! a cell where it failed, a sub's summary group for group. The problem
//! of the definition the member is added to: it lists a sub as a child,
//! and names an argument's expression by the place of its unit among the
//! definition's units (`UnitId`), which a member written before it moves.
//! The other definition's problem is held.
//!
//! **Side conditions** (catalogue I15). No use's braces hold the added
//! name bare: adding a parameter or a `pub let` rebinds a bare name in
//! every user's braces (catalogue question Q-I8), so the added member is
//! neither. Nothing at or above an instance of the definition reads
//! `self.children`, `self.members` or `self.descendants`. The member is no
//! `auto`. The definition declares no member of that name. Its type uses
//! no definition that is otherwise unused, so the default roots stay. No
//! program is loaded under a children limit.
//!
//! **Varied.** The added member: a `let` with a value, one reading a
//! parameter with no value (undefined), one reading a cell on a ring
//! (failed), a sub of a definition already used whose constraint is
//! broken. Written first, in the middle (before the constraints, which
//! follow each definition's first member, so their places among the
//! members move and their indices among the constraints do not), and
//! last; in the root and in the sub's definition. The candidates are a
//! list exactly one value fits.

use crate::laws::Law;
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::program::{Program, mm, path};
use crate::reached::Reach;

pub const LAW: Law = Law {
    entry: "I15",
    name: "adding a member nobody reads changes nothing",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Satisfied,
        Reach::Violated,
        Reach::Solved,
        Reach::AddedViolated,
    ],
};

const CHECK: &str = "structure def Check { param x : Length   constraint x >= 5mm }\n";

/// The names every definition declares that an added member may read: a
/// parameter with no value, and two cells on a ring.
const NAMES: [&str; 3] = [
    "param u : Length",
    "let rc : Bool = not rd",
    "let rd : Bool = not rc",
];

/// One definition's own members: its first, its two constraints, and the
/// rest, which follow the names.
struct Own {
    first: &'static str,
    constraints: [&'static str; 2],
    rest: &'static [&'static str],
}

const ROOT: Own = Own {
    first: "param k : Length = 6mm",
    constraints: ["constraint k >= 1mm", "constraint k >= 10mm"],
    rest: &[
        "sub c : Check { x = self.k }",
        "sub p : Part",
        "let v = self.p.t + k",
    ],
};

const PART: Own = Own {
    first: "param t : Length = auto",
    constraints: ["constraint t >= 2mm", "constraint t <= 4mm"],
    rest: &["let w = t * 2"],
};

/// Every path the left program has that a pair holds alike, the problems
/// apart.
const PATHS: [&str; 19] = [
    "Asm.k",
    "Asm.u",
    "Asm.rc",
    "Asm.rd",
    "Asm.c",
    "Asm.c.x",
    "Asm.c/constraint[0]",
    "Asm.c/summary",
    "Asm/constraint[0]",
    "Asm/constraint[1]",
    "Asm.p",
    "Asm.p.t",
    "Asm.p.u",
    "Asm.p.rc",
    "Asm.p/constraint[0]",
    "Asm.p/constraint[1]",
    "Asm.p.w",
    "Asm.p/summary",
    "Asm/summary",
];

/// The member added, and what a summary counts of it.
#[derive(Debug, Clone, Copy)]
enum Member {
    Valued,
    Undefined,
    Failed,
    Sub,
}

impl Member {
    fn line(self) -> &'static str {
        match self {
            Member::Valued => "let z = 4mm",
            Member::Undefined => "let z = u",
            Member::Failed => "let z = rc",
            Member::Sub => "sub z : Check { x = 1mm }",
        }
    }

    fn added(self, at: &str) -> Added {
        match self {
            Member::Sub => Added::Instance(path(at)),
            Member::Valued | Member::Undefined | Member::Failed => Added::Cell(path(at)),
        }
    }
}

/// Where the member is added among the definition's members.
#[derive(Debug, Clone, Copy)]
enum Position {
    First,
    BeforeTheConstraints,
    Last,
}

fn pairs() -> Vec<Pair> {
    let mut pairs = Vec::new();
    for member in [
        Member::Valued,
        Member::Undefined,
        Member::Failed,
        Member::Sub,
    ] {
        for position in [
            Position::First,
            Position::BeforeTheConstraints,
            Position::Last,
        ] {
            for in_the_root in [true, false] {
                pairs.push(pair(member, position, in_the_root));
            }
        }
    }
    pairs
}

/// `own`'s members, the names between its constraints and the rest, with
/// `added` at `position` where there is one, as a definition's member
/// lines.
fn members(own: &Own, added: Option<(Member, Position)>) -> String {
    let mut lines: Vec<&str> = [own.first]
        .into_iter()
        .chain(own.constraints)
        .chain(NAMES)
        .chain(own.rest.iter().copied())
        .collect();
    if let Some((member, position)) = added {
        let at = match position {
            Position::First => 0,
            Position::BeforeTheConstraints => 1,
            Position::Last => lines.len(),
        };
        lines.insert(at, member.line());
    }
    lines.iter().map(|line| format!("    {line}\n")).collect()
}

fn pair(member: Member, position: Position, in_the_root: bool) -> Pair {
    let program = |added: Option<(Member, Position)>| {
        let (in_root, in_part) = if in_the_root {
            (added, None)
        } else {
            (None, added)
        };
        Program::new(
            format!(
                "{CHECK}structure def Part {{\n{}}}\nstructure def Asm {{\n{}}}\n",
                members(&PART, in_part),
                members(&ROOT, in_root),
            ),
            &["Asm"],
        )
        .trying("Asm.p.t", &[mm(5.0), mm(3.0)])
    };
    let (at, other_problem) = if in_the_root {
        ("Asm.z", "Asm.p/problem")
    } else {
        ("Asm.p.z", "Asm/problem")
    };
    let mut held: Vec<Held> = PATHS.iter().map(|path| Held::at(path)).collect();
    held.push(Held::at(other_problem));
    held.push(Held::SameDefaultRoots {
        renamed: Vec::new(),
    });
    held.push(Held::NoMoreSolves);
    Pair {
        what: format!(
            "`{}` added {position:?} in {}",
            member.line(),
            if in_the_root {
                "the root"
            } else {
                "the sub's definition"
            }
        ),
        left: program(None),
        right: program(Some((member, position))),
        held,
        left_out: LeftOut {
            class: false,
            added: vec![member.added(at)],
        },
    }
}
