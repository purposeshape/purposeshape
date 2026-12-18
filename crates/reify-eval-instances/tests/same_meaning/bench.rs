//! The root definition the laws about expressions write their cases into,
//! several cases to a program: a few names of each sort a case may read, and
//! each case's own cells and constraints after them.

use crate::pair::{Added, Held, LeftOut, Pair};
use crate::program::{Program, path};

/// The root definition's name.
pub const ROOT: &str = "Top";

/// The `Int` things a case may read: two with a value, one with none, one
/// that reads a cell on a ring and so is blocked, and two literals.
pub const INTS: [&str; 6] = ["a", "b", "u", "ra", "0", "1"];

/// The `Bool` things a case may read: a true and a false parameter, one
/// with no value, one that reads a cell on a ring, and the two literals,
/// which decide an `and` or an `or` before any cell is read.
pub const BOOLS: [&str; 6] = ["on", "off", "ub", "rc", "true", "false"];

/// The definitions whose subs make the bench's rings: each `out` is its
/// `inp`, and two subs of one are given each other's `out`.
const WIRES: &str = "\
structure def Wire { param inp : Int = 0   pub let out : Int = inp }
structure def Flag { param inp : Bool = false   pub let out : Bool = inp }
";

/// What every program of the bench declares before its cases. `u`, `ub`
/// and `lu` are a root's parameters with no value. `ra` and `rc` each read
/// a cell on a ring.
const NAMES: &str = "\
    param a : Int = 2
    param b : Int = 5
    param u : Int
    param on : Bool = true
    param off : Bool = false
    param ub : Bool
    param lu : Length
    sub w1 : Wire { inp = self.w2.out }
    sub w2 : Wire { inp = self.w1.out }
    sub f1 : Flag { inp = self.f2.out }
    sub f2 : Flag { inp = self.f1.out }
    let ra : Int = self.w1.out
    let rc : Bool = self.f1.out
";

/// One member a case writes into the root definition.
#[derive(Debug, Clone)]
pub enum Member {
    Let {
        name: String,
        value: String,
    },
    Constraint(String),
    /// A `forall` block, as its whole source line.
    Block(String),
}

impl Member {
    pub fn cell(name: &str, value: impl ToString) -> Member {
        Member::Let {
            name: name.to_owned(),
            value: value.to_string(),
        }
    }

    pub fn constraint(condition: impl ToString) -> Member {
        Member::Constraint(condition.to_string())
    }

    fn text(&self) -> String {
        match self {
            Member::Let { name, value } => format!("    let {name} = {value}\n"),
            Member::Constraint(condition) => format!("    constraint {condition}\n"),
            Member::Block(line) => format!("    {line}\n"),
        }
    }
}

/// One design written two ways, as the members each way adds to the root.
/// The two ways' cells of one name answer alike, and so do their
/// constraints, taken in order. A cell only the right way has is one the
/// rewrite added.
#[derive(Debug, Clone)]
pub struct Case {
    pub what: String,
    pub left: Vec<Member>,
    pub right: Vec<Member>,
    /// Paths below the root that answer alike beside those: the left way's
    /// and the right way's, each as the text after the root's name.
    pub also: Vec<(String, String)>,
}

/// The pairs of programs that hold `cases`, `per_program` to a pair, each
/// program declaring `before` ahead of the root definition. `class` says
/// whether the law leaves the class of an undetermined verdict out.
pub fn pairs(before: &str, cases: &[Case], per_program: usize, class: bool) -> Vec<Pair> {
    cases
        .chunks(per_program)
        .map(|cases| pair(before, cases, class))
        .collect()
}

fn pair(before: &str, cases: &[Case], class: bool) -> Pair {
    let mut held = vec![Held::at(&format!("{ROOT}/summary"))];
    let mut added = Vec::new();
    let (mut left_constraints, mut right_constraints) = (0, 0);
    for case in cases {
        let (left_cells, left_count) = cells_and_constraints(&case.left);
        let (right_cells, right_count) = cells_and_constraints(&case.right);
        for cell in &right_cells {
            if left_cells.contains(cell) {
                held.push(Held::at(&format!("{ROOT}.{cell}")));
            } else {
                added.push(Added::Cell(path(&format!("{ROOT}.{cell}"))));
            }
        }
        assert_eq!(
            left_count, right_count,
            "{}: the two ways write as many constraints",
            case.what
        );
        for k in 0..left_count {
            held.push(Held::between(
                &format!("{ROOT}/constraint[{}]", left_constraints + k),
                &format!("{ROOT}/constraint[{}]", right_constraints + k),
            ));
        }
        left_constraints += left_count;
        right_constraints += right_count;
        for (left, right) in &case.also {
            held.push(Held::between(
                &format!("{ROOT}{left}"),
                &format!("{ROOT}{right}"),
            ));
        }
    }
    let whats: Vec<&str> = cases.iter().map(|case| case.what.as_str()).collect();
    Pair {
        what: whats.join("\n"),
        left: program(before, cases.iter().flat_map(|case| &case.left)),
        right: program(before, cases.iter().flat_map(|case| &case.right)),
        held,
        left_out: LeftOut { class, added },
    }
}

/// The names of the cells `members` declare, and how many constraints.
fn cells_and_constraints(members: &[Member]) -> (Vec<&str>, usize) {
    let cells = members
        .iter()
        .filter_map(|member| match member {
            Member::Let { name, .. } => Some(name.as_str()),
            Member::Constraint(_) | Member::Block(_) => None,
        })
        .collect();
    let constraints = members
        .iter()
        .filter(|member| matches!(member, Member::Constraint(_)))
        .count();
    (cells, constraints)
}

/// The program of the root definition holding `members` after the bench's
/// names, with `before` ahead of it.
pub fn program<'m>(before: &str, members: impl Iterator<Item = &'m Member>) -> Program {
    let members: String = members.map(Member::text).collect();
    Program::new(
        format!("{WIRES}{before}structure def {ROOT} {{\n{NAMES}{members}}}\n"),
        &[ROOT],
    )
}
