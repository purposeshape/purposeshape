//! The designs the gate walks, each a family of small
//! snapshots in the model of `sequences::design`. A family's first edit is
//! the one the requests and budgets alphabets offer.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Kind, KindId};

use super::family::{Demand, Design, Edit, EditId, Family, OneComputation, Rule, Sort};
use crate::sequences::design::{
    Bind, Decl, Inputs, Key, ModelPath, Part, Val, bound, call, call_step, calls_value, cell,
    children_limit, declaration, declarer, depth_limit, divided, flag, index, input, inputs, int,
    measure, members, named, passed, path, picker, probe, problem, root, scope, shape, site, slow,
    solve, solved_int, step, when,
};
use crate::toy::{Cell, Scope, Shape, Solve, Solved};

/// The root scope "top" whose members are `members`, under the input
/// "top.members".
fn top(members_of_top: Val) -> Inputs {
    inputs([
        (root("top"), declaration(scope("top.members"))),
        (named("top.members"), members_of_top),
    ])
}

/// The rules R0 to R5.
const R0_TO_R5: [Rule; 6] = [Rule::R0, Rule::R1, Rule::R2, Rule::R3, Rule::R4, Rule::R5];

/// The rules R0 to R6.
const R0_TO_R6: [Rule; 7] = [
    Rule::R0,
    Rule::R1,
    Rule::R2,
    Rule::R3,
    Rule::R4,
    Rule::R5,
    Rule::R6,
];

fn asserting(rules: &[Rule]) -> BTreeSet<Rule> {
    rules.iter().copied().collect()
}

/// The nodes at `paths`, of `kind`, one computation that may run together.
fn together(kind: KindId, paths: Vec<ModelPath>) -> OneComputation {
    OneComputation {
        paths,
        kind,
        sort: Sort::MayRunTogether,
    }
}

/// The nodes at `paths`, of `kind`, one computation reading the same
/// places.
fn joining(kind: KindId, paths: Vec<ModelPath>) -> OneComputation {
    OneComputation {
        paths,
        kind,
        sort: Sort::Joining,
    }
}

/// The members `names` of the root, cells that may run together.
fn cells_together(names: &[&str]) -> OneComputation {
    together(Cell::ID, names.iter().map(|name| member(name)).collect())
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
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
    }
}

/// `two_cells_one_reading_the_other` with one edit more, v := 1, of a
/// second input nothing reads: so that a snapshot edited by a := 2 has two
/// edits, u := 1 and v := 1, each making a snapshot new to the session
/// that inherits from it (task #12070's siblings walk). Its other edits
/// lead back to snapshots made before.
pub fn two_cells_one_reading_the_other_with_two_unread_edits() -> Family {
    let mut family = two_cells_one_reading_the_other();
    family.edits.push(set("v := 1", "v", 1));
    family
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
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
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
        design: Design::Plain,
        one_computation: vec![cells_together(&["q0", "q"])],
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { s = shape(side), m = measure(s) }`, side = 1; nothing reads u.
/// Each of s and m runs a section on the toy kernel, so a turn leaves the
/// request for m on a running section: an entry the source was answering
/// again when its child was made; a demand replaced and a request ended
/// against a running section. Where only [s] was asked before an edit of
/// side, a request for [m] there asks for a node no request asked before,
/// which reads s while the new snapshot's walk is still to confirm it.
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
        demands: vec![
            demand("[m]", &["m"]),
            demand("[]", &[]),
            demand("[s]", &["s"]),
        ],
        compared: compared(&["s", "m"]),
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
    }
}

/// The edit setting the depth setting to `depth`.
fn set_depth(label: &'static str, depth: u64) -> Edit {
    Edit {
        label,
        changes: vec![(depth_limit(), Some(bound(depth)))],
    }
}

/// The edit setting the children setting to `children`.
fn set_children(label: &'static str, children: u64) -> Edit {
    Edit {
        label,
        changes: vec![(children_limit(), Some(bound(children)))],
    }
}

/// `top { g { t = cell[t0] }, q = cell[g/t] }`, t0 = 4, under a depth
/// setting of 1, where g/t is too deep and q is blocked by it; nothing
/// reads u. An edit of the setting removes from what a new snapshot
/// inherits each entry whose check comes out otherwise, and leaves its
/// readers dirty with no input of theirs changed. At depth 3, q and g/t
/// are twins. Under a children setting of 1, top, which declares two
/// members, fails; under 2 it does not, so an edit between the two, either
/// way, changes top's check. Not plain.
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
    let g_t = path("top", [step("g"), step("t")]);
    let mut compared = compared(&["g", "q"]);
    compared.push(g_t.clone());
    Family {
        name: "a cell past a depth setting",
        inputs: design,
        edits: vec![
            set_depth("depth := 3", 3),
            set_depth("depth := 2", 2),
            set_depth("depth := 1", 1),
            set("u := 1", "u", 1),
            set_children("children := 1", 1),
            set_children("children := 2", 2),
        ],
        demands: vec![demand("[q]", &["q"])],
        compared,
        design: Design::NotPlain,
        one_computation: vec![together(Cell::ID, vec![member("q"), g_t])],
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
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
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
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
        design: Design::Plain,
        one_computation: vec![cells_together(&["r", "ri"])],
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
    }
}

/// The pickers over `arms { [0] = measure(box), box = shape(bs), [1] =
/// cell[est] }`: the box is one read below the arm r leaves, two below r.
/// A costly step waits for a demanded path at every depth: an edit of d
/// and bs together turns r away from the arm, and the box is not made with
/// its new side.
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
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
    }
}

