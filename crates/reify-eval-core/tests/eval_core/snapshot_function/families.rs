//! The designs the gate walks, each a family of small
//! snapshots in the model of `sequences::design`. A family's first edit is
//! the one the requests and budgets alphabets offer.

use super::family::{Demand, Edit, Family};
use crate::sequences::design::{
    Bind, Decl, Inputs, Key, ModelPath, Val, bound, cell, declaration, declarer, depth_limit,
    divided, index, input, inputs, int, measure, members, named, path, picker, root, scope, shape,
    step,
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
    set_each(label, &[(name, value)])
}

/// The edit setting each input named to its value.
fn set_each(label: &'static str, values: &[(&str, i64)]) -> Edit {
    let changes = values.iter().map(|(name, value)| {
        let change: (Key, Option<Val>) = (named(name), Some(int(*value)));
        change
    });
    Edit {
        label,
        changes: changes.collect(),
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
        work_judged: true,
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
        work_judged: true,
    }
}

/// `top { q0 = cell[k], q = cell[q0], d = cell[b], x = cell[q, d] }`, k =
/// 10 and b = 1. x reads q before d, and q lies above d in the order a
/// confirmation takes entries in, so an edit of b alone defers d behind
/// x's earlier read and makes x dirty.
pub fn a_reader_deferred_behind_an_earlier_read() -> Family {
    let mut design = top(members([
        (step("q0"), cell([input("k")])),
        (step("q"), cell([declarer([step("q0")])])),
        (step("d"), cell([input("b")])),
        (
            step("x"),
            cell([declarer([step("q")]), declarer([step("d")])]),
        ),
    ]));
    design.extend([(named("k"), int(10)), (named("b"), int(1))]);
    Family {
        name: "a reader deferred behind an earlier read",
        inputs: design,
        edits: vec![set("b := 2", "b", 2), set("k := 11", "k", 11)],
        demands: vec![demand("[x]", &["x"]), demand("[d]", &["d"])],
        compared: compared(&["q0", "q", "d", "x"]),
        plain: true,
        work_judged: true,
    }
}

/// `top { s = shape(side), m = measure(s) }`, side = 1; nothing reads u.
/// Each of s and m runs a section on the toy kernel, so a turn leaves the
/// request for m on a running section: an entry the source was answering
/// again when its child was made; a demand replaced and a request ended
/// against a running section.
pub fn a_measure_over_a_shape() -> Family {
    let mut design = top(members([
        (step("s"), shape(input("side"))),
        (step("m"), measure(declarer([step("s")]))),
    ]));
    design.extend([(named("side"), int(1))]);
    Family {
        name: "a measure over a shape",
        inputs: design,
        edits: vec![set("side := 2", "side", 2), set("u := 1", "u", 1)],
        demands: vec![demand("[m]", &["m"]), demand("[]", &[])],
        compared: compared(&["s", "m"]),
        plain: true,
        work_judged: true,
    }
}

/// The edit setting the depth setting to `depth`.
fn set_depth(label: &'static str, depth: u64) -> Edit {
    Edit {
        label,
        changes: vec![(depth_limit(), Some(bound(depth)))],
    }
}

/// `top { g { t = cell[t0] }, q = cell[g/t] }`, t0 = 4, under a depth
/// setting of 1, where g/t is too deep and q is blocked by it; nothing
/// reads u. An edit of the setting removes from what a new snapshot
/// inherits each entry whose check comes out otherwise, and leaves its
/// readers dirty with no input of theirs changed. Not plain.
pub fn a_cell_past_a_depth_setting() -> Family {
    let mut design = top(members([
        (step("g"), scope("g.members")),
        (step("q"), cell([declarer([step("g"), step("t")])])),
    ]));
    design.extend([
        (
            named("g.members"),
            members([(step("t"), cell([input("t0")]))]),
        ),
        (named("t0"), int(4)),
        (depth_limit(), bound(1)),
    ]);
    let mut compared = compared(&["g", "q"]);
    compared.push(path("top", [step("g"), step("t")]));
    Family {
        name: "a cell past a depth setting",
        inputs: design,
        edits: vec![
            set_depth("depth := 3", 3),
            set_depth("depth := 2", 2),
            set_depth("depth := 1", 1),
            set("u := 1", "u", 1),
        ],
        demands: vec![demand("[q]", &["q"])],
        compared,
        plain: false,
        work_judged: false,
    }
}

/// `top { x = cell[a] / ten, y = cell[x, b] }`, a = 1, ten = 10 and b =
/// 10, so x is 0; nothing reads u. a := 2 changes what x read and leaves
/// its answer, so y is not resolved again; a := 20 makes x 2.
pub fn a_cell_an_edit_leaves_as_it_was() -> Family {
    let mut design = top(members([
        (step("x"), divided(cell([input("a")]), input("ten"))),
        (step("y"), cell([declarer([step("x")]), input("b")])),
    ]));
    design.extend([
        (named("a"), int(1)),
        (named("ten"), int(10)),
        (named("b"), int(10)),
    ]);
    Family {
        name: "a cell an edit leaves as it was",
        inputs: design,
        edits: vec![
            set("a := 2", "a", 2),
            set("a := 20", "a", 20),
            set("u := 1", "u", 1),
        ],
        demands: vec![demand("[y]", &["y"]), demand("[x]", &["x"])],
        compared: compared(&["x", "y"]),
        plain: true,
        work_judged: true,
    }
}

/// The member at `at` of the scope "top/arms".
fn arm(at: u64) -> ModelPath {
    path("top", [step("arms"), index(at)])
}

