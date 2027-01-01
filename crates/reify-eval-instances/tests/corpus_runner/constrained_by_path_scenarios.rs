//! What `constrained(x)` answers where a constraint reads `x` through an
//! argument written by path (`sub m : Mid { leaf.t = self.u }`): the same
//! answer the argument written by name gets (docs/prds/
//! instances-on-the-core.md, decision D3 and "The tests of state", #13150).
//!
//! `Top` gives its `u` to a leaf inside `m` and asks `constrained(self.u)`.
//! What can read `u` there is a constraint of the leaf, or one of any
//! instance on the way that reads the leaf's parameter back. Every answer is
//! asked in both orders and with no solving.

use reify_eval_instances::{AnswerFailure, HostAnswer, InstanceFailure, MemberKinds, Unbuilt};
use reify_ir::Value;

use crate::ordered_answers::{assert_in_both_orders, mm};
use crate::scenario_builders::failed;

/// A leaf whose own constraint reads its `t`, a leaf with no constraint,
/// and a definition holding the first.
const LEAVES: &str = "structure def LeafD { param t : Length = 1mm  constraint t <= 9mm }\n\
                      structure def LeafN { param t : Length = 1mm  param s : Length = 1mm }\n\
                      structure def Mid { sub leaf : LeafD }\n";

/// What `Top` asks of its own `u`.
const U: &str = "param u : Length = 2mm  pub let c = constrained(self.u)";

/// Asserts that `source`, over [`LEAVES`], answers `expected` at `root`.
fn assert_answers(source: &str, root: &str, expected: &[(&str, HostAnswer)]) {
    assert_in_both_orders(
        &format!("{LEAVES}{source}"),
        root,
        &MemberKinds::built(),
        None,
        expected,
    );
}

/// Asserts what `constrained(self.u)` answers in a `Top` whose members
/// beside `u` are `members`, with the definitions `definitions`.
fn assert_top(definitions: &str, members: &str, expected: HostAnswer) {
    // Shown with a failure, whose message names only the path asked.
    println!("{definitions}Top: {members}");
    assert_answers(
        &format!("{definitions}structure def Top {{ {U}  {members} }}\n"),
        "Top",
        &[("Top.c", expected)],
    );
}

/// [`assert_top`], of a `Top` that gives `u` by path to the leaf of a sub
/// whose definition holds `mid`.
fn assert_through(mid: &str, expected: HostAnswer) {
    assert_top(
        &format!("structure def MidN {{ {mid} }}\n"),
        "sub m : MidN { leaf.t = self.u }",
        expected,
    );
}

fn boolean(holds: bool) -> HostAnswer {
    HostAnswer::Value(Value::Bool(holds))
}

fn undefined() -> HostAnswer {
    HostAnswer::Value(Value::Undef)
}

fn blocked() -> HostAnswer {
    failed(AnswerFailure::Blocked)
}

/// The leaf's own constraint counts through the path as it does through the
/// argument written by name.
#[test]
fn a_leaf_s_constraint_counts_through_an_argument_by_path_as_by_name() {
    assert_answers(
        &format!("structure def Top {{ {U}  sub m : Mid {{ leaf.t = self.u }} }}\n"),
        "Top",
        &[
            ("Top.c", boolean(true)),
            ("Top.m.leaf.t", HostAnswer::Value(mm(2.0))),
        ],
    );
    assert_top("", "sub m : LeafD { t = self.u }", boolean(true));
}

/// A path of any length is followed, and one written in a keyed entry's
/// braces or through a sub a trait declares.
#[test]
fn a_path_of_any_length_and_from_any_braces_is_followed() {
    assert_top(
        "structure def Outer { sub mid : Mid }\n",
        "sub m : Outer { mid.leaf.t = self.u }",
        boolean(true),
    );
    assert_top(
        "",
        "sub ks : Keyed<Mid> { \"k\" => { leaf.t = self.u } }",
        boolean(true),
    );
    assert_top(
        "trait Holds { sub leaf : LeafD }\nstructure def MidT : Holds {}\n",
        "sub m : MidT { leaf.t = self.u }",
        boolean(true),
    );
}

