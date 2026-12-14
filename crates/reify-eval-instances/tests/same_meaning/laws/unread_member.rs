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
//! a cell where it failed, a sub's summary group for group. `/problem`
//! where the added member is a sub, which a problem lists as a child; a
//! `let` is listed nowhere, so the problem is held where one is added.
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
//! broken. Written first, in the middle (before the constraints, so their
//! indices among members move and their indices among constraints do
//! not), and last; in the root and in the sub's definition. The candidates
//! are a list exactly one value fits.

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

/// The root's members after its parameter `k` and the names; its
/// constraints start at the second.
const ROOT: [&str; 5] = [
    "sub c : Check { x = self.k }",
    "constraint k >= 1mm",
    "constraint k >= 10mm",
    "sub p : Part",
    "let v = self.p.t + k",
];

/// The sub's members after its unknown `t` and the names; its constraints
/// start at the first.
const PART: [&str; 3] = [
    "constraint t >= 2mm",
    "constraint t <= 4mm",
    "let w = t * 2",
];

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

/// `own` after `first` and the names, with `added` at `position` where
/// there is one, as a definition's member lines; `own`'s constraints start
/// at its member `constraints_from`.
fn members(
    first: &str,
    own: &[&str],
    constraints_from: usize,
    added: Option<(Member, Position)>,
) -> String {
    let mut lines: Vec<&str> = [first].into_iter().chain(NAMES).collect();
    let before_the_constraints = lines.len() + constraints_from;
    lines.extend(own);
    if let Some((member, position)) = added {
        let at = match position {
            Position::First => 0,
            Position::BeforeTheConstraints => before_the_constraints,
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
                members("param t : Length = auto", &PART, 0, in_part),
                members("param k : Length = 6mm", &ROOT, 1, in_root),
            ),
            &["Asm"],
        )
        .trying("Asm.p.t", &[mm(5.0), mm(3.0)])
    };
    let at = if in_the_root { "Asm.z" } else { "Asm.p.z" };
    let mut held: Vec<Held> = PATHS.iter().map(|path| Held::at(path)).collect();
    if !matches!(member, Member::Sub) {
        held.extend(["Asm/problem", "Asm.p/problem"].map(Held::at));
    }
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
