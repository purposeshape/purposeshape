//! What is inside each instance one level below, at any depth (#13325):
//! whether it may hold a constraint, and which sources of the table that
//! writes it an objective inside reads directly.

use reify_core::{CallChain, InstancePath, PathElement, PathKey, PathStep};

use crate::affects_test_support::{accepted, affects, handed_path, name};
use crate::table_affects::{BracesObjective, InstanceBelow, Source};

const DEFINITIONS: &str = "trait Signal {}\n\
     constraint def Positive { param v : Length   v > 0mm }\n\
     structure def Plain { param t : Length = 1mm }\n\
     structure def Goal { param t : Length = 1mm   maximize t }\n\
     structure def Two { param t : Length = 1mm   param v : Length = 1mm   maximize t }\n\
     structure def Guarded { param t : Length = 1mm   param g : Length = 1mm   \
     maximize t where g > 2mm }\n\
     structure def Held { param t : Length = 1mm   constraint t <= 9mm }\n\
     structure def Applies { param t : Length = 1mm   constraint Positive(v: t) }\n\
     structure def Joined { param t : Length = 1mm   port a : out Signal {}   \
     port b : in Signal {}   connect a -> b }\n\
     structure def HoldsGoal { param t : Length = 1mm   sub g : Goal { t = self.t } }\n\
     structure def BracesGoal { param t : Length = 1mm   sub g : Plain { maximize self.t } }\n\
     structure def HandsGoal { sub g : Goal }\n\
     structure def HoldsHeld { param t : Length = 1mm   sub h : Held { t = self.t } }\n\
     structure def Deeper { param t : Length = 1mm   sub d : HoldsHeld { t = self.t } }\n\
     structure def Beam { param len : Length = 1mm   param k : Length = auto   \
     constraint k <= len   minimize k }\n\
     structure def Takes { param d : Goal   param e : Length = 1mm }\n\
     structure def Gives { param t : Length = 1mm   sub o : Takes { d = Goal(t: self.t) } }\n\
     structure def LetTwice { param t : Length = 1mm   let l = twice(t)   maximize l }\n\
     structure def GoalOfHeld { param t : Length = 1mm   maximize Held(t: t).t }\n\
     fn mk(v : Length) -> Goal { Goal(t: v) }\n\
     fn lenof(v : Length) -> Length { let h = Held(t: v); h.t }\n\
     fn twice(v : Length) -> Length { v * 2 }\n\
     structure def Rec { param n : Int = 0   param t : Length = 1mm   maximize t   \
     where n > 0 { sub r : Rec { n = self.n - 1   t = self.t } } }\n";

/// What is recorded of each instance below `Top`, which has the inputs `a`,
/// `b` and `n`, the unknown `u`, and `rest`.
fn recorded(rest: &str) -> Vec<InstanceBelow> {
    let output = accepted(&format!(
        "{DEFINITIONS}structure def Top {{ param a : Length = 1mm   param b : Length = 1mm   \
         param n : Int = 2   let u : Length = auto   {rest} }}\n"
    ));
    affects(&output, "Top").instances_below.clone()
}

/// What is recorded of the instance at `steps` of [`recorded`]'s, listed once.
fn at(rest: &str, steps: &[PathStep]) -> InstanceBelow {
    listed_once(&recorded(rest), steps, rest).clone()
}

/// The one entry of `recorded`, of the source `written`, at `steps`.
fn listed_once<'r>(
    recorded: &'r [InstanceBelow],
    steps: &[PathStep],
    written: &str,
) -> &'r InstanceBelow {
    let mut found = recorded.iter().filter(|below| below.steps == steps);
    match (found.next(), found.next()) {
        (Some(below), None) => below,
        _ => panic!("{steps:?} is listed once in\n{written}\nnot in {recorded:#?}"),
    }
}

fn step(text: &str) -> PathStep {
    PathStep::Member(name(text))
}

fn entry(key: &str) -> Vec<PathStep> {
    vec![
        step("o"),
        PathStep::Element(PathElement::Key(PathKey::new(key))),
    ]
}

/// The instance the constructor call that is the value of `member` makes.
fn made(member: &str) -> Vec<PathStep> {
    made_at(member, &[0])
}

/// The instance made at `chain` by the calls in the unit of `member`.
fn made_at(member: &str, chain: &[u64]) -> Vec<PathStep> {
    let chain = CallChain::new(chain.to_vec()).expect("a chain");
    vec![step(member), PathStep::Made(chain)]
}

fn members(list: &[&str]) -> Vec<Source> {
    list.iter().map(|text| Source::Member(name(text))).collect()
}

