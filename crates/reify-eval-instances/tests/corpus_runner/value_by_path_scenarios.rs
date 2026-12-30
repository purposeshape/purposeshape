//! A sub read as a value carries what it was given by path, a value or a
//! claim, for a parameter further down (docs/prds/instances-on-the-core.md
//! 5.4, introduced by #13178). So a parameter below the sub answers the same
//! read at the sub and read through its value, whichever way the value is
//! read (Leo, 2026-12-01: "a sub and a structure value must answer the
//! same"; 2026-12-08: a `let` is transparent), and two values that differ
//! only in what was given by path are unequal.
//!
//! Equality of structure values is seen through a set: `==` between two of
//! them is a compile error.

use reify_core::InstancePath;
use reify_eval_instances::{AnswerFailure, HostAnswer, InstanceFailure, Unbuilt};
use reify_eval_solve::ReferenceCandidates;
use reify_ir::{GeometryDescription, Value};

use crate::answer_check::listed_unknowns;
use crate::ordered_answers::{answers_on, assert_in_both_orders, candidates, mm};
use crate::scenario_builders::{failed, path};
use crate::solving::{solve_host, solve_kinds};

/// A leaf with a default, and one that decides for itself; each below a
/// `Mid` that reads it.
const PARTS: &str = "structure def LeafP { param t : Length = 3mm }\n\
                     structure def MidP { sub leaf : LeafP  pub let twice = self.leaf.t * 2 }\n\
                     structure def Leaf { param t : Length = auto  constraint t >= 3mm  \
                     constraint t <= 9mm  pub let mass = t * 2 }\n\
                     structure def Mid { sub leaf : Leaf }\n";

/// What the reference tries for each unknown.
const TRIED: &[f64] = &[2.0, 3.0, 5.0, 6.0, 8.0, 9.0, 10.0];

/// The reference's candidates, in millimetres.
fn trying(lists: &[(&str, &[f64])]) -> ReferenceCandidates {
    let lists: Vec<(&str, Vec<Value>)> = lists
        .iter()
        .map(|(at, tried)| (*at, tried.iter().copied().map(mm).collect()))
        .collect();
    let lists: Vec<(&str, &[Value])> = lists
        .iter()
        .map(|(at, tried)| (*at, tried.as_slice()))
        .collect();
    candidates(&lists)
}

/// Asserts that `written`, over [`PARTS`] and rooted at `Top`, answers
/// `expected`, with the reference trying [`TRIED`] at each of `unknowns`,
/// each path asked in order and in reverse on a fresh host.
fn assert_answers(written: &str, unknowns: &[&str], expected: &[(&str, HostAnswer)]) {
    let lists: Vec<(&str, &[f64])> = unknowns.iter().map(|at| (*at, TRIED)).collect();
    assert_answers_trying(written, &lists, expected);
}

/// As [`assert_answers`], trying `lists`.
fn assert_answers_trying(written: &str, lists: &[(&str, &[f64])], expected: &[(&str, HostAnswer)]) {
    // Shown with a failure, whose message names only the path asked.
    println!("{written}");
    assert_in_both_orders(
        &format!("{PARTS}{written}\n"),
        "Top",
        &solve_kinds(),
        Some(&trying(lists)),
        expected,
    );
}

/// What `written`, as [`assert_answers`] reads it, answers at each of
/// `paths`, alike asked in order and in reverse on a fresh host.
fn answered(written: &str, unknowns: &[&str], paths: &[&str]) -> Vec<HostAnswer> {
    let source = format!("{PARTS}{written}\n");
    let lists: Vec<(&str, &[f64])> = unknowns.iter().map(|at| (*at, TRIED)).collect();
    let tried = trying(&lists);
    let ask = |paths: &[&str]| {
        let host = solve_host();
        answers_on(host, &source, "Top", &solve_kinds(), Some(&tried), paths)
    };
    let in_order = ask(paths);
    let reversed: Vec<&str> = paths.iter().rev().copied().collect();
    let mut backward = ask(&reversed);
    backward.reverse();
    assert_eq!(in_order, backward, "{paths:?} in order and in reverse");
    in_order
}