/// The pickers over `arms { [0] = cell[mid], mid = measure(box), box =
/// shape(bs), [1] = cell[est] }`: the box is two reads below the arm r
/// leaves, and, as one read below it, is not made with its new side when
/// r leaves the arm.
pub fn a_picker_leaving_an_arm_two_reads_over_a_shape() -> Family {
    let over_mid = cell([declarer([step("mid")])]);
    let mid = ("mid", measure(declarer([step("box")])));
    let the_box = ("box", shape(input("bs")));
    let below_the_arm = [
        arm(0),
        path("top", [step("arms"), step("mid")]),
        path("top", [step("arms"), step("box")]),
        arm(1),
    ];
    Family {
        name: "a picker leaving an arm two reads over a shape",
        inputs: pickers(arms(over_mid, [mid, the_box])),
        edits: picker_edits(),
        demands: vec![demand("[r]", &["r"])],
        compared: compared_with_arms(&["f", "arms", "r", "ri"], &below_the_arm),
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
    }
}

/// The pickers over `arms { [0] = cell[upper], upper = cell[mid], mid =
/// measure(box), box = shape(bs), [1] = cell[est] }`: the box is three
/// reads below the arm r leaves, and is not made with its new side when r
/// leaves the arm. arms/[0] and upper are twins, one reading the other: a
/// cell over one term each, the same answer, so one computation.
pub fn a_picker_leaving_an_arm_three_reads_over_a_shape() -> Family {
    let over_upper = cell([declarer([step("upper")])]);
    let upper = ("upper", cell([declarer([step("mid")])]));
    let mid = ("mid", measure(declarer([step("box")])));
    let the_box = ("box", shape(input("bs")));
    let below_the_arm = [
        arm(0),
        path("top", [step("arms"), step("upper")]),
        path("top", [step("arms"), step("mid")]),
        path("top", [step("arms"), step("box")]),
        arm(1),
    ];
    let twins = vec![arm(0), path("top", [step("arms"), step("upper")])];
    Family {
        name: "a picker leaving an arm three reads over a shape",
        inputs: pickers(arms(over_upper, [upper, mid, the_box])),
        edits: picker_edits(),
        demands: vec![demand("[r]", &["r"])],
        compared: compared_with_arms(&["f", "arms", "r", "ri"], &below_the_arm),
        design: Design::Plain,
        one_computation: vec![together(Cell::ID, twins)],
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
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
        design: Design::Plain,
        one_computation: vec![cells_together(&["sc", "sc2"])],
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
    }
}

/// The edit setting the flag `name` to `value`.
fn set_flag(label: &'static str, name: &str, value: bool) -> Edit {
    Edit {
        label,
        changes: vec![(named(name), Some(flag(value)))],
    }
}

/// The edit removing the input `name`.
fn removed(label: &'static str, name: &str) -> Edit {
    Edit {
        label,
        changes: vec![(named(name), None)],
    }
}

