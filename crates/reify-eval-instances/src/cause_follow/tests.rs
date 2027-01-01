//! Following an undetermined verdict's cause cell by cell to where its gap
//! starts, read through the host's answer by path (`Host::gap`), on models
//! with no unknown, so each verdict is the final answer's.

use std::str::FromStr;

use reify_core::{InstancePath, PathElement, PathName, PathStep};

use crate::host::{GapAnswer, Host, Settings};
use crate::member_kinds::MemberKinds;
use crate::test_support::{compiled, in_entry};

fn member(name: &str) -> PathStep {
    PathStep::Member(PathName::new(name).expect("an identifier"))
}

fn index(position: u64) -> PathStep {
    PathStep::Element(PathElement::Index(position))
}

/// What the host answers for the gap of the verdict at `at`, over `source`
/// loaded with `root` its root.
fn gap(source: &str, root: &str, at: &str) -> Option<GapAnswer> {
    let mut host = Host::debugging();
    let loaded = host.load(
        &compiled(source),
        &MemberKinds::built(),
        &[in_entry(root)],
        &Settings::default(),
    );
    let path = InstancePath::from_str(at).expect("a test path parses");
    let answer = host
        .gap(&loaded, &path)
        .unwrap_or_else(|refused| panic!("{at} can be asked: {refused:?}"));
    assert!(host.take_reports().is_empty());
    answer
}

/// The starts of the gap at `at`, which is undetermined.
fn starts(source: &str, root: &str, at: &str) -> Vec<Vec<PathStep>> {
    match gap(source, root, at) {
        Some(answer) => answer.starts_at,
        None => panic!("the verdict at {at} is undetermined, so it has a gap"),
    }
}

/// Whether `found` holds exactly the starts of `expected`, in any order,
/// each once.
fn assert_starts(found: &[Vec<PathStep>], expected: &[Vec<PathStep>]) {
    assert_eq!(
        found.len(),
        expected.len(),
        "the starts {found:?} are exactly {expected:?}"
    );
    for start in expected {
        assert!(found.contains(start), "the starts {found:?} hold {start:?}");
    }
}

const BRACKET_LET: &str = "structure def B { param load : Force  param t : Length = 5mm  let \
                           stress = load / (t * 20mm)  constraint stress <= 200MPa }\n";

const BRACKET_INLINE: &str = "structure def B { param load : Force  param t : Length = 5mm  \
                              constraint load / (t * 20mm) <= 200MPa }\n";

#[test]
fn a_gap_behind_a_let_starts_at_the_parameter_the_let_reads() {
    assert_starts(
        &starts(BRACKET_LET, "B", "B/constraint[0]"),
        &[vec![member("load")]],
    );
    assert_starts(
        &starts(BRACKET_INLINE, "B", "B/constraint[0]"),
        &[vec![member("load")]],
    );
}

/// The `LetForm` of the corpus entry, its count given as `n`.
fn let_form(n: i64) -> String {
    format!(
        "structure def Vent {{ param w : Length = 2mm }}\nstructure def L {{ param p : Length  \
         param n : Int = {n}  sub xs : List<Vent>  constraint xs.count == n  let y = xs[3].w + \
         p  constraint y > 0mm }}\n"
    )
}

/// The `InlineForm` of the corpus entry, its count given as `n`.
fn inline_form(n: i64) -> String {
    format!(
        "structure def Vent {{ param w : Length = 2mm }}\nstructure def L {{ param p : Length  \
         param n : Int = {n}  sub xs : List<Vent>  constraint xs.count == n  constraint \
         xs[3].w + p > 0mm }}\n"
    )
}

#[test]
fn an_element_read_by_index_that_is_not_there_starts_where_it_is_missing() {
    let missing = vec![member("xs"), index(3)];
    for source in [let_form(2), inline_form(2)] {
        assert_starts(
            &starts(&source, "L", "L/constraint[0]"),
            &[missing.clone(), vec![member("p")]],
        );
    }
    for source in [let_form(4), inline_form(4)] {
        assert_starts(
            &starts(&source, "L", "L/constraint[0]"),
            &[vec![member("p")]],
        );
    }
}

#[test]
fn an_operation_with_no_value_starts_at_the_constraint_itself() {
    assert_starts(
        &starts(
            "structure def D { param n : Int = 2  constraint 6 / (n - 2) >= 3 }\n",
            "D",
            "D/constraint[0]",
        ),
        &[vec![PathStep::Constraint(0)]],
    );
}

const SUB: &str = "structure def S { param f : Force  constraint f > 0N }\n";

#[test]
fn a_call_form_argument_is_read_at_the_writer_so_its_gap_starts_there() {
    let source = format!("{SUB}structure def A {{ param load : Force  sub s = S(f: load) }}\n");
    assert_starts(
        &starts(&source, "A", "A.s/constraint[0]"),
        &[vec![member("load")]],
    );
}

#[test]
fn a_braces_argument_reads_self_at_the_writer_so_its_gap_starts_there() {
    let source =
        format!("{SUB}structure def A {{ param load : Force  sub s : S {{ f = self.load }} }}\n");
    assert_starts(
        &starts(&source, "A", "A.s/constraint[0]"),
        &[vec![member("load")]],
    );
}