/// The value `written` answers at each of `paths` ([`answered`]).
fn values(written: &str, unknowns: &[&str], paths: &[&str]) -> Vec<Value> {
    answered(written, unknowns, paths)
        .into_iter()
        .zip(paths)
        .map(|(answer, at)| match answer {
            HostAnswer::Value(value) => value,
            other => panic!("`{at}` answers a value, not {other:?}"),
        })
        .collect()
}

/// The unknowns the problem of the instance at `at` lists ([`answered`]).
fn unknowns_at(written: &str, unknowns: &[&str], at: &str) -> Vec<InstancePath> {
    let answers = answered(written, unknowns, &[&format!("{at}/problem")]);
    let [HostAnswer::Problem(problem)] = answers.as_slice() else {
        panic!("`{at}/problem` answers a problem, not {answers:?}");
    };
    listed_unknowns(&path(at), problem)
}

fn millimetres(value: f64) -> HostAnswer {
    HostAnswer::Value(mm(value))
}

fn undefined() -> HostAnswer {
    HostAnswer::Value(Value::Undef)
}

fn count(n: i64) -> HostAnswer {
    HostAnswer::Value(Value::Int(n))
}

/// `Top`, its sub `m` written `sub`, reading `leaf.t` of it directly and
/// through a `let` that names it, with `more` beside.
fn top(sub: &str, more: &str) -> String {
    format!(
        "structure def Top {{ {more}  sub m : {sub}  let v = self.m  let direct = self.m.leaf.t  \
         let through = v.leaf.t }}"
    )
}

/// The task's two models: a value given by path, and a claim, decided by
/// the part that wrote it.
#[test]
fn a_value_and_a_claim_by_path_read_the_same_through_a_let() {
    assert_answers(
        &top("MidP { leaf.t = 5mm }", ""),
        &[],
        &[
            ("Top.direct", millimetres(5.0)),
            ("Top.through", millimetres(5.0)),
        ],
    );
    let claimed = top("Mid { leaf.t = auto }", "minimize self.m.leaf.mass");
    assert_answers(
        &claimed,
        &["Top/auto[m.leaf.t]"],
        &[
            ("Top.direct", millimetres(3.0)),
            ("Top.through", millimetres(3.0)),
        ],
    );
    assert_eq!(
        unknowns_at(&claimed, &["Top/auto[m.leaf.t]"], "Top.v/open.leaf"),
        vec![],
        "the leaf below the value decides nothing"
    );
}

/// Two subs of one definition, one given 5 mm by path, the other `other`,
/// and how many members the set of the two has.
fn pair(other: &str) -> String {
    format!(
        "structure def Top {{ sub m : MidP {{ leaf.t = 5mm }}  sub n : MidP {{ leaf.t = {other} \
         }}  let count = set{{self.m, self.n}}.count }}"
    )
}

#[test]
fn values_that_differ_only_in_what_was_given_by_path_are_unequal() {
    assert_answers(&pair("4mm"), &[], &[("Top.count", count(2))]);
    assert_answers(&pair("5mm"), &[], &[("Top.count", count(1))]);
    let paths = ["Top.m/as-value", "Top.n/as-value"];
    let [m, n] = &values(&pair("4mm"), &[], &paths)[..] else {
        panic!("one value per path");
    };
    assert_ne!(m, n);
    assert_ne!(m.content_hash(), n.content_hash());
    let [m, n] = &values(&pair("5mm"), &[], &paths)[..] else {
        panic!("one value per path");
    };
    assert_eq!(m, n);
    assert_eq!(m.content_hash(), n.content_hash());
}

#[test]
fn a_member_list_reads_a_sub_with_what_it_was_given_by_path() {
    assert_answers(
        "structure def Top { sub m : MidP { leaf.t = 5mm }  let c = self.children[0].twice  let m0 \
         = self.members[0].twice  let d = self.descendants[0].twice }",
        &[],
        &[
            ("Top.c", millimetres(10.0)),
            ("Top.m0", millimetres(10.0)),
            ("Top.d", millimetres(10.0)),
        ],
    );
}