/// A constraint anywhere inside is one the instance may hold: its
/// definition's own, of any form that gives a verdict, one of an instance
/// below it, and one of its braces. So is whatever the pass does not see into.
#[test]
fn an_instance_may_hold_the_constraints_of_its_definition_its_braces_and_what_is_below_it() {
    let o = || vec![step("o")];
    for (rest, steps) in [
        ("sub o : Held", o()),
        ("sub o : Applies", o()),
        ("sub o : Joined", o()),
        ("sub o : HoldsHeld", o()),
        ("sub o : Deeper", o()),
        ("sub o : Plain { constraint t <= 9mm }", o()),
        ("sub o : Plain { constraint 1mm <= 2mm }", o()),
        ("sub o : List<Held>   constraint o.count == 2", o()),
        ("sub o : Keyed<Held> { \"k\" => {} }", entry("k")),
        ("let d = Held(t: a)", made("d")),
        (
            "let f = |i : Int| Plain(t: a + i * 1mm)   let ps = generate(2, f)",
            vec![step("ps")],
        ),
        (
            "let d = if a > 2mm then Plain(t: a) else Plain(t: b)",
            vec![step("d")],
        ),
    ] {
        assert!(at(rest, &steps).may_hold_constraint, "{steps:?} in\n{rest}");
    }
}

/// An instance an argument makes is inside the one it is given to, and the
/// pass lists it nowhere, so that one may hold what it holds; one it reads of
/// another member is listed there, and a function of lengths makes none.
#[test]
fn an_instance_given_an_argument_that_makes_one_may_hold_a_constraint() {
    for (rest, expected) in [
        ("sub o : Takes { d = Goal(t: self.a)   e = self.b }", true),
        ("sub o = Takes(d: Goal(t: a))", true),
        ("sub o : Takes { d = mk(self.a) }", true),
        (
            "sub o : Goal { t = self.a where Held(t: self.b).t > 1mm }",
            true,
        ),
        ("sub o : Gives { t = self.a }", true),
        ("let w = Goal(t: a)   sub o : Takes { d = self.w }", false),
        ("sub o : Goal { t = twice(self.a) }", false),
    ] {
        let below = at(rest, &[step("o")]);
        assert_eq!(below.may_hold_constraint, expected, "{rest}");
    }
    let given = at(
        "sub o : Takes { d = Goal(t: self.a)   e = self.b }",
        &[step("o")],
    );
    assert_eq!(given.objectives_read_directly_by, members(&["a", "b"]));
}

/// An instance a unit makes beside the one its value is, in an argument of the
/// call or in a function an argument calls, is inside that one, and so is one a
/// `let` of a sub's braces makes. A function of lengths makes none, wherever it
/// is called, and no summary counts one an objective's expression makes.
#[test]
fn an_instance_made_beside_the_one_a_value_is_may_hold_a_constraint() {
    let o = || vec![step("o")];
    for (rest, steps, expected) in [
        ("let d = Takes(d: mk(a))", made("d"), true),
        ("let d = Goal(t: lenof(a))", made("d"), true),
        ("let d = lenof(a)", vec![step("d")], true),
        ("sub o : Plain { let h = Held(t: t) }", o(), true),
        ("let d = mk(a)", made_at("d", &[0, 0]), false),
        ("let d = Goal(t: twice(a))", made("d"), false),
        ("let d = twice(a)", vec![step("d")], false),
        ("sub o : LetTwice { t = self.a }", o(), false),
        ("sub o : Plain { let h = twice(t) }", o(), false),
        ("sub o : GoalOfHeld { t = self.a }", o(), false),
        ("sub o : Plain { maximize Held(t: t).t }", o(), false),
    ] {
        let below = at(rest, &steps);
        assert_eq!(below.may_hold_constraint, expected, "{steps:?} in\n{rest}");
    }
}

