//! I9. Member order does not matter, nor the order of definitions in a
//! file, and renaming changes only names.
//!
//! **The two ways.** A definition, and the same definition with its members
//! in another order; a file, and the same file with its definitions in
//! another order; a program, and the same program with one member or one
//! definition renamed everywhere.
//!
//! **The map.** A path named by member name is the same on both sides. A
//! constraint keeps its place among the constraints as written, so
//! `Asm/constraint[k]` maps to the constraint's new position. A renamed
//! member or root maps to its new name. The default roots are the same set,
//! the renamed root under its new name.
//!
//! **Left out.** A value of a renamed definition, which names its type, and
//! a value of the definition whose member is renamed, which names its
//! fields.
//!
//! **Varied.** Every order of a definition's members: a parameter, a cell
//! that reads it, two constraints (one holding, one broken), a sub. Every
//! order of an unknown, the two constraints that force it and a cell that
//! reads it, so the solve meets its constraints in every order. Every order
//! of three definitions. A member written before or after the `let` or the
//! parameter it reads.
//!
//! **Known finding.** A `let` written before a `let` it reads, where the
//! later one is added to a length or passed to a function: the program is
//! refused, or a constraint over the function's result has no unit and
//! fails. [`A_LET_BEFORE_THE_LET_IT_READS`] holds those pairs apart, and
//! its walk fails once they answer alike.

use reify_ir::Value;

use crate::laws::Law;
use crate::pair::{Held, LeftOut, Pair};
use crate::program::Program;
use crate::reached::Reach;
use crate::walk::Finding;

pub const LAW: Law = Law {
    entry: "I9",
    name: "member order, definition order and renaming",
    pairs,
    must_reach: &[
        Reach::Defined,
        Reach::Present,
        Reach::Satisfied,
        Reach::Violated,
        Reach::SummaryViolated,
        Reach::Solved,
    ],
};

const TAG: &str = "structure def Tag { param k : Int = 7 }\n";

/// The members of the definition whose order is walked. The third and the
/// fourth are its constraints.
const MEMBERS: [&str; 5] = [
    "param t : Length = 2mm",
    "let w = t * 2",
    "constraint t >= 3mm",
    "constraint w >= 3mm",
    "sub s : Tag",
];

/// An unknown, the constraints that force it to 3, and a cell reading it.
const SOLVED: [&str; 4] = [
    "param n : Int = auto",
    "constraint n >= 3",
    "constraint n <= 3",
    "let m = n * 2",
];

fn pairs() -> Vec<Pair> {
    let mut pairs: Vec<Pair> = orders(MEMBERS.len())
        .into_iter()
        .map(|order| {
            reordered(
                &MEMBERS,
                &order,
                &["Asm.t", "Asm.w", "Asm.s", "Asm.s.k"],
                None,
            )
        })
        .collect();
    let tried = [Value::Int(1), Value::Int(3)];
    pairs.extend(
        orders(SOLVED.len())
            .into_iter()
            .map(|order| reordered(&SOLVED, &order, &["Asm.n", "Asm.m"], Some(&tried[..]))),
    );
    pairs.extend(READING_A_LATER_LET.iter().map(a_let_moved_first));
    pairs.extend(definitions_reordered());
    pairs.push(member_renamed());
    pairs.push(definition_renamed());
    pairs
}

