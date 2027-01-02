//! What a solve makes of a sub, or of an instance a value holds, where an
//! inner unknown that is not unique leaves undetermined whether it is there
//! (docs/prds/solve-on-the-core.md 5.3, #13325): it turns the outer unknown's
//! value down where a constraint may be inside it, at any depth and wherever
//! the source writes what brings the constraint there, and only there. What
//! its objectives make of the solve is in `braces_reads_scenarios`.

use reify_eval_instances::{DecisionAnswer, ReasonAnswer};
use reify_ir::Value;

use crate::ordered_answers::{decision_in_either_order, mm};
use crate::scenario_builders::with_an_undecided_inner;

/// Every structure stands before the functions, which the compile asks. Each
/// `X…` but `XPort` and `XRanks` may hold a constraint by a line of its own that
/// is none of its constraints, its subs and its `let`s.
const DEFINITIONS: &str = "trait Flow { param d : Length }\n\
     structure def LeafD { param t : Length = 1mm }\n\
     structure def Within { param t : Length = 1mm  constraint t <= 9mm }\n\
     pub structure def Both { param t : Length = 1mm  maximize t  sub h : Within { t = self.t } }\n\
     structure def Held { param t : Length = 1mm  constraint t <= 6mm }\n\
     structure def HolderReq { param d : Held }\n\
     structure def WHolder { sub o : HolderReq }\n\
     structure def WWHolder { sub w : WHolder }\n\
     structure def WHeld { sub o : HolderReq { d = Held(t: 1mm) } }\n\
     structure def TakesList { param ds : List<Held> }\n\
     structure def TakesGoal { param e : Length = 1mm  param d : Goal }\n\
     structure def Wrap { sub g : Goal }\n\
     structure def XConstrained { param e : Length = 1mm  port inlet : in Flow { param d : \
     Length = 2mm  constraint self.e <= 6mm } }\n\
     structure def XGuarded { param e : Length = 1mm  port inlet : in Flow { param d : Length \
     = 2mm  constraint self.e <= 6mm where self.e > 1mm } }\n\
     structure def XLet { param e : Length = 1mm  port inlet : in Flow { param d : Length = \
     2mm  let h = Held(t: self.e) } }\n\
     pub structure def XGuard { param e : Length = 1mm  where Held(t: e).t > 1mm { param y : \
     Length = 1mm }  maximize e }\n\
     pub structure def XCount { param e : Length = 1mm  sub xs : List<LeafD>  constraint \
     xs.count == (if Held(t: e).t > 1mm then 1 else 2)  maximize e }\n\
     structure def XPort { param e : Length = 1mm  port inlet : in Flow { param d : Length = \
     2mm } }\n\
     structure def XRanks { param e : Length = 1mm  maximize Held(t: e).t }\n\
     pub structure def LetTwice { param t : Length = 1mm  let l = twice(t)  maximize l }\n\
     fn mkh(v : Length) -> Held { Held(t: v) }\n\
     fn mkholder(h : Held) -> HolderReq { HolderReq(d: h) }\n\
     fn mk_goal(v : Length) -> Goal { Goal(t: v) }\n\
     fn lenof(v : Length) -> Length { let h = Held(t: v); h.t }\n\
     fn twice(v : Length) -> Length { v * 2 }\n";

/// The lengths, in millimetres, each unknown is tried at.
const TRIED: &[f64] = &[5.0, 6.0, 7.0, 8.0, 9.0];

/// What the solve of `Top`'s `u` answers, the greatest of at most 8 mm, where
/// `Mid`, whose unknown `x` is not unique, writes `mid`, and `Top` gives it
/// `given` and writes `top`.
fn decision_of_u(mid: &str, given: &str, top: &str) -> DecisionAnswer {
    let top = format!("constraint u <= 8mm  maximize u  {top}");
    let source = with_an_undecided_inner(DEFINITIONS, mid, given, &top);
    // Shown where an assertion fails: which source it is of.
    println!("{source}");
    let tried: Vec<Value> = TRIED.iter().copied().map(mm).collect();
    let lists: [(&str, &[Value]); 2] = [("Top.u", &tried), ("Top.m.x", &tried)];
    decision_in_either_order(&source, &lists, "Top.u")
}

/// `line` of `Mid` under a guard nobody can decide, beside an objective that
/// reads what `Mid` is given, so `Top`'s unknown bears on the solve of `x`.
fn guarded(line: &str) -> String {
    format!("maximize self.p where self.x > 3mm  where self.x > 6mm {{ {line} }}")
}

fn assert_turned_down(mid: &str, given: &str, top: &str) {
    match decision_of_u(mid, given, top) {
        DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits { .. }) => {}
        other => panic!("no value fits, not {other:?}, for `{mid}` given `{given}`, and `{top}`"),
    }
}

fn assert_decided(mid: &str, given: &str, top: &str) {
    match decision_of_u(mid, given, top) {
        DecisionAnswer::Decided { value, .. } => assert_eq!(value, mm(8.0), "`{mid}`, `{given}`"),
        other => panic!("decided, not {other:?}, for `{mid}` given `{given}`, and `{top}`"),
    }
}