#[test]
fn an_argument_of_another_part_carries_what_the_sub_was_given_by_path() {
    assert_answers(
        "structure def Box { param p : MidP  pub let t = self.p.leaf.t  pub let w = self.p.twice }\n\
         structure def Top { sub m : MidP { leaf.t = 5mm }  sub b : Box { p = self.m }  sub c = \
         Box(p: self.m) }",
        &[],
        &[
            ("Top.b.t", millimetres(5.0)),
            ("Top.b.w", millimetres(10.0)),
            ("Top.c.t", millimetres(5.0)),
            ("Top.c.w", millimetres(10.0)),
        ],
    );
}

#[test]
fn a_keyed_entry_read_as_a_value_carries_what_it_was_given_by_path() {
    let keyed = "structure def Top { sub ks : Keyed<MidP> { \"a\" => { leaf.t = 5mm }  \"b\" => { \
                 leaf.t = 4mm } }  let a = self.members[0].twice  let b = self.members[1].twice }";
    assert_answers(
        keyed,
        &[],
        &[("Top.a", millimetres(10.0)), ("Top.b", millimetres(8.0))],
    );
    let paths = [
        "Top.ks/as-value",
        "Top.ks[\"a\"]/as-value",
        "Top.ks[\"b\"]/as-value",
    ];
    let [all, a, b] = &values(keyed, &[], &paths)[..] else {
        panic!("one value per path");
    };
    assert_ne!(a, b);
    assert_eq!(*all, Value::List(vec![a.clone(), b.clone()]));
}

/// A path two subs long, over what the part in between writes for the same
/// parameter, a value or its own claim: the outermost argument holds in the
/// value too, and the value's own problem lists no claim it replaces.
#[test]
fn a_path_two_subs_long_holds_through_a_value_over_what_the_part_between_writes() {
    for (leaf, inner) in [("LeafP", "1mm"), ("Leaf", "auto")] {
        let written = format!(
            "structure def Between {{ sub leaf : {leaf} }}\n\
             structure def Out {{ sub mid : Between {{ leaf.t = {inner} }} }}\n\
             structure def Top {{ sub o : Out {{ mid.leaf.t = 5mm }}  let v = self.o  let direct = \
             self.o.mid.leaf.t  let through = v.mid.leaf.t }}"
        );
        assert_answers(
            &written,
            &[],
            &[
                ("Top.direct", millimetres(5.0)),
                ("Top.through", millimetres(5.0)),
            ],
        );
        assert_eq!(unknowns_at(&written, &[], "Top.v/open"), vec![], "{inner}");
        for paths in [
            ["Top.o/as-value", "Top.v/open/as-value"],
            ["Top.o.mid/as-value", "Top.v/open.mid/as-value"],
        ] {
            let read = values(&written, &[], &paths);
            assert_eq!(read[0], read[1], "{paths:?}");
        }
    }
}

/// A constraint on a claimed parameter read through the value counts for the
/// claim, and is judged on the value the trial gives it.
#[test]
fn a_constraint_through_a_value_bears_on_the_claim_it_reads() {
    assert_answers(
        &top(
            "Mid { leaf.t = auto }",
            "constraint v.leaf.t >= 5mm  minimize self.m.leaf.mass",
        ),
        &["Top/auto[m.leaf.t]"],
        &[
            ("Top.direct", millimetres(5.0)),
            ("Top.through", millimetres(5.0)),
        ],
    );
    assert_answers(
        "structure def Out { param x : Length = 4mm  sub mid : Mid { leaf.t = self.x } }\n\
         structure def Top { sub o : Out { mid.leaf.t = auto }  let v = self.o  constraint \
         v.mid.leaf.t >= 5mm  minimize self.o.mid.leaf.mass  let direct = self.o.mid.leaf.t  let \
         through = v.mid.leaf.t }",
        &["Top/auto[o.mid.leaf.t]"],
        &[
            ("Top.direct", millimetres(5.0)),
            ("Top.through", millimetres(5.0)),
        ],
    );
}