/// Every order of the first `moved` positions but the order as written.
fn orders(moved: usize) -> Vec<Vec<usize>> {
    let mut orders: Vec<Vec<usize>> = vec![Vec::new()];
    for _ in 0..moved {
        orders = orders
            .iter()
            .flat_map(|order| {
                (0..moved)
                    .filter(|position| !order.contains(position))
                    .map(|position| {
                        let mut longer = order.clone();
                        longer.push(position);
                        longer
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    orders.retain(|order| order.windows(2).any(|pair| pair[0] > pair[1]));
    orders
}

/// `members` as written, and with those `order` names first, in its order,
/// the rest after as written. `cells` are the paths held beside the
/// constraints and the summary; `tried` is what the test solver tries at
/// `Asm.n`.
fn reordered(members: &[&str], order: &[usize], cells: &[&str], tried: Option<&[Value]>) -> Pair {
    let ordered: Vec<&str> = order
        .iter()
        .map(|position| members[*position])
        .chain(members[order.len()..].iter().copied())
        .collect();
    let program = |members: &[&str]| {
        let lines: String = members
            .iter()
            .map(|member| format!("    {member}\n"))
            .collect();
        let program = Program::new(format!("{TAG}structure def Asm {{\n{lines}}}\n"), &["Asm"]);
        match tried {
            Some(tried) => program.trying("Asm.n", tried),
            None => program,
        }
    };
    let constraints = |members: &[&str]| -> Vec<String> {
        members
            .iter()
            .filter(|member| member.starts_with("constraint"))
            .map(|member| (*member).to_owned())
            .collect()
    };
    let (as_written, as_ordered) = (constraints(members), constraints(&ordered));
    let mut held: Vec<Held> = cells.iter().map(|cell| Held::at(cell)).collect();
    for (was, constraint) in as_written.iter().enumerate() {
        let is = as_ordered
            .iter()
            .position(|ordered| ordered == constraint)
            .expect("a reordering keeps every constraint");
        held.push(Held::between(
            &format!("Asm/constraint[{was}]"),
            &format!("Asm/constraint[{is}]"),
        ));
    }
    held.push(Held::at("Asm/summary"));
    held.push(Held::SameDefaultRoots {
        renamed: Vec::new(),
    });
    Pair {
        what: format!("the members {members:?} in the order {ordered:?}"),
        left: program(members),
        right: program(&ordered),
        held,
        left_out: LeftOut::nothing(),
    }
}

/// Each a `let` or a parameter `b`, a member that reads it, and a constraint
/// over the two: the shapes where a member answers alike written before or
/// after what it reads.
const READING_A_LATER_LET: [[&str; 3]; 5] = [
    ["let b = 2", "let a = b + 1", "constraint a > 0"],
    ["let b = 2", "let a = b * 2.5", "constraint a > 0"],
    ["let b = 7", "let a = b / 2", "constraint a > 3"],
    ["let b = 10mm", "let a = 1", "constraint b > 0mm"],
    [
        "param b : Length = 10mm",
        "let a = b + 5mm",
        "constraint a > 0mm",
    ],
];

/// The shapes where it does not: a `let` that reads a `let` written after
/// it, and is added to a length, or passed to a function whose result a
/// constraint then reads.
const MISTYPED_BEFORE_ITS_LET: [[&str; 3]; 4] = [
    ["let b = 10mm", "let a = b + 5mm", "constraint a > 0mm"],
    [
        "let b : Length = 10mm",
        "let a : Length = b + 5mm",
        "constraint a > 0mm",
    ],
    ["let b = 10mm", "let a = double(b)", "constraint a > 0mm"],
    ["let b = 2", "let a = sum(1, b)", "constraint a > 0"],
];

/// A `let` that reads a `let` written after it is typed as a bare `Real`
/// where it is read, by the existing compile the second output takes names
/// and types from. So member order decides whether the program compiles,
/// and whether a constraint over a function's result is given a unit. The
/// defect is owned by #6584.
pub const A_LET_BEFORE_THE_LET_IT_READS: Finding = Finding {
    what: "a let written before the let it reads is typed Real there",
    pairs: || {
        MISTYPED_BEFORE_ITS_LET
            .iter()
            .map(a_let_moved_first)
            .collect()
    },
};

/// `members` as written, and with the second, which reads the first,
/// written first.
fn a_let_moved_first(members: &[&str; 3]) -> Pair {
    let program = |order: [usize; 3]| {
        let lines: String = order
            .iter()
            .map(|position| format!("    {}\n", members[*position]))
            .collect();
        Program::new(
            format!(
                "fn double(p : Length) -> Length {{ p * 2 }}\n\
                 fn sum(p : Int, q : Int) -> Int {{ p + q }}\n\
                 structure def Asm {{\n{lines}}}\n"
            ),
            &["Asm"],
        )
    };
    Pair {
        what: format!("`{}` written before `{}`", members[1], members[0]),
        left: program([0, 1, 2]),
        right: program([1, 0, 2]),
        held: ["Asm.a", "Asm.b", "Asm/constraint[0]", "Asm/summary"]
            .into_iter()
            .map(Held::at)
            .collect(),
        left_out: LeftOut::nothing(),
    }
}

/// Three definitions, each using the one before, in every order but the
/// one written.
fn definitions_reordered() -> Vec<Pair> {
    let definitions = [
        TAG,
        "structure def Asm { param t : Length = 2mm   constraint t >= 3mm   sub s : Tag }\n",
        "structure def Holder { sub a : Asm   let k = self.a.s.k }\n",
    ];
    let program = |order: &[usize]| {
        let text: String = order
            .iter()
            .map(|position| definitions[*position])
            .collect();
        Program::new(text, &["Holder"])
    };
    let mut held: Vec<Held> = [
        "Holder.a.t",
        "Holder.a.s.k",
        "Holder.a/constraint[0]",
        "Holder.k",
        "Holder.a/as-value",
        "Holder/summary",
    ]
    .into_iter()
    .map(Held::at)
    .collect();
    held.push(Held::SameDefaultRoots {
        renamed: Vec::new(),
    });
    orders(definitions.len())
        .into_iter()
        .map(|order| Pair {
            what: format!("three definitions in the order {order:?}"),
            left: program(&[0, 1, 2]),
            right: program(&order),
            held: held.clone(),
            left_out: LeftOut::nothing(),
        })
        .collect()
}

/// The program whose renamings are walked: `member` is the name of the
/// parameter, `part` of the definition of the sub, `whole` of the root.
fn renamable(member: &str, part: &str, whole: &str) -> Program {
    Program::new(
        format!(
            "structure def {part} {{ param k : Int = 7 }}\n\
             structure def {whole} {{\n    param {member} : Length = 2mm\n    \
             let w = {member} * 2\n    constraint {member} >= 3mm\n    sub s : {part} {{ k = 9 }}\n    \
             let v = {part}(k: 1)\n    let double = self.s.k * 2\n}}\n"
        ),
        &[whole],
    )
}

fn member_renamed() -> Pair {
    let mut held: Vec<Held> = [
        "Asm.w",
        "Asm/constraint[0]",
        "Asm.s.k",
        "Asm.v",
        "Asm.double",
        "Asm/summary",
    ]
    .into_iter()
    .map(Held::at)
    .collect();
    held.push(Held::between("Asm.t", "Asm.thickness"));
    held.push(Held::SameDefaultRoots {
        renamed: Vec::new(),
    });
    Pair {
        what: "the parameter `t` renamed `thickness`".to_owned(),
        left: renamable("t", "Tag", "Asm"),
        right: renamable("thickness", "Tag", "Asm"),
        held,
        left_out: LeftOut::nothing(),
    }
}

fn definition_renamed() -> Pair {
    let mut held: Vec<Held> = [
        ".t",
        ".w",
        "/constraint[0]",
        ".s.k",
        ".v/made[0].k",
        ".double",
        "/summary",
    ]
    .into_iter()
    .map(|below| Held::between(&format!("Asm{below}"), &format!("Assembly{below}")))
    .collect();
    held.push(Held::SameDefaultRoots {
        renamed: vec![("Asm".to_owned(), "Assembly".to_owned())],
    });
    Pair {
        what: "the definitions `Tag` and `Asm` renamed `Label` and `Assembly`".to_owned(),
        left: renamable("t", "Tag", "Asm"),
        right: renamable("t", "Label", "Assembly"),
        held,
        left_out: LeftOut::nothing(),
    }
}
