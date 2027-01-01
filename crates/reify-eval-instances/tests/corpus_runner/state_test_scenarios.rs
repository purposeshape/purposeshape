//! What `constrained`, `partially_determined`, `undetermined` and `present` answer
//! (PRD D3, leaf ρ) where no corpus entry says it: `Host` driven over small
//! sources, each asking `A.k` or the paths it names.

use reify_eval_instances::{AnswerFailure, Host, HostAnswer, MemberKinds, Settings, VerdictAnswer};
use reify_ir::Value;

use crate::debug_mode::assert_quiet;
use crate::scenario_builders::{compiled, failed, in_entry, path};

/// The answers at `paths` of the root `A` of `source`.
fn answers(source: &str, paths: &[&str]) -> Vec<HostAnswer> {
    let definitions = compiled(source);
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry("A")],
        &Settings::default(),
    );
    let answers = paths
        .iter()
        .map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect();
    assert_quiet(&mut host);
    answers
}

/// What `A.k` of `source` answers.
fn k(source: &str) -> HostAnswer {
    answers(source, &["A.k"]).remove(0)
}

fn boolean(holds: bool) -> HostAnswer {
    HostAnswer::Value(Value::Bool(holds))
}

/// A plate whose `x` its own constraint reads.
const P: &str = "structure def P { param x : Length = 1mm  constraint x >= 1mm }\n";

/// The only constraint reading `t` is present as its guard says: undefined
/// where the guard is, false where it is false, true where true.
#[test]
fn an_own_constraint_counts_as_its_guard_says() {
    let source = |g: &str| {
        format!(
            "structure def A {{ param t : Length = 1mm  param g : Bool{g}  \
             constraint t >= 1mm where g  let k = constrained(t) }}\n"
        )
    };
    assert_eq!(k(&source("")), HostAnswer::Value(Value::Undef));
    assert_eq!(k(&source(" = false")), boolean(false));
    assert_eq!(k(&source(" = true")), boolean(true));
}

/// A constraint a definition writes in its own sub's braces is that
/// definition's text and counts for it; the sub's own definition does not
/// count it.
#[test]
fn a_constraint_written_in_an_own_sub_s_braces_counts_for_the_writer() {
    let source = "structure def P { param x : Length = 1mm  pub let c = constrained(x) }\n\
                  structure def A { param t : Length = 1mm  \
                  sub b : P { constraint self.t >= 1mm }  let k = constrained(t) }\n";
    assert_eq!(
        answers(source, &["A.k", "A.b.c"]),
        [boolean(true), boolean(false)]
    );
}

/// An argument written for a sub counts where the sub's own constraints can
/// read the parameter it is given, and the sub is present.
#[test]
fn a_sub_s_constraint_counts_through_the_argument_it_is_given() {
    let source = |sub: &str| {
        format!(
            "{P}structure def A {{ param t : Length = 1mm  param on : Bool = false  {sub}  \
             let k = constrained(t) }}\n"
        )
    };
    assert_eq!(k(&source("sub a = P(x: t)")), boolean(true));
    assert_eq!(k(&source("sub a = P(x: 2mm)")), boolean(false));
    assert_eq!(k(&source("sub a = P(x: t) where on")), boolean(false));
}

/// Of two unguarded arguments one body writes for one parameter the first
/// holds (decision D19 of docs/prds/solve-on-the-core.md), so the second
/// does not count. None of several holds where one is under a guard, so
/// each counts.
#[test]
fn an_argument_another_replaces_does_not_count() {
    let source = |arguments: &str| {
        format!(
            "{P}structure def A {{ param t : Length = 1mm  param on : Bool = true  \
             sub a : P {{ {arguments} }}  let k = constrained(t) }}\n"
        )
    };
    assert_eq!(k(&source("x = 5mm  x = self.t")), boolean(false));
    assert_eq!(k(&source("x = self.t  x = 5mm")), boolean(true));
    assert_eq!(
        k(&source("x = 5mm where self.on  x = self.t")),
        boolean(true)
    );
}

/// Of a sub declared in two arms of a `where`, what a declaration writes, an
/// argument or a constraint in its braces, counts where that one is chosen.
#[test]
fn what_a_declaration_of_a_sub_writes_counts_where_that_one_is_chosen() {
    let source = |on: &str, first: &str, second: &str| {
        format!(
            "{P}structure def Q {{ param x : Length = 1mm }}\n\
             structure def A {{ param t : Length = 1mm  param on : Bool{on}  \
             where on {{ {first} }} else {{ {second} }}  let k = constrained(t) }}\n"
        )
    };
    for (counts, other) in [
        ("sub a : P { x = self.t }", "sub a : P { x = 5mm }"),
        (
            "sub a : Q { constraint self.t >= 1mm }",
            "sub a : Q { x = 5mm }",
        ),
        // The braces of each arm read what that arm gives.
        (
            "sub a : Q { x = self.t  constraint x >= 1mm }",
            "sub a : Q { x = 5mm  constraint x >= 1mm }",
        ),
    ] {
        assert_eq!(k(&source(" = true", counts, other)), boolean(true));
        assert_eq!(k(&source(" = false", other, counts)), boolean(true));
        assert_eq!(k(&source(" = false", counts, other)), boolean(false));
        assert_eq!(k(&source(" = true", other, counts)), boolean(false));
        for (first, second) in [(counts, other), (other, counts)] {
            assert_eq!(
                k(&source("", first, second)),
                HostAnswer::Value(Value::Undef),
                "which is chosen is undetermined"
            );
        }
    }
}