#[test]
fn a_forall_element_constraint_follows_its_element_and_its_instance() {
    let given_nothing = "structure def Vent { param w : Length = 2mm }\nstructure def F { param \
                         p : Length  sub vents : List<Vent>  constraint vents.count == 2  forall \
                         v in vents : constraint v.w > p }\n";
    assert_starts(
        &starts(given_nothing, "F", "F/constraint[0][0]"),
        &[vec![member("p")]],
    );
    let no_width = "structure def Vent { param w : Length }\nstructure def F { param p : Length \
                    = 1mm  sub vents : List<Vent>  constraint vents.count == 2  forall v in \
                    vents : constraint v.w > p }\n";
    assert_starts(
        &starts(no_width, "F", "F/constraint[0][1]"),
        &[vec![member("vents"), index(1), member("w")]],
    );
}

#[test]
fn a_made_instance_whose_argument_had_no_value_starts_at_its_parameter() {
    let source = "structure def Plate { param t : Length }\nstructure def M { param load : \
                  Length  let d = Plate(t: load)  constraint d.t > 0mm }\n";
    let found = starts(source, "M", "M/constraint[0]");
    assert!(
        matches!(
            found.as_slice(),
            [start] if matches!(
                start.as_slice(),
                [PathStep::Member(d), PathStep::Made(_), PathStep::Member(t)]
                    if d.as_str() == "d" && t.as_str() == "t"
            )
        ),
        "the gap starts at the parameter `t` of the instance `d` made, not {found:?}"
    );
}

// Reproduces followup:13244:ce6c14d3017fbd9b.
/// A structural query's list and the test whether a member is constrained
/// are nodes of the instance they ask, which no typed step names: a gap at
/// one, of a sub of undetermined presence, starts at the sub. Alike read in
/// the owner's body and in the braces of a sibling.
#[test]
fn a_gap_at_a_query_or_a_constrained_test_of_a_sub_starts_at_the_sub() {
    for test in [
        "self.leaf.children.count > 0",
        "self.leaf.members.count > 0",
        "self.leaf.descendants.count > 0",
        "constrained(self.leaf.t)",
    ] {
        let source = format!(
            "structure def Leaf {{ param t : Length = 1mm }}\nstructure def A {{ param on : Bool  \
             sub leaf : Leaf where on  constraint {test}  sub other : Leaf {{ constraint {test} \
             }} }}\n"
        );
        for at in ["A/constraint[0]", "A.other/braces/constraint[0]"] {
            assert_starts(&starts(&source, "A", at), &[vec![member("leaf")]]);
        }
    }
}

/// Whether a member is constrained reads the guards of the constraints on
/// it, cells of the instance that holds it: a gap at the test follows a
/// guard with no value to where that starts, below the sub asked.
#[test]
fn a_gap_behind_a_constrained_test_follows_the_guard_of_what_can_constrain() {
    let source = "structure def Leaf { param t : Length = 1mm  param on : Bool  constraint t >= \
                  1mm where on }\nstructure def A { sub leaf : Leaf  constraint \
                  constrained(self.leaf.t) }\n";
    assert_starts(
        &starts(source, "A", "A/constraint[0]"),
        &[vec![member("leaf"), member("on")]],
    );
}

/// So does a gap at a test of a value given by path, through the instance
/// the path passes: to the guard of the constraint at the path's end, and,
/// of a sub declared in both arms of a `where`, to the guard of the arm
/// that gives the value.
#[test]
fn a_gap_behind_a_constrained_test_through_a_path_follows_the_guard_it_read() {
    let model = |on: &str, subs: &str| {
        format!(
            "structure def Leaf {{ param t : Length = 1mm  param on : Bool{on}  constraint t >= \
             1mm where on }}\nstructure def Mid {{ sub leaf : Leaf }}\nstructure def A {{ param \
             u : Length = 2mm  {subs}  constraint constrained(self.u) }}\n"
        )
    };
    let given = "sub m : Mid { leaf.t = self.u }";
    assert_starts(
        &starts(&model("", given), "A", "A/constraint[0]"),
        &[vec![member("m"), member("leaf"), member("on")]],
    );
    let by_arm = format!("param g : Bool  where g {{ {given} }} else {{ sub m : Mid }}");
    assert_starts(
        &starts(&model(" = true", &by_arm), "A", "A/constraint[0]"),
        &[vec![member("g")]],
    );
}

#[test]
fn a_verdict_that_is_not_undetermined_has_no_gap() {
    let satisfied = "structure def B { param load : Force = 10N  param t : Length = 5mm  let \
                     stress = load / (t * 20mm)  constraint stress <= 200MPa }\n";
    assert_eq!(gap(satisfied, "B", "B/constraint[0]"), None);
}

/// An unknown its solve decided nothing for is undefined with the solve's
/// reason as its cause (leaf η #11843), a root cause: a gap behind it
/// starts at the unknown's own cell. The walk probe decides each own
/// unknown by its name, `none…` deciding nothing.
#[test]
fn a_gap_behind_an_undecided_unknown_starts_at_the_unknown() {
    use reify_eval_core::Kind;

    use crate::host::Registration;
    use crate::solve_probe::{ProbeDecisionKind, WalkProbeKind};

    let mut host = Host::with_registration(
        Registration::new()
            .kind::<WalkProbeKind>()
            .kind::<ProbeDecisionKind>(),
    );
    let loaded = host.load(
        &compiled("structure def Asm { param none_m : Int = auto  constraint none_m > 0 }\n"),
        &MemberKinds::built().with_solves(WalkProbeKind::ID),
        &[in_entry("Asm")],
        &Settings::default(),
    );
    let at = InstancePath::from_str("Asm/constraint[0]").expect("a test path parses");
    let answer = host
        .gap(&loaded, &at)
        .unwrap_or_else(|refused| panic!("{at} can be asked: {refused:?}"))
        .expect("the verdict reads an undecided unknown, so it is undetermined");
    assert_starts(&answer.starts_at, &[vec![member("none_m")]]);
}