/// What an argument the path replaces reads decides nothing in the instance
/// opened from the value either (#13149's rule): the leaf's constraint,
/// which 8 mm breaks, turns down no value of `c.s`.
#[test]
fn what_a_replaced_argument_reads_decides_nothing_in_the_opened_instance() {
    const TRIED: &[f64] = &[4.0, 7.0];
    assert_answers_trying(
        "structure def LeafB { param t : Length = 1mm  constraint t <= 5mm }\n\
         structure def Own { param s : Length = 1mm }\n\
         structure def MidB { sub c : Own { s = auto }  constraint self.c.s >= 6mm  sub leaf : \
         LeafB { t = self.c.s } }\n\
         structure def Top { sub m : MidB { leaf.t = 8mm }  let v = self.m  let s = self.m.c.s  \
         let vs = v.c.s  let t = self.m.leaf.t  let vt = v.leaf.t }",
        &[("Top.m/auto[c.s]", TRIED), ("Top.v/open/auto[c.s]", TRIED)],
        &[
            ("Top.s", millimetres(7.0)),
            ("Top.vs", millimetres(7.0)),
            ("Top.t", millimetres(8.0)),
            ("Top.vt", millimetres(8.0)),
        ],
    );
}

/// An argument with no value gives the value none, never the leaf's own
/// default.
#[test]
fn an_argument_by_path_with_no_value_is_undefined_through_the_value() {
    for (given, more) in [("self.u", "param u : Length"), ("undef", "")] {
        assert_answers(
            &top(&format!("MidP {{ leaf.t = {given} }}"), more),
            &[],
            &[("Top.direct", undefined()), ("Top.through", undefined())],
        );
    }
}

/// A shape and a structure value given by path are carried as a length is.
#[test]
fn a_shape_and_a_structure_value_by_path_read_the_same_through_a_let() {
    let shape = "structure def LeafB { param b : Solid = box(1mm, 1mm, 1mm) }\n\
                 structure def MidB { sub leaf : LeafB }\n\
                 structure def Top { sub m : MidB { leaf.b = box(5mm, 5mm, 5mm) }  let v = \
                 self.m  let direct = self.m.leaf.b  let through = v.leaf.b }";
    let read = values(shape, &[], &["Top.direct", "Top.through"]);
    let given = GeometryDescription::operation("box", vec![mm(5.0), mm(5.0), mm(5.0)])
        .expect("`box` of three lengths is a description");
    assert_eq!(
        read,
        [Value::Geometry(given.clone()), Value::Geometry(given)]
    );
    assert_answers(
        "structure def Tool { param r : Length = 1mm }\n\
         structure def LeafT { param k : Tool = Tool() }\n\
         structure def MidT { sub leaf : LeafT }\n\
         structure def Top { sub m : MidT { leaf.k = Tool(r: 5mm) }  let v = self.m  let direct = \
         self.m.leaf.k.r  let through = v.leaf.k.r }",
        &[],
        &[
            ("Top.direct", millimetres(5.0)),
            ("Top.through", millimetres(5.0)),
        ],
    );
}

/// A shape given by path to a leaf written with `at` is placed by that `at`
/// at the sub and through the value alike. What the leaf's parameter holds
/// is asked for, not written here: until #13204 lands, a shape given by path
/// is not re-expressed by the inverse of that `at`, as one given by name is
/// (Q22, docs/prds/geometry-on-the-core.md 5.5).
#[test]
fn a_shape_by_path_to_a_placed_leaf_is_placed_the_same_through_a_let() {
    let written = "structure def LeafB { param b : Solid = box(1mm, 1mm, 1mm) }\n\
                   structure def MidPl { \
                   sub leaf : LeafB at transform3(orient_identity(), vec3(10mm, 0mm, 0mm)) }\n\
                   structure def Top { sub m : MidPl { leaf.b = box(5mm, 5mm, 5mm) }  \
                   let v = self.m  let direct = self.m.leaf.b  let through = v.leaf.b }";
    let paths = [
        "Top.direct",
        "Top.through",
        "Top.v/open/at[leaf]",
        "Top.v/open.leaf.b",
    ];
    let [direct, through, at, Value::Geometry(leaf_b)] = &values(written, &[], &paths)[..] else {
        panic!("one value per path, the leaf's own a shape");
    };
    assert_eq!(through, direct);
    let placed = GeometryDescription::placed(at.clone(), leaf_b.clone());
    assert_eq!(
        *through,
        Value::Geometry(placed.expect("a placement is a transform"))
    );
}