/// A constraint that reads a parameter two subs down reads what is given it
/// on the way, by name at each level.
#[test]
fn a_constraint_on_a_parameter_two_subs_down_counts_through_both_arguments() {
    let source = |read: &str| {
        format!(
            "structure def Leaf {{ param x : Length = 1mm  param y : Length = 1mm }}\n\
             structure def Mid {{ param a : Length = 1mm  sub leaf : Leaf {{ x = self.a }} }}\n\
             structure def A {{ param t : Length = 1mm  sub m : Mid {{ a = self.t }}  \
             constraint self.m.leaf.{read} <= 9mm  let k = constrained(t) }}\n"
        )
    };
    assert_eq!(k(&source("x")), boolean(true));
    assert_eq!(k(&source("y")), boolean(false), "`t` gives `x` alone");
}

/// A constraint written in the braces of a guarded sub is there as the
/// sub is: undefined where its guard is, false where the sub is absent, true
/// where it is present.
#[test]
fn a_braces_constraint_of_a_guarded_sub_counts_as_the_sub_is_present() {
    let source = |g: &str| {
        format!(
            "structure def Q {{ param y : Length = 1mm }}\n\
             structure def A {{ param t : Length = 1mm  param g : Bool{g}  \
             sub b : Q where g {{ constraint self.t >= 1mm }}  let k = constrained(t) }}\n"
        )
    };
    assert_eq!(k(&source("")), HostAnswer::Value(Value::Undef));
    assert_eq!(k(&source(" = false")), boolean(false));
    assert_eq!(k(&source(" = true")), boolean(true));
}

/// A keyed entry written outside any branch counts through the argument it
/// is given, as a single sub does.
#[test]
fn a_keyed_entry_counts_through_the_argument_it_is_given() {
    let source = format!(
        "{P}structure def A {{ param t : Length = 1mm  \
         sub ks : Keyed<P> {{ \"k\" => {{ x = self.t }} }}  let k = constrained(t) }}\n"
    );
    assert_eq!(k(&source), boolean(true));
}

/// A sub's argument counts as the node below answers for the parameter it
/// is given: undefined where the only constraint reading it there has an
/// unset guard, true where that guard holds.
#[test]
fn a_sub_s_argument_counts_as_the_node_below_answers() {
    let source = |g: &str| {
        format!(
            "structure def G {{ param x : Length = 1mm  param g : Bool{g}  \
             constraint x >= 1mm where g }}\n\
             structure def A {{ param t : Length = 1mm  sub a = G(x: t)  \
             let k = constrained(t) }}\n"
        )
    };
    assert_eq!(k(&source("")), HostAnswer::Value(Value::Undef));
    assert_eq!(k(&source(" = true")), boolean(true));
}

/// No constraint of an absent instance is present.
#[test]
fn a_member_of_an_absent_holder_is_not_constrained() {
    let source = format!(
        "{P}structure def A {{ param on : Bool = false  sub s : P where on  \
         let k = constrained(self.s.x) }}\n"
    );
    assert_eq!(k(&source), boolean(false));
}

/// A member written in an else branch is there while its block's guard is
/// false: with `c` false each form there that can read `t` makes it
/// constrained, a constraint, an instance written there and its braces
/// alike; with `c` true none is there. A unit that may make an instance
/// stays refused wherever it is written (#11501), and so blocks, unless
/// another counting constraint is present.
#[test]
fn a_member_in_an_else_branch_counts_where_its_guard_is_false() {
    let source = |c: bool, member: &str, more: &str| {
        format!(
            "{P}structure def Q {{ param x : Length = 1mm }}\n\
             structure def A {{ param t : Length = 1mm  param c : Bool = {c}  \
             where c {{ let w = 1mm }} else {{ {member} }}  {more}  \
             let k = constrained(t) }}\n"
        )
    };
    for member in [
        "constraint t >= 1mm",
        "sub a = P(x: t)",
        "sub b : Q { constraint self.t >= 1mm }",
        "sub ks : Keyed<P> { \"k\" => { x = self.t } }",
    ] {
        assert_eq!(k(&source(false, member, "")), boolean(true), "{member}");
        assert_eq!(k(&source(true, member, "")), boolean(false), "{member}");
    }
    let made = "let m = P(x: t)";
    assert_eq!(k(&source(false, made, "")), failed(AnswerFailure::Blocked));
    assert_eq!(
        k(&source(false, made, "constraint t >= 0mm")),
        boolean(true)
    );
}