/// No constraint of an absent instance is present, so the sub on the path
/// counts as its guard says.
#[test]
fn a_guarded_hop_counts_as_its_guard_says() {
    for (on, expected) in [
        (" = true", boolean(true)),
        (" = false", boolean(false)),
        ("", undefined()),
    ] {
        assert_top(
            &format!("structure def MidG {{ param on : Bool{on}  sub leaf : LeafD where on }}\n"),
            "sub m : MidG { leaf.t = self.u }",
            expected,
        );
    }
}

/// [`assert_top`], with a `where` block of two arms written at `ARMS` in
/// either text, one holding `counts`, whose declaration makes `u`
/// constrained, and one `other`, in both orders: true where the first is
/// taken, false where the second is, and undefined where the guard has no
/// value.
fn assert_by_arm(definitions: &str, members: &str, counts: &str, other: &str) {
    for (first, second, first_counts) in [(counts, other, true), (other, counts, false)] {
        for (on, expected) in [
            (" = true", boolean(first_counts)),
            (" = false", boolean(!first_counts)),
            ("", undefined()),
        ] {
            let block = format!("param on : Bool{on}  where on {{ {first} }} else {{ {second} }}");
            assert_top(
                &definitions.replace("ARMS", &block),
                &members.replace("ARMS", &block),
                expected,
            );
        }
    }
}

/// Of a sub declared in two arms of a `where`, what a declaration writes
/// counts where that one is chosen; and the definition of the declaration
/// chosen is the one whose constraints count, for a hop of the path.
#[test]
fn what_a_declaration_of_a_sub_writes_counts_where_that_one_is_chosen() {
    assert_by_arm(
        "",
        "ARMS",
        "sub m : Mid { leaf.t = self.u }",
        "sub m : Mid { leaf.t = 5mm }",
    );
    assert_by_arm("", "ARMS", "sub m : Mid { leaf.t = self.u }", "sub m : Mid");
    assert_by_arm(
        "structure def MidB { param a : Length = 1mm  sub leaf : LeafD }\n",
        "ARMS",
        "sub m : MidB { a = self.u  leaf.t = a }",
        "sub m : MidB { a = 5mm  leaf.t = a }",
    );
    assert_by_arm(
        "structure def MidArms { ARMS }\n",
        "sub m : MidArms { leaf.t = self.u }",
        "sub leaf : LeafD",
        "sub leaf : LeafN",
    );
}

#[test]
fn an_argument_by_path_that_does_not_read_the_member_does_not_count() {
    assert_top("", "sub m : Mid { leaf.t = 2mm }", boolean(false));
}

/// Whether an instance a unit makes counts is not built (#11501): an
/// argument by path that makes one is refused as one by name is, unless a
/// present constraint answers first.
#[test]
fn an_argument_by_path_that_makes_an_instance_is_refused() {
    let definitions = "structure def W { param p : LeafD = LeafD() }\n\
                       structure def MidW { sub w : W }\n";
    let sub = "sub m : MidW { w.p = LeafD(t: self.u) }";
    assert_top(definitions, sub, blocked());
    assert_top(
        definitions,
        &format!("constraint u >= 0mm  {sub}"),
        boolean(true),
    );
}

/// The leaf has no constraint of its own here: a constraint of the sub in
/// between that reads the leaf's parameter counts, however it reads it.
#[test]
fn a_constraint_of_the_sub_in_between_counts() {
    for mid in [
        "sub leaf : LeafN  constraint self.leaf.t <= 9mm",
        "sub leaf : LeafN  let h = self.leaf.t  constraint h <= 9mm",
        "sub leaf : LeafN  param w : Length = 1mm  constraint w >= 1mm where self.leaf.t <= 9mm",
        "sub leaf : LeafN { constraint t <= 9mm }",
    ] {
        assert_through(mid, boolean(true));
    }
    assert_through(
        "sub leaf : LeafN  param w : Length = 1mm  constraint w >= 1mm where self.leaf.t >= 9mm",
        boolean(false),
    );
    assert_through(
        "sub leaf : LeafN  constraint self.leaf.s <= 9mm",
        boolean(false),
    );
}