/// An instance an argument written by path makes is inside the one the path
/// ends at, however far out the line stands, and so inside each on the way, but
/// in none beside it. One the path reads of another member is listed there.
#[test]
fn a_path_that_brings_an_instance_brings_its_constraint_to_the_one_it_ends_at() {
    const PATHS: &str = "structure def TakesHeld { param d : Held   param e : Length = 1mm }\n\
         structure def W { sub p : TakesHeld }\n\
         structure def Mid { sub o : TakesHeld   sub w : W   sub q : TakesHeld { d = self.h }   \
         let h = Held(t: 1mm) }\n\
         fn mkh(v : Length) -> Held { Held(t: v) }\n";
    let sub = |name| vec![step(name)];
    for (top, expected) in [
        (
            "sub m : Mid { o.d = Held(t: self.a) }",
            vec![
                ("Mid", sub("o"), true),
                ("Mid", sub("w"), false),
                ("Mid", sub("q"), false),
            ],
        ),
        (
            "sub m : Mid { o.e = lenof(self.a) }",
            vec![("Mid", sub("o"), true)],
        ),
        (
            "sub m : Mid { w.p.d = mkh(self.a) }",
            vec![
                ("Mid", sub("w"), true),
                ("W", sub("p"), true),
                ("Mid", sub("o"), false),
            ],
        ),
        (
            "sub v : W { p.d = mkh(self.a) }",
            vec![("W", sub("p"), true), ("Top", sub("v"), true)],
        ),
        (
            "sub o : Keyed<W> { \"k\" => { p.d = mkh(self.a) } }",
            vec![("W", sub("p"), true), ("Top", entry("k"), true)],
        ),
        (
            "sub m : Mid { o.d = self.g   o.e = self.a }",
            vec![("Mid", sub("o"), false)],
        ),
        (
            "sub o : Keyed<W> { \"k\" => { p.d = self.g } }",
            vec![("Top", entry("k"), false)],
        ),
    ] {
        let written = format!(
            "{DEFINITIONS}{PATHS}structure def Top {{ param a : Length = 1mm   let g = Held(t: \
             1mm)   {top} }}\n"
        );
        let output = accepted(&written);
        for (definition, steps, expected) in expected {
            let recorded = &affects(&output, definition).instances_below;
            assert_eq!(
                listed_once(recorded, &steps, top).may_hold_constraint,
                expected,
                "{steps:?} of `{definition}` in\n{top}"
            );
        }
    }
}

/// A constraint of a port's body is the instance's, guarded or not, and an
/// instance that a `let` of a port's body, a guard, a count or a placement makes
/// is listed nowhere. A call of a function of lengths makes none there either.
#[test]
fn every_line_of_a_definition_may_bring_a_constraint() {
    const PORT: &str = "port inlet : in Flow { param d : Length = 2mm";
    for (lines, expected) in [
        (format!("{PORT}   constraint self.t <= 6mm }}"), true),
        (
            format!("{PORT}   constraint self.t <= 6mm where self.t > 1mm }}"),
            true,
        ),
        (format!("{PORT}   let h = Held(t: self.t) }}"), true),
        (
            "where Held(t: t).t > 1mm { param y : Length = 1mm }".to_owned(),
            true,
        ),
        (
            "sub xs : List<Plain>   constraint xs.count == (if Held(t: t).t > 1mm then 1 else 2)"
                .to_owned(),
            true,
        ),
        (
            "sub s : Plain at transform3(orient_identity(), vec3(Held(t: t).t, 0mm, 0mm))"
                .to_owned(),
            true,
        ),
        ("maximize t where Held(t: t).t > 1mm".to_owned(), true),
        (format!("{PORT} }}"), false),
        (format!("{PORT}   let h = twice(self.t) }}"), false),
        (
            "where twice(t) > 1mm { param y : Length = 1mm }".to_owned(),
            false,
        ),
        (
            "sub xs : List<Plain>   constraint xs.count == (if twice(t) > 1mm then 1 else 2)"
                .to_owned(),
            false,
        ),
        (
            "sub s : Plain at transform3(orient_identity(), vec3(twice(t), 0mm, 0mm))".to_owned(),
            false,
        ),
        ("maximize Held(t: t).t".to_owned(), false),
    ] {
        let output = accepted(&format!(
            "{DEFINITIONS}trait Flow {{ param d : Length }}\n\
             structure def X {{ param t : Length = 1mm   {lines} }}\n\
             structure def Top {{ param a : Length = 1mm   sub o : X {{ t = self.a }} }}\n"
        ));
        let recorded = &affects(&output, "Top").instances_below;
        let o = listed_once(recorded, &[step("o")], &lines);
        assert_eq!(o.may_hold_constraint, expected, "{lines}");
    }
}

/// The braces of one keyed entry are that entry's alone.
#[test]
fn a_braces_constraint_is_in_the_entry_it_is_written_for() {
    let rest =
        "sub o : Keyed<Plain> { \"k\" => { constraint t <= 9mm }   \"l\" => { t = self.a } }";
    assert!(at(rest, &entry("k")).may_hold_constraint);
    assert!(!at(rest, &entry("l")).may_hold_constraint);
}

/// An instance with parameters and objectives alone holds no constraint, at
/// any depth, a recursive definition's included. The count constraint of a
/// list gives no verdict, and is its owner's.
#[test]
fn an_instance_of_parameters_and_objectives_holds_no_constraint() {
    let o = || vec![step("o")];
    for (rest, steps) in [
        ("sub o : Plain { t = self.a }", o()),
        ("sub o : Goal { t = self.a }", o()),
        ("sub o : Plain { maximize self.a }", o()),
        ("sub o : HoldsGoal { t = self.a }", o()),
        ("sub o : Rec { n = self.n   t = self.a }", o()),
        ("sub o : List<Plain>   constraint o.count == 2", o()),
        ("sub o : List<HoldsGoal>   constraint o.count == n", o()),
        ("let d = Goal(t: a)", made("d")),
        // A constraint of the table that writes it is not inside it.
        (
            "sub o : Goal { t = self.a }   constraint self.o.t <= 9mm",
            o(),
        ),
    ] {
        assert!(
            !at(rest, &steps).may_hold_constraint,
            "{steps:?} in\n{rest}"
        );
    }
}