/// `Top`, whose `g` is `g`, its sub `m` a `MidP` given `given`, `n` one given
/// nothing, and how many members the set of the two has.
fn beside_one_given_nothing(g: &str, given: &str) -> String {
    top(
        &format!("MidP {{ {given} }}"),
        &format!("param g : Bool{g}  sub n : MidP  let count = set{{self.m, self.n}}.count"),
    )
}

/// An argument under a false guard, a value or a claim, gives nothing, so
/// the value carries nothing for it, as the value of a sub given nothing
/// does, though the parameter answers its own default.
#[test]
fn an_argument_under_a_false_guard_gives_the_value_nothing() {
    for given in ["5mm", "auto"] {
        assert_answers(
            &beside_one_given_nothing(" = false", &format!("leaf.t = {given} where self.g")),
            &[],
            &[
                ("Top.direct", millimetres(3.0)),
                ("Top.through", millimetres(3.0)),
                ("Top.count", count(1)),
            ],
        );
    }
}

/// Under a false guard nothing is given, so what the parameter answers for
/// itself is no part of the value: a default that fails there, one the leaf
/// decides for itself or a cycle, does not keep the value from its other
/// readers.
#[test]
fn a_default_that_fails_under_a_false_guard_does_not_block_the_value() {
    for (leaf, given) in [("Leaf", "5mm"), ("Leaf", "auto"), ("LeafR", "5mm")] {
        let written = format!(
            "structure def LeafR {{ param t : Length = self.w  param w : Length = self.t }}\n\
             structure def MidQ {{ param k : Length = 7mm  sub leaf : {leaf} }}\n\
             structure def Box {{ param p : MidQ  pub let kk = self.p.k }}\n{}",
            top(
                &format!("MidQ {{ leaf.t = {given} where self.g }}"),
                "param g : Bool = false  sub n : MidQ  let k = v.k  let listed = \
                 self.children.count  sub b : Box { p = self.m }  let count = set{self.m, \
                 self.n}.count",
            )
        );
        assert_answers(
            &written,
            &[],
            &[
                ("Top.k", millimetres(7.0)),
                ("Top.listed", count(3)),
                ("Top.b.kk", millimetres(7.0)),
                ("Top.count", count(1)),
            ],
        );
        let read = values(&written, &[], &["Top.m/as-value", "Top.n/as-value"]);
        assert_eq!(read[0], read[1], "{leaf} given {given}");
    }
}

/// Under a false guard nothing is given, so what the parameter answers for
/// itself is no part of the value: over what the part between writes the
/// parameter is not built (#10885), and the value answers what that part
/// writes. Under a guard that holds the parameter is given, so the value is
/// blocked and never answers the part between.
#[test]
fn over_what_the_part_between_writes_a_false_guard_leaves_the_value_that() {
    let blocked = || failed(AnswerFailure::Blocked);
    for (g, through, members) in [
        ("false", millimetres(2.0), count(1)),
        ("true", blocked(), blocked()),
    ] {
        let written = top(
            "MidI { leaf.t = 5mm where self.g }",
            &format!("param g : Bool = {g}  sub n : MidI  let count = set{{self.m, self.n}}.count"),
        );
        assert_answers(
            &format!("structure def MidI {{ sub leaf : LeafP {{ t = 2mm }} }}\n{written}"),
            &[],
            &[("Top.through", through), ("Top.count", members)],
        );
    }
}