#[test]
fn an_instance_the_sub_in_between_makes_of_the_leaf_s_parameter_is_refused() {
    assert_through(
        "sub leaf : LeafN  let made = LeafD(t: self.leaf.t)",
        blocked(),
    );
}

/// The value is read further on from the leaf's parameter: by what another
/// sub of the sub in between is given, or by a constraint written in that
/// sub's braces, whose `self` is the sub in between.
#[test]
fn a_constraint_that_reads_the_leaf_s_parameter_through_another_sub_counts() {
    for mid in [
        "sub leaf : LeafN  sub other : LeafD { t = self.leaf.t }",
        "sub leaf : LeafN  sub other : LeafN { constraint self.leaf.t <= 9mm }",
    ] {
        assert_through(mid, boolean(true));
    }
}

/// `Top` gives `u` to the leaf and reads it back from there: in its own
/// constraint, in the braces of another of its subs, and through a value of
/// the sub, which carries what its instance was given by path (#13178). A
/// constraint on another parameter of the leaf does not count.
#[test]
fn a_constraint_of_the_writer_that_reads_the_leaf_s_parameter_back_counts() {
    let written = |reader: &str, expected| {
        assert_top(
            "structure def MidN { sub leaf : LeafN }\n",
            &format!("sub m : MidN {{ leaf.t = self.u }}  {reader}"),
            expected,
        );
    };
    for reader in [
        "constraint self.m.leaf.t <= 9mm",
        "sub other : LeafN { constraint self.m.leaf.t <= 9mm }",
        "let v = self.m  constraint v.leaf.t <= 9mm",
    ] {
        written(reader, boolean(true));
    }
    written("constraint self.m.leaf.s <= 9mm", boolean(false));
}

/// Of two unguarded arguments one body writes for one target the first
/// holds (decision D19), so the second does not count. None of several
/// holds where one is under a guard, so each counts.
#[test]
fn an_argument_by_path_another_replaces_does_not_count() {
    assert_top(
        "",
        "sub m : Mid { leaf.t = 5mm  leaf.t = self.u }",
        boolean(false),
    );
    assert_answers(
        &format!(
            "structure def Top {{ {U}  param on : Bool = true  \
             sub m : Mid {{ leaf.t = 5mm where self.on  leaf.t = self.u }} }}\n"
        ),
        "Top",
        &[
            ("Top.c", boolean(true)),
            (
                "Top.m.leaf.t",
                failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
                    Unbuilt::SeveralGuardedArguments,
                ))),
            ),
        ],
    );
}

/// A line from further out holds over `Top`'s own, so `u` is given to
/// nothing there; under a guard it replaces nothing, whether or not the
/// guard holds.
#[test]
fn a_line_from_further_out_leaves_the_argument_it_replaces_uncounted() {
    let over = |line: &str, expected| {
        assert_answers(
            &format!(
                "structure def Top {{ {U}  sub m : Mid {{ leaf.t = self.u }} }}\n\
                 structure def Root {{ param on : Bool = true  param off : Bool = false  \
                 sub top : Top {{ m.leaf.t = {line} }} }}\n"
            ),
            "Root",
            &[("Root.top.c", expected)],
        );
    };
    over("4mm", boolean(false));
    over("4mm where self.on", boolean(true));
    over("4mm where self.off", boolean(true));
}

/// A definition that gives its leaf's `t` from its own `a` by name, and
/// asks `constrained` of `a`.
const A: &str = "param a : Length = 3mm  pub let c = constrained(a)";

