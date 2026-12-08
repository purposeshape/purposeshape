//! The designs the gate walks (design section 4), each a family of small
//! snapshots in the model of `sequences::design`. A family's first edit is
//! the one the requests and budgets alphabets offer.

use super::family::{Demand, Edit, Family};
use crate::sequences::design::{
    Inputs, Key, ModelPath, Val, cell, declaration, declarer, input, inputs, int, members, named,
    path, root, scope, step,
};

/// The root scope "top" whose members are `members`, under the input
/// "top.members".
fn top(members_of_top: Val) -> Inputs {
    inputs([
        (root("top"), declaration(scope("top.members"))),
        (named("top.members"), members_of_top),
    ])
}

fn member(name: &str) -> ModelPath {
    path("top", [step(name)])
}

/// The paths of the root and of `names` under it, and a path no node is
/// declared at.
fn compared(names: &[&str]) -> Vec<ModelPath> {
    let named = names.iter().map(|name| member(name));
    let root = path("top", []);
    [root]
        .into_iter()
        .chain(named)
        .chain([member("z")])
        .collect()
}

/// The edit setting the input `name` to `value`.
fn set(label: &'static str, name: &str, value: i64) -> Edit {
    let change: (Key, Option<Val>) = (named(name), Some(int(value)));
    Edit {
        label,
        changes: vec![change],
    }
}

fn demand(label: &'static str, names: &[&str]) -> Demand {
    Demand {
        label,
        paths: names.iter().map(|name| member(name)).collect(),
    }
}

/// `top { x = cell[a], y = cell[x, b] }`, a = 1 and b = 10; nothing reads
/// u. The kept set, dirtying, settling, told once, ends, replaced demands,
/// nothing done where nothing read changed.
pub fn two_cells_one_reading_the_other() -> Family {
    let mut design = top(members([
        (step("x"), cell([input("a")])),
        (step("y"), cell([declarer([step("x")]), input("b")])),
    ]));
    design.extend([(named("a"), int(1)), (named("b"), int(10))]);
    Family {
        name: "two cells, one reading the other",
        inputs: design,
        edits: vec![
            set("a := 2", "a", 2),
            set("a := 1", "a", 1),
            set("u := 1", "u", 1),
        ],
        demands: vec![
            demand("[x]", &["x"]),
            demand("[y]", &["y"]),
            demand("[x, y]", &["x", "y"]),
            demand("[]", &[]),
        ],
        compared: compared(&["x", "y"]),
        plain: true,
    }
}

/// `top { x = cell[a], y = cell[b] }`, a = 1 and b = 10; nothing reads u.
/// Budgets; an entry only the source's demand kept; a request told nothing
/// after its budget ended it.
pub fn two_cells_apart() -> Family {
    let mut design = top(members([
        (step("x"), cell([input("a")])),
        (step("y"), cell([input("b")])),
    ]));
    design.extend([(named("a"), int(1)), (named("b"), int(10))]);
    Family {
        name: "two cells apart",
        inputs: design,
        edits: vec![set("a := 2", "a", 2), set("u := 1", "u", 1)],
        demands: vec![
            demand("[x]", &["x"]),
            demand("[y]", &["y"]),
            demand("[x, y]", &["x", "y"]),
        ],
        compared: compared(&["x", "y"]),
        plain: true,
    }
}
