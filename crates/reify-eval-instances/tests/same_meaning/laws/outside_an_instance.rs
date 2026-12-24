//! I12. Nothing outside an instance steers it.
//!
//! **The two ways.** A program with an instance `I` of `Pair`, which owns
//! the unknown `b`; and the same program with one edit outside `I`'s
//! subtree that leaves `I`'s arguments, its braces and what they read
//! unchanged: a constraint of the container over `b` added; one changed
//! from a form that holds to one that does not; a sibling added whose own
//! constraint reads `b` through its argument; a purpose applied to `I`.
//! Each outside thing reads `b` and is violated at the value `b` takes, so
//! an implementation that let it bear on `I`'s solve would leave `b`
//! undecided (decision 1 of the instance design: unknowns of different
//! owners are never one problem, docs/solve-specification.md 1, "Group").
//!
//! **The map.** The same path on both sides. Held: every path at or below
//! `I` (`b`, the cell reading it, each of `I`'s constraints, its verdict
//! on arguments, its summary and its problem; for a made instance, the
//! value holding it and the value opened from it too), and the
//! container's summary; and that the right program runs no more solve
//! bodies than the left, since no edit adds an owner of an unknown.
//!
//! **Left out.** The outside thing itself, which only the right program
//! has: its verdict, the sibling's summary or the purpose instance's is
//! counted in the container's summary as the right program answers it
//! (`LeftOut::added`). A changed constraint's left form holds, so it
//! counts nothing, and its right form is counted as an added verdict; so
//! the change is walked only where `b` has a value.
//!
//! **Side conditions.** `I` is given nothing, so no argument or brace of
//! it reads what the edit changes. A made instance cannot be a purpose's
//! subject, so no purpose is applied to one.
//!
//! **Varied.** `I`'s role: a sub, the element of a list, the element of a
//! keyed collection, and a made instance with the value opened from it.
//! The candidates: a list exactly one value fits (`b` is 3 mm), and one
//! none fits (`b` is undefined). Exactly one value or none fits, so the
//! reference, which tries every candidate, decides that value or finds
//! none.
//!
//! **Out of reach.** A container's objective, the one exception the
//! catalogue names for a sub: what it may do needs a real solver.

use reify_ir::Value;

use crate::laws::Law;
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::program::{Program, mm, path};
use crate::reached::Reach;
use crate::said::values_said;

pub const LAW: Law = Law {
    entry: "I12",
    name: "nothing outside an instance steers it",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Undefined,
        Reach::Satisfied,
        Reach::Solved,
        Reach::AddedViolated,
    ],
};

const DEFINITIONS: &str = "\
structure def Pair { param b : Length = auto   constraint b >= 2mm   constraint b <= 4mm   pub let w = b * 2 }
structure def Check { param x : Length   constraint x >= 5mm }
purpose robust(subject : Structure) { constraint subject.b >= 5mm }
";

/// The paths below `I` that are held.
const BELOW: [&str; 7] = [
    ".b",
    ".w",
    "/constraint[0]",
    "/constraint[1]",
    "/arguments",
    "/summary",
    "/problem",
];

/// Where `I` stands in the container `Asm`.
#[derive(Debug, Clone, Copy)]
struct Role {
    what: &'static str,
    /// The container's member lines that declare it.
    declared: &'static str,
    /// Its path.
    at: &'static str,
    /// How the container's members read it.
    read: &'static str,
    /// Paths of the container that read it beside those below it.
    also: &'static [&'static str],
    /// Whether a purpose can take it as its subject.
    a_subject: bool,
}

const ROLES: [Role; 4] = [
    Role {
        what: "a sub",
        declared: "    sub i : Pair\n",
        at: "Asm.i",
        read: "self.i",
        also: &[],
        a_subject: true,
    },
    Role {
        what: "the element of a list",
        declared: "    sub xs : List<Pair>\n    constraint xs.count == 1\n",
        at: "Asm.xs[0]",
        read: "self.xs[0]",
        also: &[],
        a_subject: true,
    },
    Role {
        what: "the element of a keyed collection",
        declared: "    sub xs : Keyed<Pair> { \"a\" => { } }\n",
        at: "Asm.xs[\"a\"]",
        read: "self.xs[\"a\"]",
        also: &[],
        a_subject: true,
    },
    Role {
        what: "a made instance",
        declared: "    let p = Pair()\n",
        at: "Asm.p/made[0]",
        read: "self.p",
        also: &[
            "Asm.p",
            "Asm.p/open.b",
            "Asm.p/open.w",
            "Asm.p/open/constraint[0]",
            "Asm.p/open/constraint[1]",
            "Asm.p/open/summary",
        ],
        a_subject: false,
    },
];

/// The one edit outside `I`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    ConstraintAdded,
    ConstraintChanged,
    SiblingAdded,
    PurposeApplied,
}

impl Edit {
    /// The container's member lines the left and the right program write
    /// after `I`'s, and what only the right has.
    fn written(self, read: &str) -> (String, String, Added) {
        let violated = format!("    constraint {read}.b >= 5mm\n");
        let verdict = || Added::Verdict(path("Asm/constraint[0]"));
        match self {
            Edit::ConstraintAdded => (String::new(), violated, verdict()),
            Edit::ConstraintChanged => (
                format!("    constraint {read}.b >= 1mm\n"),
                violated,
                verdict(),
            ),
            Edit::SiblingAdded => (
                String::new(),
                format!("    sub j : Check {{ x = {read}.b }}\n"),
                Added::Instance(path("Asm.j")),
            ),
            Edit::PurposeApplied => (
                String::new(),
                format!("    purpose robust({read})\n"),
                Added::Purpose(path("Asm/purpose[0]")),
            ),
        }
    }
}

fn pairs() -> Vec<Pair> {
    let one_fits: &[Value] = &[mm(5.0), mm(3.0)];
    let none_fits: &[Value] = &[mm(1.0), mm(5.0)];
    let mut pairs = Vec::new();
    for role in ROLES {
        for edit in [
            Edit::ConstraintAdded,
            Edit::ConstraintChanged,
            Edit::SiblingAdded,
            Edit::PurposeApplied,
        ] {
            if edit == Edit::PurposeApplied && !role.a_subject {
                continue;
            }
            for tried in [one_fits, none_fits] {
                if edit == Edit::ConstraintChanged && tried == none_fits {
                    continue;
                }
                pairs.push(pair(role, edit, tried));
            }
        }
    }
    pairs
}

fn pair(role: Role, edit: Edit, tried: &[Value]) -> Pair {
    let (left, right, added) = edit.written(role.read);
    let program = |edit: &str| {
        Program::new(
            format!(
                "{DEFINITIONS}structure def Asm {{\n{}{edit}}}\n",
                role.declared
            ),
            &["Asm"],
        )
        .trying(&format!("{}.b", role.at), tried)
    };
    let mut held: Vec<Held> = BELOW
        .iter()
        .map(|below| Held::at(&format!("{}{below}", role.at)))
        .collect();
    held.extend(role.also.iter().map(|also| Held::at(also)));
    held.push(Held::at("Asm/summary"));
    held.push(Held::NoMoreSolves);
    Pair {
        what: format!(
            "`{}` is {}; {edit:?}: `{}`; tried at {}",
            role.at,
            role.what,
            right.trim(),
            values_said(tried)
        ),
        left: program(&left),
        right: program(&right),
        held,
        left_out: LeftOut {
            class: false,
            added: vec![added],
        },
    }
}