/// What `Mid` gives by name is replaced by a line from further out, so it
/// counts for nothing in that instance, whether the leaf's constraint or
/// `Mid`'s own would have read it, whatever the line writes and however far
/// out. A constraint that reads `a` itself counts still.
#[test]
fn an_argument_by_name_a_path_replaces_does_not_count() {
    for leaf in [
        "sub leaf : LeafD { t = self.a }",
        "sub leaf : LeafN { t = self.a }  constraint self.leaf.t <= 9mm",
    ] {
        for (top, root, asked) in [
            (
                "structure def Top { sub m : MidA { leaf.t = 4mm } }",
                "Top",
                "Top.m.c",
            ),
            (
                "structure def Top { sub m : MidA { leaf.t = auto } }",
                "Top",
                "Top.m.c",
            ),
            (
                "structure def Top { sub m : MidA }\n\
                 structure def Root { sub top : Top { m.leaf.t = 4mm } }",
                "Root",
                "Root.top.m.c",
            ),
        ] {
            for (own, expected) in [("", false), ("constraint a >= 1mm", true)] {
                println!("MidA: {leaf}  {own}\n{top}");
                assert_answers(
                    &format!("structure def MidA {{ {A}  {leaf}  {own} }}\n{top}\n"),
                    root,
                    &[(asked, boolean(expected))],
                );
            }
        }
    }
}

/// `v` is given to `m`'s `a` alone, which there reaches nothing.
#[test]
fn what_is_given_to_the_parameter_a_replaced_argument_reads_does_not_count() {
    let definitions = &format!("structure def MidA {{ {A}  sub leaf : LeafD {{ t = self.a }} }}\n");
    assert_top(
        definitions,
        "sub m : MidA { a = self.u  leaf.t = 4mm }",
        boolean(false),
    );
    assert_top(definitions, "sub m : MidA { a = self.u }", boolean(true));
}

/// Which argument is replaced is each instance's own: of two entries of one
/// definition, only the one handed the path leaves it out.
#[test]
fn an_argument_is_replaced_in_the_instance_handed_the_path_alone() {
    assert_answers(
        &format!(
            "structure def MidA {{ {A}  sub leaf : LeafD {{ t = self.a }} }}\n\
             structure def Top {{ sub ks : Keyed<MidA> {{ \"p\" => {{ leaf.t = 4mm }} \
             \"q\" => {{ a = 2mm }} }} }}\n"
        ),
        "Top",
        &[
            ("Top.ks[\"p\"].c", boolean(false)),
            ("Top.ks[\"q\"].c", boolean(true)),
        ],
    );
}

/// An instance's value carries what the instance was given by path (#13178),
/// so an instance opened from it leaves the same argument out. Where the
/// line's guard is false the value is given nothing, and in the instance the
/// line replaces nothing, so both count the argument.
#[test]
fn an_instance_and_its_value_agree_where_a_path_replaces_an_argument() {
    for (line, expected) in [("4mm", false), ("4mm where self.off", true)] {
        assert_answers(
            &format!(
                "structure def MidA {{ {A}  sub leaf : LeafD {{ t = self.a }} }}\n\
                 structure def Top {{ param off : Bool = false  sub m : MidA {{ leaf.t = {line} \
                 }}  let e = self.m  let mc = self.m.c  let ec = e.c }}\n"
            ),
            "Top",
            &[("Top.mc", boolean(expected)), ("Top.ec", boolean(expected))],
        );
    }
}

/// A sub, the value it is opened from and an instance a constructor call
/// makes of the same definition answer alike (decision D3).
#[test]
fn a_sub_its_value_and_a_made_instance_agree() {
    assert_answers(
        &format!(
            "structure def Top {{ {U}  sub m : Mid {{ leaf.t = self.u }} }}\n\
             structure def Root {{ sub top : Top  let e = self.top  let ec = e.c  \
             let mk = Top()  let mc = mk.c }}\n"
        ),
        "Root",
        &[
            ("Root.top.c", boolean(true)),
            ("Root.ec", boolean(true)),
            ("Root.mc", boolean(true)),
        ],
    );
}