/// A node below that refuses is read as failed, so it blocks the holder at
/// once, before a candidate after it: which of blocked and true the holder
/// answers turns on the order its subs are declared in. `R`'s `constrained`
/// node of `x` refuses, since a unit of `R` that may make an instance reads
/// `x` (#11501).
#[test]
fn a_refusal_below_blocks_the_holder_before_a_later_candidate() {
    let source = |subs: &str| {
        format!(
            "{P}structure def R {{ param x : Length = 1mm  let m = P(x: x) }}\n\
             structure def Q {{ param y : Length = 1mm  constraint y >= 1mm }}\n\
             structure def A {{ param t : Length = 1mm  {subs}  let k = constrained(t) }}\n"
        )
    };
    assert_eq!(
        k(&source("sub a = R(x: t)  sub b = Q(y: t)")),
        failed(AnswerFailure::Blocked)
    );
    assert_eq!(
        k(&source("sub b = Q(y: t)  sub a = R(x: t)")),
        boolean(true)
    );
}

/// Whether an instance a unit makes counts is not built: refused, and so
/// blocking, unless another counting constraint is present.
#[test]
fn an_instance_a_unit_makes_is_refused_unless_another_constraint_counts() {
    let source = |more: &str| {
        format!(
            "{P}structure def A {{ param t : Length = 1mm  let c = P(x: t)  {more}  \
             let k = constrained(t) }}\n"
        )
    };
    assert_eq!(k(&source("")), failed(AnswerFailure::Blocked));
    assert_eq!(k(&source("constraint t >= 0mm")), boolean(true));
}

/// `constrained(x)` reads no value of `x`, so a constraint over it does not
/// make `x` constrained by itself.
#[test]
fn a_constraint_over_constrained_does_not_constrain_its_subject() {
    let source = "structure def A { param x : Length = 1mm  constraint constrained(x)  \
                  let k = constrained(x) }\n";
    assert_eq!(k(source), boolean(false));
}

/// Nor does it read the guards its node reads: a constraint over
/// `constrained(x)` does not make `g`, the guard of the constraint that can
/// read `x`, constrained.
#[test]
fn a_constraint_over_constrained_does_not_constrain_the_guards_its_node_reads() {
    let source = "structure def A { param x : Length = 1mm  param g : Bool = false  \
                  constraint x >= 1mm where g  constraint constrained(x)  \
                  let k = constrained(g) }\n";
    assert_eq!(k(source), boolean(false));
}

/// `partially_determined` is constrained and not determined; `undetermined`
/// is neither (the spec's "undef with no constraints").
#[test]
fn partially_determined_and_undetermined_combine_constrained_and_determined() {
    let source = "structure def A { param t : Length  param u : Length  \
                  param w : Length = 2mm  constraint t >= 1mm  constraint w >= 1mm  \
                  let pt = partially_determined(t)  let ut = undetermined(t)  \
                  let pu = partially_determined(u)  let uu = undetermined(u)  \
                  let pw = partially_determined(w)  let uw = undetermined(w) }\n";
    assert_eq!(
        answers(source, &["A.pt", "A.ut", "A.pu", "A.uu", "A.pw", "A.uw"]),
        [
            boolean(true),
            boolean(false),
            boolean(false),
            boolean(true),
            boolean(false),
            boolean(false)
        ]
    );
}

/// A `let` bound to `present(...)` is a `Bool` that reads the sub's presence,
/// so a constraint reading it under `and` has a verdict: satisfied where the
/// sub is present and the other operand holds, violated where either fails.
#[test]
fn a_let_bound_to_present_stands_under_and() {
    let source = |on: bool, u: &str| {
        format!(
            "structure def Fan {{ param w : Length = 3mm }}\n\
             structure def A {{ param on : Bool = {on}  param u : Length = {u}  \
             sub fan : Fan where on  let pf = present(self.fan)  \
             constraint u >= 2mm  constraint pf and u <= 9mm }}\n"
        )
    };
    let verdict = |answer| [HostAnswer::Verdict(answer)];
    assert_eq!(
        answers(&source(true, "5mm"), &["A/constraint[1]"]),
        verdict(VerdictAnswer::Satisfied)
    );
    assert_eq!(
        answers(&source(true, "10mm"), &["A/constraint[1]"]),
        verdict(VerdictAnswer::Violated)
    );
    assert_eq!(
        answers(&source(false, "5mm"), &["A/constraint[1]"]),
        verdict(VerdictAnswer::Violated),
        "the sub is absent, so `pf` is false although `u <= 9mm` holds"
    );
}