/// The scope "top/arms", whose members are `arm_0` at [0], a cell over the
/// input est at [1], and `others`, under the input "arms.members".
fn arms(arm_0: Decl, others: impl IntoIterator<Item = (&'static str, Decl)>) -> Val {
    let others = others.into_iter().map(|(name, decl)| (step(name), decl));
    let indexed = [(index(0), arm_0), (index(1), cell([input("est")]))];
    members(indexed.into_iter().chain(others))
}

/// A picker reading the arm of "top/arms" that `pick` names.
fn picking(pick: Bind) -> Decl {
    picker(pick, declarer([step("arms")]))
}

/// `top { f = cell[d], arms, r = picker(f, arms), ri = picker(d, arms) }`
/// with the arms `arms_members`, d = 0, bs = 2 and est = 3: r and ri read
/// arms/[0] while d is 0, arms/[1] once it is 1.
fn pickers(arms_members: Val) -> Inputs {
    let mut design = top(members([
        (step("f"), cell([input("d")])),
        (step("arms"), scope("arms.members")),
        (step("r"), picking(declarer([step("f")]))),
        (step("ri"), picking(input("d"))),
    ]));
    design.extend([
        (named("arms.members"), arms_members),
        (named("d"), int(0)),
        (named("bs"), int(2)),
        (named("est"), int(3)),
    ]);
    design
}

/// The edits of the picker families: d and bs set together, each alone,
/// and u, which nothing reads.
fn picker_edits() -> Vec<Edit> {
    vec![
        set_each("d := 1 and bs := 3", &[("d", 1), ("bs", 3)]),
        set("bs := 3", "bs", 3),
        set("d := 1", "d", 1),
        set("u := 1", "u", 1),
    ]
}

/// The root, the paths of `names` under it, each arm of "top/arms" at
/// `arms`, and a path no node is declared at.
fn compared_with_arms(names: &[&str], arms: &[ModelPath]) -> Vec<ModelPath> {
    let mut compared = compared(names);
    compared.extend(arms.iter().cloned());
    compared
}

/// `top { f = cell[d], arms { [0] = shape(bs), [1] = cell[est] },
/// r = picker(f, arms), ri = picker(d, arms) }`: r and ri answer a
/// wrong-type failure while they point at the box, which each reads
/// directly. Reader-first after one edit and over several: an edit of d
/// and bs together turns both away from a box of the new side.
pub fn a_picker_leaving_a_costly_arm() -> Family {
    let costly = shape(input("bs"));
    Family {
        name: "a picker leaving a costly arm",
        inputs: pickers(arms(costly, [])),
        edits: picker_edits(),
        demands: vec![
            demand("[r]", &["r"]),
            demand("[ri]", &["ri"]),
            Demand {
                label: "[arms/[0]]",
                paths: vec![arm(0)],
            },
        ],
        compared: compared_with_arms(&["f", "arms", "r", "ri"], &[arm(0), arm(1)]),
        plain: true,
        work_judged: true,
    }
}

/// The pickers over `arms { [0] = measure(box), box = shape(bs), [1] =
/// cell[est] }`: the box is two reads below r, which the core rebuilds
/// with its new side when r leaves the arm. Its boxes no demand needed are
/// counted, not judged.
pub fn a_picker_leaving_an_arm_over_a_shape() -> Family {
    let over_the_box = measure(declarer([step("box")]));
    let the_box = ("box", shape(input("bs")));
    let the_box_path = path("top", [step("arms"), step("box")]);
    Family {
        name: "a picker leaving an arm over a shape",
        inputs: pickers(arms(over_the_box, [the_box])),
        edits: picker_edits(),
        demands: vec![demand("[r]", &["r"])],
        compared: compared_with_arms(&["f", "arms", "r", "ri"], &[arm(0), the_box_path, arm(1)]),
        plain: true,
        work_judged: false,
    }
}

/// `top { f = cell[a], arms { [0] = shape(bs), [1] = cell[est] },
/// r = picker(f, arms), sc = cell[side], sc2 = cell[sc], s = shape(sc2) }`,
/// a = 0, bs = 5, est = 3, side = 1. s lies above arms/[0] in the order a
/// confirmation takes entries in, so after the edit the arm is deferred
/// before the walk is held on s's section; every side the boxes are made
/// with is different. An entry the source deferred; an entry passed over
/// at a walk's end; the source's altered nodes carried to its child.
pub fn a_picker_beside_a_held_shape() -> Family {
    let mut design = top(members([
        (step("f"), cell([input("a")])),
        (step("arms"), scope("arms.members")),
        (step("r"), picking(declarer([step("f")]))),
        (step("sc"), cell([input("side")])),
        (step("sc2"), cell([declarer([step("sc")])])),
        (step("s"), shape(declarer([step("sc2")]))),
    ]));
    design.extend([
        (named("arms.members"), arms(shape(input("bs")), [])),
        (named("a"), int(0)),
        (named("bs"), int(5)),
        (named("est"), int(3)),
        (named("side"), int(1)),
    ]);
    let all_three = &[("a", 1), ("bs", 6), ("side", 2)];
    Family {
        name: "a picker beside a held shape",
        inputs: design,
        edits: vec![
            set_each("a := 1 and bs := 6 and side := 2", all_three),
            set("u := 1", "u", 1),
        ],
        demands: vec![
            demand("[r, s]", &["r", "s"]),
            Demand {
                label: "[arms/[0]]",
                paths: vec![arm(0)],
            },
            demand("[r]", &["r"]),
        ],
        compared: compared_with_arms(&["f", "arms", "r", "sc", "sc2", "s"], &[arm(0), arm(1)]),
        plain: true,
        work_judged: true,
    }
}