/// `top { q = call([i], q.calls), r = call([q's child], r.calls) }`, i =
/// 1, each declaring one child at site 1: q's a cell given q's sum, r's a
/// cell given r's sum plus 100. So q's child is 1 and q is 2, r's child is
/// 101 and r is 102; i := 2 makes them 2, 4, 102 and 104. Nothing reads u.
/// An edit of i answers q again with another record of children, which
/// makes q's child dirty, and the walk decides it for its kept readers: q,
/// its declarer, and r, which declared a child at the same step and is not
/// its declarer. Not plain.
pub fn a_call_reading_another_call_s_child() -> Family {
    let q_child = child_of("q");
    let r = call(
        [declarer([step("q"), call_step(&[1], None)])],
        input("r.calls"),
    );
    let mut design = top(members([
        (step("q"), call([input("i")], input("q.calls"))),
        (step("r"), r),
    ]));
    design.extend([
        (
            named("q.calls"),
            calls_value([site(&[1], false, 0, cell([]))]),
        ),
        (
            named("r.calls"),
            calls_value([site(&[1], false, 100, cell([]))]),
        ),
        (named("i"), int(1)),
    ]);
    let mut compared = compared(&["q", "r"]);
    compared.extend([q_child.clone(), child_of("r")]);
    Family {
        name: "a call reading another call's child",
        inputs: design,
        edits: vec![
            set("i := 2", "i", 2),
            set("i := 1", "i", 1),
            set("u := 1", "u", 1),
        ],
        demands: vec![
            demand("[r]", &["r"]),
            Demand {
                label: "[q's child]",
                paths: vec![q_child],
            },
        ],
        compared,
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { c = call([i], c.calls), r = cell[c] }`, i = 1, c declaring a
/// child at each of sites 1, 2 and 3, a cell given c's sum; so each child
/// is 1, c is 4 and r is 4, and i := 2 doubles them. Under a children
/// setting of 2, c, whose run declares three children, fails and r is
/// blocked by it, while top, declaring two members, does not fail; under
/// 3 neither fails. An edit of the setting changes c's check and so its
/// answer, and r, which reads c's content, must be made dirty by it.
/// Nothing reads u, which is `u` until i := 2 makes it `u_after`: a walk
/// chooses the two values to set the order of the ids of a snapshot and
/// its edit by i (`id_order`). Not plain.
pub fn a_call_past_a_children_setting_and_its_reader(u: i64, u_after: i64) -> Family {
    let sites = [1, 2, 3].map(|at| site(&[at], false, 0, cell([])));
    let mut design = top(members([
        (step("c"), call([input("i")], input("c.calls"))),
        (step("r"), cell([declarer([step("c")])])),
    ]));
    design.extend([
        (named("c.calls"), calls_value(sites)),
        (named("i"), int(1)),
        (named("u"), int(u)),
    ]);
    Family {
        name: "a call past a children setting, and its reader",
        inputs: design,
        edits: vec![
            set_children("children := 2", 2),
            set_children("children := 3", 3),
            set_each("i := 2 and another u", &[("i", 2), ("u", u_after)]),
        ],
        demands: vec![demand("[r]", &["r"]), demand("[c]", &["c"])],
        compared: compared(&["c", "r"]),
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { call = call([x], calls) while on, r = cell[call, call's
/// grandchild] }`, x = 2: while on, the call declares at site 1 a call
/// given its sum less 2, which declares at its own site 1 a cell given its
/// sum. r keeps the grandchild, and only the call keeps its child, so the
/// call answered again while off drops the child from the index before the
/// walk could make it dirty: r back-reads the grandchild's declaration
/// through it, and must be made dirty when it leaves the index unconfirmed.
/// After the store-validity family of the same name. Not plain.
pub fn a_grandchild_under_a_call_declaring_its_child_only_when_on() -> Family {
    let child = call_step(&[1], None);
    let grandchild = path("top", [step("call"), child.clone(), child.clone()]);
    let middle = call([], input("inner"));
    let r = cell([
        declarer([step("call")]),
        declarer([step("call"), child.clone(), child]),
    ]);
    let mut design = top(members([
        (
            step("call"),
            when(call([input("x")], input("calls")), input("on")),
        ),
        (step("r"), r),
    ]));
    design.extend([
        (named("calls"), calls_value([site(&[1], false, -2, middle)])),
        (
            named("inner"),
            calls_value([site(&[1], false, 0, cell([]))]),
        ),
        (named("x"), int(2)),
        (named("on"), flag(true)),
    ]);
    let mut compared = compared(&["call", "r"]);
    compared.extend([child_of("call"), grandchild]);
    Family {
        name: "a grandchild under a call declaring its child only when on",
        inputs: design,
        edits: vec![
            set_flag("on := false", "on", false),
            set_flag("on := true", "on", true),
            set("u := 1", "u", 1),
        ],
        demands: vec![demand("[r]", &["r"]), demand("[call]", &["call"])],
        compared,
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// The members of top: g, a scope that also binds b to the input `b`,
/// which its scope reads nothing of.
fn a_scope_binding_b_to(b: &str) -> Val {
    let mut g = scope("g.members");
    g.bindings.insert(String::from("b"), input(b));
    members([(step("g"), g)])
}

/// The edit re-pointing g's binding b to the input `b`.
fn b_names(label: &'static str, b: &str) -> Edit {
    Edit {
        label,
        changes: vec![(named("top.members"), Some(a_scope_binding_b_to(b)))],
    }
}

/// `top { g { m = cell[g's b] } }`, g binding b to five = 5, with seven =
/// 7; nothing reads u. Re-pointing b answers g alike, its members as they
/// were, with another declaration, which m reads only through its passed
/// binding: a back read that keeps nothing, and nothing else m reads
/// changes. Only the declaration's change, carried to m's back read, makes
/// m dirty, and m answers 7.
pub fn a_member_reading_through_its_scope_s_binding() -> Family {
    let mut design = top(a_scope_binding_b_to("five"));
    design.extend([
        (
            named("g.members"),
            members([(step("m"), cell([passed("b", [])]))]),
        ),
        (named("five"), int(5)),
        (named("seven"), int(7)),
    ]);
    let g_m = path("top", [step("g"), step("m")]);
    let mut compared = compared(&["g"]);
    compared.push(g_m.clone());
    Family {
        name: "a member reading through its scope's binding",
        inputs: design,
        edits: vec![
            b_names("b := seven", "seven"),
            b_names("b := five", "five"),
            set("u := 1", "u", 1),
        ],
        demands: vec![
            Demand {
                label: "[g/m]",
                paths: vec![g_m],
            },
            demand("[g]", &["g"]),
        ],
        compared,
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
    }
}

/// The child a call at the member `call` declares at its site 1.
fn child_of(call: &str) -> ModelPath {
    member(call).child(call_step(&[1], None))
}

/// `top { m = call([i], calls) }`, i = 1, declaring its children only
/// while on reads true: at its one site, a cell given the call's sum less
/// one. The child answers i - 1 and m answers i plus the child, so m
/// answers 1 whether on or not while its record of the children its run
/// declared differs; i := 2 changes what the child is given, and m answers
/// 3, or 2 while off. Nothing reads u. Not plain.
pub fn a_call_declaring_its_child() -> Family {
    let m = when(call([input("i")], input("calls")), input("on"));
    let mut design = top(members([(step("m"), m)]));
    design.extend([
        (
            named("calls"),
            calls_value([site(&[1], false, -1, cell([]))]),
        ),
        (named("i"), int(1)),
        (named("on"), flag(true)),
    ]);
    let mut compared = compared(&["m"]);
    compared.push(child_of("m"));
    Family {
        name: "a call declaring its child",
        inputs: design,
        edits: vec![
            set_flag("on := false", "on", false),
            set_flag("on := true", "on", true),
            set("i := 2", "i", 2),
            set("u := 1", "u", 1),
        ],
        demands: vec![
            demand("[m]", &["m"]),
            Demand {
                label: "[m's child]",
                paths: vec![child_of("m")],
            },
        ],
        compared,
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// A binding to the member `name` of the bound node's declarer.
fn sibling(name: &str) -> Bind {
    declarer([step(name)])
}

/// A problem of one int unknown tried at each of `values` in order, with
/// `constraints` constraints.
fn ints(values: &[i64], constraints: u64) -> Val {
    let candidates = values.iter().map(|value| vec![Part::Int(*value)]);
    problem(candidates, constraints)
}

/// `top { s = solve(t; c), t = solved_int(s), c = cell[t, k], v = cell[v0],
/// pv = cell[v, k], w = cell[k], probe = probe(v; pv, w) }`, k = -1 and
/// v0 = 5. s tries t at 0 to 3 against c, which holds at 0 or more, so t
/// is 1, and k := -2 makes it 2. The probe tries v at 7 and reads pv,
/// which depends on its view, and w, which does not: its log is 6
/// depended, -1 did not, and k := -2 changes both reads. Nothing reads u,
/// so t on two snapshots it makes are passers. Not plain.
pub fn a_solve_its_solved_part_and_a_probe() -> Family {
    let mut design = top(members([
        (
            step("s"),
            solve(input("problem"), [sibling("t")], [sibling("c")]),
        ),
        (step("t"), solved_int(sibling("s"), 0)),
        (step("c"), cell([sibling("t"), input("k")])),
        (step("v"), cell([input("v0")])),
        (step("pv"), cell([sibling("v"), input("k")])),
        (step("w"), cell([input("k")])),
        (
            step("probe"),
            probe(
                input("probe.problem"),
                [sibling("v")],
                [sibling("pv"), sibling("w")],
            ),
        ),
    ]));
    design.extend([
        (named("problem"), ints(&[0, 1, 2, 3], 1)),
        (named("probe.problem"), ints(&[7], 2)),
        (named("k"), int(-1)),
        (named("v0"), int(5)),
    ]);
    let (k_is_minus_2, u_is_1) = (EditId(0), EditId(1));
    Family {
        name: "a solve, its solved part, and a probe",
        inputs: design,
        edits: vec![set("k := -2", "k", -2), set("u := 1", "u", 1)],
        demands: vec![
            demand("[s]", &["s"]),
            demand("[t]", &["t"]),
            demand("[probe]", &["probe"]),
        ],
        compared: compared(&["s", "t", "c", "v", "pv", "w", "probe"]),
        design: Design::NotPlain,
        one_computation: vec![together(Solved::<i64>::ID, vec![member("t")])],
        asserted: asserting(&[Rule::R1, Rule::R2, Rule::R3, Rule::R4, Rule::R5, Rule::R7]),
        solve_runs: BTreeMap::from([(k_is_minus_2, 1), (u_is_1, 0)]),
    }
}

/// `top { p = cell[g, q], q = cell[p, a], r = cell[p] }`, g = 1 and a = 1.
/// While g is present p reads q after it, so p and q are a ring: each
/// answers "cycle", and r, which reads p, is blocked by it. With g removed
/// p stops at its first term and answers 0, q answers a, and r 0. Not
/// plain.
pub fn a_ring_that_an_input_opens() -> Family {
    let mut design = top(members([
        (step("p"), cell([input("g"), sibling("q")])),
        (step("q"), cell([sibling("p"), input("a")])),
        (step("r"), cell([sibling("p")])),
    ]));
    design.extend([(named("g"), int(1)), (named("a"), int(1))]);
    Family {
        name: "a ring that an input opens",
        inputs: design,
        edits: vec![
            removed("g removed", "g"),
            set("g := 0", "g", 0),
            set("a := 2", "a", 2),
        ],
        demands: vec![
            demand("[p]", &["p"]),
            demand("[q]", &["q"]),
            demand("[r]", &["r"]),
            demand("[p, q]", &["p", "q"]),
            demand("[]", &[]),
        ],
        compared: compared(&["p", "q", "r"]),
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { s1 = shape(side), s2 = shape(side) }`, side = 1; nothing reads
/// u. s1 and s2 read the same places, so one box serves both: two lookups
/// stepped in one turn, one held across the other's section, one on
/// another snapshot while the box is made, and a request ended while
/// another's lookup is joined to its run.
pub fn two_shapes_of_one_side() -> Family {
    let mut design = top(members([
        (step("s1"), shape(input("side"))),
        (step("s2"), shape(input("side"))),
    ]));
    design.extend([(named("side"), int(1))]);
    Family {
        name: "two shapes of one side",
        inputs: design,
        edits: vec![set("side := 2", "side", 2), set("u := 1", "u", 1)],
        demands: vec![
            demand("[s1]", &["s1"]),
            demand("[s2]", &["s2"]),
            demand("[s1, s2]", &["s1", "s2"]),
        ],
        compared: compared(&["s1", "s2"]),
        design: Design::Plain,
        one_computation: vec![joining(Shape::ID, vec![member("s1"), member("s2")])],
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { x = cell[a], y = cell[x, b], z = cell[c] }`, a = 1, b = 10 and
/// c = 5; nothing reads u. c is 5 or 6 and a 1 or 2, so z is never one
/// computation with x or y: x worked out again for a request of z alone
/// files a result of its own.
pub fn a_sibling_no_demand_reaches() -> Family {
    let mut design = top(members([
        (step("x"), cell([input("a")])),
        (step("y"), cell([declarer([step("x")]), input("b")])),
        (step("z"), cell([input("c")])),
    ]));
    design.extend([
        (named("a"), int(1)),
        (named("b"), int(10)),
        (named("c"), int(5)),
    ]);
    let compared = ["x", "y", "z", "v"].map(member);
    Family {
        name: "a sibling no demand reaches",
        inputs: design,
        edits: vec![
            set("a := 2", "a", 2),
            set("c := 6", "c", 6),
            set("u := 1", "u", 1),
        ],
        demands: vec![
            demand("[y]", &["y"]),
            demand("[z]", &["z"]),
            demand("[]", &[]),
        ],
        compared: [path("top", [])].into_iter().chain(compared).collect(),
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { q0 = cell[k], q = cell[q0] }`, k = 10: each reads 10 at its
/// term "0", so q0 and q are one computation, and q reads q0: twins. Asked
/// for q first on an empty store, q's body waits on q0, whose lookup
/// misses where q's run stands, and two cell bodies complete.
pub fn twins_asked_reader_first() -> Family {
    let mut design = top(members([
        (step("q0"), cell([input("k")])),
        (step("q"), cell([declarer([step("q0")])])),
    ]));
    design.extend([(named("k"), int(10))]);
    Family {
        name: "twins asked reader first",
        inputs: design,
        edits: vec![set("k := 11", "k", 11)],
        demands: vec![
            demand("[q]", &["q"]),
            demand("[q0]", &["q0"]),
            demand("[q0, q]", &["q0", "q"]),
        ],
        compared: compared(&["q0", "q"]),
        design: Design::Plain,
        one_computation: vec![cells_together(&["q0", "q"])],
        asserted: asserting(&R0_TO_R5),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { s = solve(t; c), t = solved_int(s), g { d = cell[g's tt] },
/// c = cell[g/d, k] }`, g binding tt to t, k = -1: in each trial g/d
/// reads the supposed t two steps below the root, and c holds at 0 or
/// more, so with no depth setting s tries t at 0 to 3 and t is 1. Under a
/// depth setting of 1, g/d is too deep in every trial, c is blocked and s
/// finds nothing; under 2 it is within it again. A node answered in a
/// view is checked against the settings its view reads as inputs, so an
/// edit of the setting must re-check s though no read of its own changed
/// (contract 6, 7.6). Not plain.
pub fn a_solve_whose_trials_read_a_member_past_a_depth_setting() -> Family {
    let mut g = scope("g.members");
    g.bindings.insert(String::from("tt"), sibling("t"));
    let mut design = top(members([
        (
            step("s"),
            solve(input("problem"), [sibling("t")], [sibling("c")]),
        ),
        (step("t"), solved_int(sibling("s"), 0)),
        (step("g"), g),
        (
            step("c"),
            cell([declarer([step("g"), step("d")]), input("k")]),
        ),
    ]));
    design.extend([
        (
            named("g.members"),
            members([(step("d"), cell([passed("tt", [])]))]),
        ),
        (named("problem"), ints(&[0, 1, 2, 3], 1)),
        (named("k"), int(-1)),
    ]);
    Family {
        name: "a solve whose trials read a member past a depth setting",
        inputs: design,
        edits: vec![
            set_depth("depth := 1", 1),
            set_depth("depth := 2", 2),
            set("k := -2", "k", -2),
        ],
        demands: vec![demand("[s]", &["s"]), demand("[t]", &["t"])],
        compared: compared(&["s", "t", "c"]),
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { s1 = solve(u1; c1), u1 = solved_int(s1), c1 = cell[u2, u1, k1],
/// s2 = solve(u2; c2), u2 = solved_int(s2), c2 = cell[u2, k2, g, u1] }`,
/// each solve over 0 to 3, k1 = -3 and k2 = -2, g absent. c2 stops at g,
/// so s2 tries u2 alone and u2 is 2; s1's trials read u2 outside their
/// view, from s2's answer in the snapshot, and u1 is 1. While g is present
/// c2 reads u1 too, so each solve's trials read the other's unknown: the
/// two solves are a ring of waits that holds the lookups of trials, which
/// answers "cycle", and each unknown is blocked by its solve. Not plain.
pub fn two_solves_on_a_ring_while_g_is_present() -> Family {
    let mut design = top(members([
        (
            step("s1"),
            solve(input("problem"), [sibling("u1")], [sibling("c1")]),
        ),
        (step("u1"), solved_int(sibling("s1"), 0)),
        (
            step("c1"),
            cell([sibling("u2"), sibling("u1"), input("k1")]),
        ),
        (
            step("s2"),
            solve(input("problem"), [sibling("u2")], [sibling("c2")]),
        ),
        (step("u2"), solved_int(sibling("s2"), 0)),
        (
            step("c2"),
            cell([sibling("u2"), input("k2"), input("g"), sibling("u1")]),
        ),
    ]));
    design.extend([
        (named("problem"), ints(&[0, 1, 2, 3], 1)),
        (named("k1"), int(-3)),
        (named("k2"), int(-2)),
    ]);
    Family {
        name: "two solves on a ring while g is present",
        inputs: design,
        edits: vec![
            set("g := 0", "g", 0),
            removed("g removed", "g"),
            set("k2 := -1", "k2", -1),
        ],
        demands: vec![
            demand("[u1]", &["u1"]),
            demand("[u2]", &["u2"]),
            demand("[u1, u2]", &["u1", "u2"]),
        ],
        compared: compared(&["s1", "u1", "c1", "s2", "u2", "c2"]),
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { s = solve(t; c), t = solved_int(s), g = cell[a] / ten,
/// c = cell[t, g, k] }`, a = 1, ten = 10 and k = -1: g is 0, s tries t at
/// 0 to 3 against c, which holds at 0 or more, so t is 1. a := 2 works g
/// out again to 0, so every member s's trials read answers as before and
/// no solve body runs; k := -2 changes c, and s runs once, to t = 2. Not
/// plain.
pub fn a_solve_beside_a_cell_an_edit_leaves_as_it_was() -> Family {
    let mut design = top(members([
        (
            step("s"),
            solve(input("problem"), [sibling("t")], [sibling("c")]),
        ),
        (step("t"), solved_int(sibling("s"), 0)),
        (step("g"), divided(cell([input("a")]), input("ten"))),
        (step("c"), cell([sibling("t"), sibling("g"), input("k")])),
    ]));
    design.extend([
        (named("problem"), ints(&[0, 1, 2, 3], 1)),
        (named("a"), int(1)),
        (named("ten"), int(10)),
        (named("k"), int(-1)),
    ]);
    let (a_is_2, k_is_minus_2, u_is_1) = (EditId(0), EditId(1), EditId(2));
    Family {
        name: "a solve beside a cell an edit leaves as it was",
        inputs: design,
        edits: vec![
            set("a := 2", "a", 2),
            set("k := -2", "k", -2),
            set("u := 1", "u", 1),
        ],
        demands: vec![demand("[s]", &["s"]), demand("[t]", &["t"])],
        compared: compared(&["s", "t", "g", "c"]),
        design: Design::NotPlain,
        one_computation: vec![together(Solved::<i64>::ID, vec![member("t")])],
        asserted: asserting(&[Rule::R1, Rule::R2, Rule::R3, Rule::R5, Rule::R7]),
        solve_runs: BTreeMap::from([(a_is_2, 0), (k_is_minus_2, 1), (u_is_1, 0)]),
    }
}

/// The path `below` the instance `instance` of "top".
fn in_instance(instance: &str, below: &[&str]) -> ModelPath {
    let steps = below.iter().map(|name| step(name));
    path("top", [step(instance)].into_iter().chain(steps))
}

/// The paths `below` each of the instances i0 and i1, one computation
/// reading the same places, of `kind`.
fn in_both_instances(kind: KindId, below: &[&str]) -> OneComputation {
    let both = ["i0", "i1"].map(|instance| in_instance(instance, below));
    joining(kind, both.into())
}

/// `top { i0 = scope(inst), i1 = scope(inst) }`, each instance holding
/// `s = solve(t; c0), t = solved_int(s), c0 = cell[t, off]`, off = -1: s
/// tries t at 0 to 4 against c0, so t is 1, and off := -4 makes it 4. The
/// instances read the same places at each depth, so each node of one is
/// one computation with its namesake in the other: where off := -4 leaves
/// no record of the solve's that applies, the second lookup joins the
/// first's run. Nothing reads u. Not plain.
pub fn two_instances_of_one_solve() -> Family {
    let mut design = top(members([
        (step("i0"), scope("inst")),
        (step("i1"), scope("inst")),
    ]));
    let instance = members([
        (
            step("s"),
            solve(input("problem"), [sibling("t")], [sibling("c0")]),
        ),
        (step("t"), solved_int(sibling("s"), 0)),
        (step("c0"), cell([sibling("t"), input("off")])),
    ]);
    design.extend([
        (named("inst"), instance),
        (named("problem"), ints(&[0, 1, 2, 3, 4], 1)),
        (named("off"), int(-1)),
    ]);
    let in_each = ["i0", "i1"].map(|instance| {
        let below: [&[&str]; 4] = [&[], &["s"], &["t"], &["c0"]];
        below.map(|below| in_instance(instance, below))
    });
    let mut compared = vec![path("top", [])];
    compared.extend(in_each.into_iter().flatten());
    compared.push(member("z"));
    let t_of = |instance| in_instance(instance, &["t"]);
    Family {
        name: "two instances of one solve",
        inputs: design,
        edits: vec![set("off := -4", "off", -4), set("u := 1", "u", 1)],
        demands: vec![
            Demand {
                label: "[i0/t]",
                paths: vec![t_of("i0")],
            },
            Demand {
                label: "[i1/t]",
                paths: vec![t_of("i1")],
            },
            Demand {
                label: "[i0/t, i1/t]",
                paths: vec![t_of("i0"), t_of("i1")],
            },
        ],
        compared,
        design: Design::NotPlain,
        one_computation: vec![
            in_both_instances(Scope::ID, &[]),
            in_both_instances(Solve::ID, &["s"]),
            in_both_instances(Solved::<i64>::ID, &["t"]),
            in_both_instances(Cell::ID, &["c0"]),
        ],
        asserted: asserting(&[Rule::R1, Rule::R2, Rule::R3, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

/// `top { w = solved_int(s), s = solve(w; c), c = cell[w, m],
/// m = measure(b), b = shape(side) }`, side = 2, as
/// `joining.rs::a_trial_that_makes_a_box`: s tries w at 2 alone against
/// c = w + m, where m is b's volume, 8. Neither m nor b reads w, so the
/// box s's trial makes is the snapshot's, and a lookup of b in the
/// snapshot joins the run under the trial. Not plain.
pub fn a_trial_that_makes_a_box() -> Family {
    let mut design = top(members([
        (step("w"), solved_int(sibling("s"), 0)),
        (
            step("s"),
            solve(input("problem"), [sibling("w")], [sibling("c")]),
        ),
        (step("c"), cell([sibling("w"), sibling("m")])),
        (step("m"), measure(sibling("b"))),
        (step("b"), shape(input("side"))),
    ]));
    design.extend([(named("problem"), ints(&[2], 1)), (named("side"), int(2))]);
    Family {
        name: "a trial that makes a box",
        inputs: design,
        edits: Vec::new(),
        demands: vec![demand("[w]", &["w"]), demand("[b]", &["b"])],
        compared: compared(&["w", "s", "c", "m", "b"]),
        design: Design::NotPlain,
        one_computation: Vec::new(),
        asserted: asserting(&[Rule::R1, Rule::R2, Rule::R3, Rule::R5]),
        solve_runs: BTreeMap::new(),
    }
}

mod tests {
    use reify_eval_core::Failure;

    use super::{
        a_call_declaring_its_child, a_ring_that_an_input_opens, a_sibling_no_demand_reaches,
        a_solve_beside_a_cell_an_edit_leaves_as_it_was, a_solve_its_solved_part_and_a_probe,
        a_trial_that_makes_a_box, child_of, in_instance, member, twins_asked_reader_first,
        two_instances_of_one_solve, two_shapes_of_one_side,
    };
    use crate::probe::{Log, Saw};
    use crate::sequences::design::Inputs;
    use crate::sequences::seen::Seen;
    use crate::snapshot_function::family::Family;
    use crate::snapshot_function::meaning::Meaning;
    use crate::toy;

    /// `family`'s initial inputs edited by each edit under `labels`, in
    /// order.
    fn edited_by(family: &Family, labels: &[&str]) -> Inputs {
        let mut inputs = family.inputs.clone();
        for label in labels {
            inputs = family.edited(&inputs, family.edit_labelled(label));
        }
        inputs
    }

    #[test]
    fn the_call_answers_alike_on_or_off_and_its_child_is_what_it_is_given() {
        let family = a_call_declaring_its_child();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            let m = meaning.answer(&inputs, &member("m"));
            (m, meaning.answer(&inputs, &child_of("m")))
        };
        assert_eq!(answers(&[]), (Seen::Int(1), Seen::Int(0)));
        assert_eq!(answers(&["on := false"]), (Seen::Int(1), Seen::Absent));
        assert_eq!(answers(&["i := 2"]), (Seen::Int(3), Seen::Int(1)));
        let off = ["i := 2", "on := false"];
        assert_eq!(answers(&off), (Seen::Int(2), Seen::Absent));
    }

    #[test]
    fn the_solve_s_candidate_follows_k_and_the_probe_logs_one_read_that_depended_and_one_that_did_not()
     {
        let family = a_solve_its_solved_part_and_a_probe();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            let [s, t, probe] =
                ["s", "t", "probe"].map(|name| meaning.answer(&inputs, &member(name)));
            (s, t, probe)
        };
        let solved = |t| Seen::Solution(vec![toy::Part::Int(t)]);
        let log = |pv, w| Seen::Log(Log(vec![vec![Saw::int(pv, true), Saw::int(w, false)]]));
        let initial = (solved(1), Seen::Int(1), log(6, -1));
        assert_eq!(answers(&[]), initial);
        assert_eq!(answers(&["u := 1"]), initial);
        let k_is_2 = (solved(2), Seen::Int(2), log(5, -2));
        assert_eq!(answers(&["k := -2"]), k_is_2);
    }

    #[test]
    fn p_and_q_are_a_ring_while_g_is_present_and_r_is_blocked_by_it() {
        let family = a_ring_that_an_input_opens();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            ["p", "q", "r"].map(|name| meaning.answer(&inputs, &member(name)))
        };
        let cycle = Seen::Failure(Failure::Cycle);
        for ring in [&[][..], &["a := 2"], &["g := 0"]] {
            let [p, q, r] = answers(ring);
            assert_eq!([&p, &q], [&cycle, &cycle]);
            let blocked = matches!(r, Seen::Failure(_)) && r != cycle;
            assert!(blocked, "{r:?}");
        }
        let open = [Seen::Int(0), Seen::Int(1), Seen::Int(0)];
        assert_eq!(answers(&["g removed"]), open);
        let open_a_2 = [Seen::Int(0), Seen::Int(2), Seen::Int(0)];
        assert_eq!(answers(&["g removed", "a := 2"]), open_a_2);
    }

    #[test]
    fn the_two_shapes_are_one_box_of_the_side() {
        let family = two_shapes_of_one_side();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            ["s1", "s2"].map(|name| meaning.answer(&inputs, &member(name)))
        };
        let of_volume = |volume| [Seen::Shape { volume }, Seen::Shape { volume }];
        assert_eq!(answers(&[]), of_volume(1));
        assert_eq!(answers(&["u := 1"]), of_volume(1));
        assert_eq!(answers(&["side := 2"]), of_volume(8));
    }

    #[test]
    fn the_sibling_never_answers_what_x_or_y_does() {
        let family = a_sibling_no_demand_reaches();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            ["x", "y", "z"].map(|name| meaning.answer(&inputs, &member(name)))
        };
        let int = |values: [i64; 3]| values.map(Seen::Int);
        assert_eq!(answers(&[]), int([1, 11, 5]));
        assert_eq!(answers(&["a := 2"]), int([2, 12, 5]));
        assert_eq!(answers(&["c := 6"]), int([1, 11, 6]));
        assert_eq!(answers(&["a := 2", "c := 6", "u := 1"]), int([2, 12, 6]));
    }

    #[test]
    fn the_twins_answer_k() {
        let family = twins_asked_reader_first();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            ["q0", "q"].map(|name| meaning.answer(&inputs, &member(name)))
        };
        assert_eq!(answers(&[]), [Seen::Int(10), Seen::Int(10)]);
        assert_eq!(answers(&["k := 11"]), [Seen::Int(11), Seen::Int(11)]);
    }

    #[test]
    fn the_cell_beside_the_solve_answers_alike_for_a_of_1_or_2_and_k_moves_the_candidate() {
        let family = a_solve_beside_a_cell_an_edit_leaves_as_it_was();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            ["s", "t", "g", "c"].map(|name| meaning.answer(&inputs, &member(name)))
        };
        let solved = |t| {
            let s = Seen::Solution(vec![toy::Part::Int(t)]);
            [s, Seen::Int(t), Seen::Int(0), Seen::Int(0)]
        };
        assert_eq!(answers(&[]), solved(1));
        assert_eq!(answers(&["a := 2"]), solved(1));
        assert_eq!(answers(&["u := 1"]), solved(1));
        assert_eq!(answers(&["k := -2"]), solved(2));
    }

    #[test]
    fn each_instance_s_solve_follows_off() {
        let family = two_instances_of_one_solve();
        let mut meaning = Meaning::default();
        let mut answers = |labels: &[&str]| {
            let inputs = edited_by(&family, labels);
            let t_of = |instance| in_instance(instance, &["t"]);
            ["i0", "i1"].map(|instance| meaning.answer(&inputs, &t_of(instance)))
        };
        assert_eq!(answers(&[]), [Seen::Int(1), Seen::Int(1)]);
        assert_eq!(answers(&["u := 1"]), [Seen::Int(1), Seen::Int(1)]);
        assert_eq!(answers(&["off := -4"]), [Seen::Int(4), Seen::Int(4)]);
    }

    #[test]
    fn the_trial_s_box_is_the_snapshot_s() {
        let family = a_trial_that_makes_a_box();
        let mut meaning = Meaning::default();
        let inputs = &family.inputs;
        let [w, c, m, b] = ["w", "c", "m", "b"].map(|name| meaning.answer(inputs, &member(name)));
        let answers = [w, c, m];
        assert_eq!(answers, [Seen::Int(2), Seen::Int(10), Seen::Int(8)]);
        assert_eq!(b, Seen::Shape { volume: 8 });
    }
}

/// `top { p = slow(n), r = cell[p] }`, n = 420; nothing reads u. p reports
/// progress, publishes its estimate as a partial result and does its last
/// step in a section on the toy kernel, so a turn leaves r shown
/// intermediate, from a display run of r's body, until p is final
/// (contract 9). Its walks judge final answers as every other family's,
/// and an intermediate answer is recorded apart. A display run completes
/// or gives up without filing, and it is never a body run: the core counts
/// it apart (as Leo ruled choice 6, esc-10574-4, "Own counter
/// (Recommended)"), and the run checks take it out of the run log, which
/// it passes through (`runs::KindRuns`). So every rule from R0 to R6 is
/// asserted, as on the other families.
pub fn a_slow_node_read_by_a_cell() -> Family {
    let mut design = top(members([
        (step("p"), slow(input("n"))),
        (step("r"), cell([declarer([step("p")])])),
    ]));
    design.extend([(named("n"), int(420))]);
    Family {
        name: "a slow node read by a cell",
        inputs: design,
        edits: vec![set("n := 300", "n", 300), set("u := 1", "u", 1)],
        demands: vec![
            demand("[r]", &["r"]),
            demand("[p]", &["p"]),
            demand("[]", &[]),
        ],
        compared: compared(&["p", "r"]),
        design: Design::Plain,
        one_computation: Vec::new(),
        asserted: asserting(&R0_TO_R6),
        solve_runs: BTreeMap::new(),
    }
}