/// A source an objective inside reads is recorded whatever brings it there: a
/// parameter by name, a value handed by path, what the braces read through
/// `self`, one instance further down too; the guard the objective is under;
/// and what decides whether the instance, or one on the way, is there.
#[test]
fn what_an_objective_inside_reads_directly_is_recorded() {
    let o = || vec![step("o")];
    for (rest, steps, expected) in [
        ("sub o : Goal { t = self.a }", o(), &["a"][..]),
        ("sub o : Goal { t = self.u }", o(), &["u"]),
        ("sub o : HandsGoal { g.t = self.a }", o(), &["a"]),
        ("sub o : Plain { maximize self.a }", o(), &["a"]),
        ("sub o : Plain { t = self.a   maximize t }", o(), &["a"]),
        (
            "sub o : Keyed<Plain> { \"k\" => { maximize self.a } }",
            entry("k"),
            &["a"],
        ),
        ("sub o : HoldsGoal { t = self.a }", o(), &["a"]),
        ("sub o : BracesGoal { t = self.a }", o(), &["a"]),
        ("let d = Goal(t: a)", made("d"), &["a"]),
        (
            "sub o : Guarded { t = self.a   g = self.b }",
            o(),
            &["a", "b"],
        ),
        (
            "sub o : Goal where self.b > 2mm { t = self.a }",
            o(),
            &["a", "b"],
        ),
        (
            "where b > 2mm { sub o : Plain { maximize self.a } }",
            o(),
            &["a", "b"],
        ),
        ("sub o : List<Goal>   constraint o.count == n", o(), &["n"]),
        ("sub o : Rec { n = self.n   t = self.a }", o(), &["a", "n"]),
        // What the pass does not see into.
        (
            "let f = |i : Int| Plain(t: a + i * 1mm)   let ps = generate(2, f)",
            vec![step("ps")],
            &["a"],
        ),
    ] {
        assert_eq!(
            at(rest, &steps).objectives_read_directly_by,
            members(expected),
            "{steps:?} in\n{rest}"
        );
    }
}

/// The `auto` an objective inside reads, and the path its table is handed.
#[test]
fn an_auto_and_a_handed_path_an_objective_inside_reads_are_recorded() {
    let site: InstancePath = "Top/auto[o.t]".parse().expect("a site's path");
    let [PathStep::Auto(site)] = site.steps() else {
        panic!("`o.t` names one site");
    };
    assert_eq!(
        at("sub o : Goal { t = auto }", &[step("o")]).objectives_read_directly_by,
        vec![Source::Auto(site.clone())]
    );
    let output = accepted(&format!(
        "{DEFINITIONS}structure def Top {{ param a : Length = 1mm   sub o : HandsGoal {{ g.t = \
         self.a }} }}\n"
    ));
    let inside_o = &affects(&output, "HandsGoal").instances_below[0];
    assert_eq!(
        inside_o.objectives_read_directly_by,
        vec![Source::Handed(handed_path("g.t"))]
    );
}

/// An argument no objective reads, the guard of an instance with no objective
/// inside, and what reaches one only through the solve of the instance below.
#[test]
fn what_no_objective_inside_reads_directly_is_not_recorded() {
    for (rest, expected) in [
        ("sub o : Two { t = self.a   v = self.b }", &["a"][..]),
        ("sub o : Plain where self.b > 2mm { t = self.a }", &[]),
        ("sub o : Plain { t = self.b   maximize self.a }", &["a"]),
        ("sub o : Held where self.b > 2mm { t = self.a }", &[]),
        ("sub o : Beam { len = self.a }", &[]),
    ] {
        assert_eq!(
            at(rest, &[step("o")]).objectives_read_directly_by,
            members(expected),
            "{rest}"
        );
    }
}

/// A sub declared in both branches of a `where` is one instance, which may
/// hold what either declaration does.
#[test]
fn two_declarations_of_one_name_are_one_instance() {
    let below = at(
        "where b > 2mm { sub o : Plain { maximize self.a } } else { sub o : Plain { constraint t \
         <= 9mm   maximize self.u } }",
        &[step("o")],
    );
    assert!(below.may_hold_constraint);
    assert_eq!(below.objectives_read_directly_by, members(&["a", "b", "u"]));
    assert_eq!(
        below.braces_objectives,
        vec![
            BracesObjective {
                declaration: 0,
                number: 0,
                terms: vec![members(&["a", "b"])]
            },
            BracesObjective {
                declaration: 1,
                number: 0,
                terms: vec![members(&["b", "u"])]
            },
        ]
    );
}