/// A sub that may hold a constraint still turns the value down, as the
/// constraint does in the instance's own body: wherever it is written, and
/// where it reads nothing (it counts through whether it exists).
#[test]
fn a_sub_that_may_hold_a_constraint_turns_the_value_down_where_its_presence_is_undecided() {
    for line in [
        "maximize self.p  constraint self.p <= 9mm",
        "sub o : LeafD { t = self.p  maximize t  constraint t <= 9mm }",
        "sub o : LeafD { maximize self.p  constraint 1mm <= 2mm }",
        "sub o : Both { t = self.p }",
        "sub o : Keyed<LeafD> { \"a\" => { maximize self.p }  \"b\" => { constraint t <= 9mm } }",
    ] {
        assert_turned_down(
            &format!("where self.x > 6mm {{ {line} }}"),
            "p = self.u",
            "",
        );
    }
    assert_turned_down(
        "maximize self.p where self.x > 3mm",
        "p = self.u",
        "sub o : List<Within>  constraint o.count == (if self.m.x > 6mm then 1 else 2)",
    );
}

// Reproduces review:13325:233ef7ee6783 (spec 1 "Counts", 2.1).
/// An instance made beside the one a value is, by an argument of its call, by
/// a function of lengths an argument calls, or by a `let` of a sub's braces, is
/// listed nowhere, and its constraint turns the value down all the same.
#[test]
fn a_constraint_of_an_instance_made_beside_the_one_a_value_is_turns_the_value_down() {
    for line in [
        "let o = HolderReq(d: mkh(self.p))",
        "let o = mkholder(mkh(self.p))",
        "let o = Goal(t: lenof(self.p))",
        "sub o : Goal { t = self.p  let h = Held(t: t) }",
    ] {
        assert_turned_down(&guarded(line), "p = self.u", "");
    }
}

/// A call of a function that makes no other instance hides no constraint.
#[test]
fn a_call_of_a_function_that_makes_no_other_instance_turns_no_value_down() {
    for line in [
        "let o = mk_goal(self.p)",
        "let o = Goal(t: twice(self.p))",
        "let o = twice(self.p)  maximize o",
        "sub o : LetTwice { t = self.p }",
    ] {
        assert_decided(&guarded(line), "p = self.u", "");
    }
}

// Reproduces review:13325:b14937c30b38 (spec 1 "Counts", 2.1).
/// An instance handed in by path, from further out than the line that writes the
/// sub it ends at, is inside that sub, and its constraint turns the value down:
/// however many subs the path passes through, and where it replaces an argument.
#[test]
fn a_constraint_of_an_instance_handed_in_by_path_turns_the_value_down() {
    for (line, given) in [
        ("sub o : HolderReq", "o.d = Held(t: self.u)"),
        ("sub o : HolderReq", "o.d = mkh(self.u)"),
        ("sub w : WHolder", "w.o.d = Held(t: self.u)"),
        ("sub w : WWHolder", "w.w.o.d = Held(t: self.u)"),
        ("sub w : WHeld", "w.o.d = Held(t: self.u)"),
        ("sub o : TakesList", "o.ds = [Held(t: self.u)]"),
    ] {
        assert_turned_down(&guarded(line), &format!("p = self.u  {given}"), "");
    }
}

/// A path that hands in a length, or an instance another member is, brings none.
/// Each `o` is given a length `u` bears on, so a trial asks what is inside it.
#[test]
fn a_path_that_brings_no_instance_turns_no_value_down() {
    for (line, given, top) in [
        ("sub o : Wrap", "o.g.t = self.u", ""),
        (
            "sub o : TakesGoal { e = self.p }",
            "o.d = self.g",
            "let g = Goal(t: 2mm)",
        ),
    ] {
        assert_decided(&guarded(line), &format!("p = self.u  {given}"), top);
    }
}

// Reproduces review:13325:3f8ef66f4d32 (spec 1 "Counts", 2.1).
/// A constraint in a port's body, guarded or not, and one of an instance that a
/// `let` of a port's body, a guard or a count makes, is inside the sub, though
/// no list of the pass names it.
#[test]
fn a_constraint_a_definitions_lines_hide_turns_the_value_down() {
    for definition in ["XConstrained", "XGuarded", "XLet", "XGuard", "XCount"] {
        let line = format!("sub o : {definition} {{ e = self.p }}");
        assert_turned_down(&guarded(&line), "p = self.u", "");
    }
}

/// A port with no constraint hides none. An objective's expression may make an
/// instance that holds one, which no summary counts: in a sub, and in the
/// instance's own body.
#[test]
fn a_port_with_no_constraint_and_an_objective_that_makes_an_instance_turn_no_value_down() {
    for line in [
        "sub o : XPort { e = self.p }",
        "sub o : XRanks { e = self.p }",
        "maximize Held(t: self.p).t",
    ] {
        assert_decided(&guarded(line), "p = self.u", "");
    }
}