/// The same with the argument written two subs out, over one the part
/// between writes by path. The false guard gives `o` nothing, so its value
/// is answered. `mid` is still given that part's 1 mm, beside an argument
/// under a guard, so the parameter is not built (#10885) and the value of
/// `mid` is blocked: it never answers without the 1 mm.
#[test]
fn a_false_guard_leaves_blocked_the_value_of_a_part_between_that_is_given_something() {
    let blocked = || failed(AnswerFailure::Blocked);
    let not_built = failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
        Unbuilt::SeveralGuardedArguments,
    )));
    let written = "structure def Out { param k : Length = 7mm  sub mid : MidP { leaf.t = 1mm } }\n\
                   structure def Top { param g : Bool = false  sub o : Out { mid.leaf.t = 5mm \
                   where self.g }  sub q : Out  let v = self.o  let k = v.k  let through = \
                   v.mid.leaf.t  let count = set{self.o, self.q}.count  let listed = \
                   self.o.children.count }";
    assert_answers(
        written,
        &[],
        &[
            ("Top.k", millimetres(7.0)),
            ("Top.through", millimetres(1.0)),
            ("Top.count", count(1)),
            ("Top.o.mid.leaf.t", not_built),
            ("Top.o.mid/as-value", blocked()),
            ("Top.listed", blocked()),
        ],
    );
    let read = values(written, &[], &["Top.o/as-value", "Top.q/as-value"]);
    assert_eq!(read[0], read[1]);
}

#[test]
fn an_argument_under_a_guard_that_holds_is_carried_and_under_an_undefined_one_undefined() {
    let given = "leaf.t = 5mm where self.g";
    assert_answers(
        &beside_one_given_nothing(" = true", given),
        &[],
        &[
            ("Top.direct", millimetres(5.0)),
            ("Top.through", millimetres(5.0)),
            ("Top.count", count(2)),
        ],
    );
    assert_answers(
        &beside_one_given_nothing("", given),
        &[],
        &[("Top.direct", undefined()), ("Top.through", undefined())],
    );
}

/// A line under a guard, written two subs further out than the leaf: its
/// guard is a cell of `o`, the instance its braces are written on, above
/// `mid`, whose value is read.
#[test]
fn a_guarded_line_from_further_out_gives_the_value_what_it_gives_the_sub() {
    for (g, leaf, members) in [("true", 5.0, 2), ("false", 3.0, 1)] {
        assert_answers(
            &format!(
                "structure def Out {{ sub mid : MidP }}\n\
                 structure def Top {{ param g : Bool = {g}  sub o : Out {{ mid.leaf.t = 5mm where \
                 self.g }}  sub n : MidP  let v = self.o.mid  let twice = self.o.children[0].twice \
                 let count = set{{self.o.mid, self.n}}.count }}"
            ),
            &[],
            &[
                ("Top.o.mid.leaf.t", millimetres(leaf)),
                ("Top.v/open.leaf.t", millimetres(leaf)),
                ("Top.twice", millimetres(leaf * 2.0)),
                ("Top.count", count(members)),
            ],
        );
    }
}

/// Through a sub that is absent, a path reaches nothing, so the value is
/// that of the same part given nothing.
#[test]
fn an_argument_through_an_absent_sub_gives_the_value_nothing() {
    let written = "structure def MidG { param on : Bool = true  sub leaf : LeafP where on }\n\
                   structure def Top { sub m : MidG { on = false  leaf.t = 5mm }  sub n : MidG { \
                   on = false }  let v = self.m  let count = set{self.m, self.n}.count }";
    assert_answers(
        written,
        &[],
        &[
            ("Top.m.leaf.t", HostAnswer::Absent),
            ("Top.v/open.leaf.t", HostAnswer::Absent),
            ("Top.count", count(1)),
        ],
    );
}

/// Over an argument written further in under a guard the parameter is not
/// built (#10885), so the value is blocked: it never answers the argument
/// further in, which does not hold.
#[test]
fn over_a_guarded_argument_further_in_the_value_is_blocked() {
    let written = top("MidI { leaf.t = 5mm }", "");
    assert_answers(
        &format!(
            "structure def MidI {{ param on : Bool = true  sub leaf : LeafP {{ t = 2mm where \
             self.on }} }}\n{written}"
        ),
        &[],
        &[
            (
                "Top.m.leaf.t",
                failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
                    Unbuilt::SeveralGuardedArguments,
                ))),
            ),
            ("Top.m/as-value", failed(AnswerFailure::Blocked)),
            ("Top.through", failed(AnswerFailure::Blocked)),
        ],
    );
}
