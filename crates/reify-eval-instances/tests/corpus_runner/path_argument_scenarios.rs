//! A path argument on the new engine (docs/prds/solve-on-the-core.md leaf
//! ψ₃, #12085): a plain value written in a sub's braces by a path through
//! subs (`m.leaf.w = 4mm`) is carried down to the instance it names, read
//! where its braces' rule reads names, and an instance given one differs in
//! content from one given none (scenario P1).

use reify_core::{PathName, PathStep};
use reify_eval_instances::affect::Input;
use reify_eval_instances::{
    AnswerFailure, Class, Host, HostAnswer, InstanceFailure, Loaded, MemberKinds, ProblemAnswer,
    Settings, Totals, Unbuilt, VerdictAnswer,
};
use reify_eval_source::HandedPath;

use crate::debug_mode::assert_quiet;
use crate::expected_value;
use crate::identity_check::instance_runs_of;
use crate::path_argument_fixtures::P1;
use crate::scenario_builders::{compiled, in_entry, path};
use crate::value_match::value_mismatch;

/// A host loaded with `source`, whose one root is `root`.
fn load(source: &str, root: &str) -> (Host, Loaded) {
    let definitions = compiled(source);
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[in_entry(root)],
        &Settings::default(),
    );
    (host, loaded)
}

/// The answer at `at` in `loaded`.
fn ask(host: &mut Host, loaded: &Loaded, at: &str) -> HostAnswer {
    host.answer(loaded, &path(at))
        .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
}

/// Asserts `answer` is a value meeting `expected`, in the catalogue's
/// notation.
fn assert_value(at: &str, answer: &HostAnswer, expected: &str) {
    let expected = expected_value::parse(expected).expect("a test expectation parses");
    match answer {
        HostAnswer::Value(value) => {
            if let Some(mismatch) = value_mismatch(&expected, value) {
                panic!("`{at}`: {mismatch}");
            }
        }
        other => panic!("`{at}` answers a value, not {other:?}"),
    }
}

/// Scenario P1: a path argument reaches the parameter it names, and an
/// instance given one is a node of its own, while two given the same one by
/// one writer are one node.
#[test]
fn scenario_p1_path_sharing() {
    let (mut host, loaded) = load(P1, "Root");
    assert_value(
        "Root.a.h.m.leaf.w",
        &ask(&mut host, &loaded, "Root.a.h.m.leaf.w"),
        "4 mm",
    );
    assert_value(
        "Root.c.h.m.leaf.w",
        &ask(&mut host, &loaded, "Root.c.h.m.leaf.w"),
        "3 mm",
    );
    assert_quiet(&mut host);

    // The runner's identity comparison (identity_check.rs) counts only the
    // named instance's own bodies and those below it: `Root.c` and
    // `Root.c.h` differ from `Root.a`'s for reasons of their own, so they
    // are run first, by the presence of `Root.c.h.m`, and only `m` is left
    // to share or not.
    let (mut host, loaded) = load(P1, "Root");
    let runs = instance_runs_of(&mut host, &loaded, &path("Root.a.h.m"), &path("Root.c.h.m"))
        .unwrap_or_else(|why| panic!("{why}"));
    assert!(
        runs >= 1,
        "`Root.c.h.m`, given no path argument, is no node `Root.a.h.m` made: {runs} instance \
         bodies ran for it"
    );

    let (mut host, loaded) = load(P1, "Root");
    let runs = instance_runs_of(&mut host, &loaded, &path("Root.a.h.m"), &path("Root.b.h.m"))
        .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(
        runs, 0,
        "`Root.b.h.m` is given the same path argument by the same writer as `Root.a.h.m`, so \
         it is the same node"
    );
    assert_quiet(&mut host);
}

/// Of two lines handed down to one parameter, the outermost holds: `Root2`
/// writes `m.leaf.w` above `TopD`'s own `leaf.w`.
#[test]
fn the_outermost_line_holds() {
    const SOURCE: &str = "structure def LeafW { param w : Length = 3mm }\n\
                          structure def Mid { sub leaf : LeafW }\n\
                          structure def TopD { sub m : Mid { leaf.w = 5mm } }\n\
                          structure def Root2 { sub top : TopD { m.leaf.w = 7mm } }\n";
    let (mut host, loaded) = load(SOURCE, "Root2");
    assert_value(
        "Root2.top.m.leaf.w",
        &ask(&mut host, &loaded, "Root2.top.m.leaf.w"),
        "7 mm",
    );
    assert_quiet(&mut host);
}

/// Siblings handed equal lines, one writer's unit with the same arguments,
/// each read their own writer: the lines are in content, the instances
/// they bind (`self`, the writer; a bare name, the instance the braces are
/// written on) are not, so `self.k` reads each sibling's own `k`. Asked in
/// order and in reverse, each on a fresh host, so no answer is one an
/// earlier ask left behind.
#[test]
fn siblings_handed_equal_lines_read_their_own_writers() {
    const SOURCE: &str = "structure def LeafW { param w : Length = 9mm }\n\
                          structure def Mid { sub leaf : LeafW }\n\
                          structure def Holder { param q : Length = 1mm   sub m : Mid }\n\
                          structure def Given { param k : Length = 1mm   sub h : Holder { \
                          m.leaf.w = self.k + q } }\n\
                          structure def RootP { sub a : Given { k = 2mm }   sub b : Given { k \
                          = 3mm }   sub c : Given }\n";
    let expected = [
        ("RootP.a.h.m.leaf.w", "3 mm"),
        ("RootP.b.h.m.leaf.w", "4 mm"),
        ("RootP.c.h.m.leaf.w", "2 mm"),
    ];
    for order in [
        expected.to_vec(),
        expected.iter().rev().copied().collect::<Vec<_>>(),
    ] {
        let (mut host, loaded) = load(SOURCE, "RootP");
        for (at, value) in order {
            assert_value(at, &ask(&mut host, &loaded, at), value);
        }
        assert_quiet(&mut host);
    }
}

/// A path argument's value reads a bare name at the instance its braces
/// are written on, and `self` at its writer, as any braces argument does.
/// The leaf's own default is none of the sums, so only the path's value
/// answers 3 mm.
#[test]
fn a_path_value_reads_names_where_its_braces_are_written() {
    const SOURCE: &str = "structure def LeafW { param w : Length = 9mm }\n\
                          structure def MidW { sub leaf : LeafW }\n\
                          structure def Outer2 { param k : Length = 2mm   sub mid : MidW }\n\
                          structure def Use2 { param j : Length = 1mm   sub s : Outer2 { \
                          mid.leaf.w = k + self.j } }\n";
    let (mut host, loaded) = load(SOURCE, "Use2");
    assert_value(
        "Use2.s.mid.leaf.w",
        &ask(&mut host, &loaded, "Use2.s.mid.leaf.w"),
        "3 mm",
    );
    assert_quiet(&mut host);
}

/// A parameter whose own default is `auto`, handed a value by path, is
/// given: its instance lists no unknown, and it answers the value.
#[test]
fn a_handed_value_drops_the_parameter_s_own_auto() {
    const SOURCE: &str = "structure def LeafA { param t : Length = auto }\n\
                          structure def MidA { sub leaf : LeafA }\n\
                          structure def TopA { sub m : MidA { leaf.t = 5mm } }\n";
    let (mut host, loaded) = load(SOURCE, "TopA");
    let HostAnswer::Problem(problem) = ask(&mut host, &loaded, "TopA.m.leaf/problem") else {
        panic!("`TopA.m.leaf`'s problem is answered");
    };
    assert!(
        problem.unknowns.is_empty(),
        "`t` is handed a value, so it is no unknown: {:?}",
        problem.unknowns
    );
    assert_value(
        "TopA.m.leaf.t",
        &ask(&mut host, &loaded, "TopA.m.leaf.t"),
        "5 mm",
    );
    assert_quiet(&mut host);
}

/// A `Leaf` whose own default reads its own instance, and a `MidG2` whose
/// `leaf` is guarded, beside a parameter `on` its braces' guards read.
const GUARDED: &str = "structure def Leaf { param t : Length = 3mm + 1mm   constraint t >= 1mm }\n\
                       structure def MidG2 { param has_leaf : Bool = true   param on : Bool = \
                       true   sub leaf : Leaf where has_leaf }\n";

/// A path argument under a braces guard is given where its guard holds,
/// and where it is false the parameter keeps its own default, read at its
/// own instance.
#[test]
fn a_guarded_path_argument_is_given_where_its_guard_holds() {
    let source = format!(
        "{GUARDED}structure def TopG {{ sub m : MidG2 {{ leaf.t = 5mm where on }} }}\n\
         structure def TopGoff {{ sub m : MidG2 {{ on = false   leaf.t = 5mm where on }} }}\n"
    );
    let (mut host, loaded) = load(&source, "TopG");
    assert_value(
        "TopG.m.leaf.t",
        &ask(&mut host, &loaded, "TopG.m.leaf.t"),
        "5 mm",
    );
    assert_quiet(&mut host);
    let (mut host, loaded) = load(&source, "TopGoff");
    assert_value(
        "TopGoff.m.leaf.t",
        &ask(&mut host, &loaded, "TopGoff.m.leaf.t"),
        "4 mm",
    );
    assert_quiet(&mut host);
}

/// A guard that reads an undefined parameter of the instance its braces
/// are written on leaves the parameter undefined, of that guard's class:
/// here partial, since the root's `p` has no value.
#[test]
fn an_undefined_guard_leaves_the_handed_parameter_undefined_of_its_class() {
    let source = format!(
        "{GUARDED}structure def MidF {{ param flag : Bool   sub leaf : Leaf }}\n\
         structure def TopGu {{ param p : Bool   sub m : MidF {{ flag = self.p   leaf.t = 5mm \
         where flag }} }}\n"
    );
    let (mut host, loaded) = load(&source, "TopGu");
    assert_value(
        "TopGu.m.leaf.t",
        &ask(&mut host, &loaded, "TopGu.m.leaf.t"),
        "undefined",
    );
    assert_eq!(
        ask(&mut host, &loaded, "TopGu.m.leaf/constraint[0]"),
        HostAnswer::Verdict(VerdictAnswer::Undetermined(Class::Partial)),
        "`t` is undefined of the guard's class, partial"
    );
    assert_quiet(&mut host);
}

/// One parameter written in two braces bodies, one of them under a guard:
/// no rule yet chooses, so its cell answers that it is not built.
#[test]
fn written_across_bodies_with_one_guarded_is_not_built() {
    const SOURCE: &str = "structure def LeafW { param w : Length = 3mm }\n\
                          structure def Mid { param on : Bool = true   sub leaf : LeafW { w = \
                          6mm } }\n\
                          structure def TopD3 { sub m : Mid { leaf.w = 5mm where on } }\n";
    let (mut host, loaded) = load(SOURCE, "TopD3");
    assert_eq!(
        ask(&mut host, &loaded, "TopD3.m.leaf.w"),
        HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
            Unbuilt::SeveralGuardedArguments
        )))
    );
}

/// The gap behind a handed value starts at the name its unit reads, the
/// writer's `missing`, not at the parameter it is handed to.
#[test]
fn the_gap_behind_a_handed_value_starts_where_its_unit_reads() {
    const SOURCE: &str = "structure def LeafC { param t : Length = 3mm   constraint t >= 1mm }\n\
                          structure def MidC { sub leaf : LeafC }\n\
                          structure def TopC { param missing : Length   sub m : MidC { leaf.t = \
                          self.missing } }\n";
    let (mut host, loaded) = load(SOURCE, "TopC");
    let at = path("TopC.m.leaf/constraint[0]");
    assert_eq!(
        ask(&mut host, &loaded, "TopC.m.leaf/constraint[0]"),
        HostAnswer::Verdict(VerdictAnswer::Undetermined(Class::Partial))
    );
    let gap = host
        .gap(&loaded, &at)
        .unwrap_or_else(|error| panic!("`{at}` can be asked its gap: {error}"))
        .unwrap_or_else(|| panic!("`{at}` is undetermined, so it has a gap"));
    let missing = path("TopC.missing");
    assert_eq!(
        gap.starts_at,
        [missing.steps().to_vec()],
        "the gap starts at the writer's `missing`"
    );
    assert_quiet(&mut host);
}

/// The catalogue's guarded source (`plain-value-by-path-guarded`): a path
/// through a guarded sub.
const THROUGH_GUARDED: &str = "structure def Leaf { param t : Length = auto   constraint t >= \
                               3mm   constraint t <= 9mm   pub let mass = t * 2 }\n\
                               structure def MidG { param has_leaf : Bool = true   sub leaf : \
                               Leaf where has_leaf }\n\
                               structure def TopP1 { sub m : MidG { leaf.t = 5mm } }\n\
                               structure def TopP1off { sub m : MidG { has_leaf = false   \
                               leaf.t = 5mm } }\n\
                               structure def TopP1guarded { sub m : MidG { has_leaf = false   \
                               leaf.t = 5mm where has_leaf } }\n";

fn verdict(answer: VerdictAnswer) -> HostAnswer {
    HostAnswer::Verdict(answer)
}

/// The summary's counts at `at`, summed over its groups.
fn totals(host: &mut Host, loaded: &Loaded, at: &str) -> Totals {
    match ask(host, loaded, at) {
        HostAnswer::Summary(summary) => summary.totals(),
        other => panic!("`{at}` answers a summary, not {other:?}"),
    }
}

/// The verdict on the arguments of the instance a path's braces are written
/// on judges the path: satisfied where every hop is there, violated where a
/// hop is absent, and skipped under its own false guard.
#[test]
fn the_verdict_on_arguments_judges_a_path_where_its_braces_are_written() {
    let (mut host, loaded) = load(THROUGH_GUARDED, "TopP1");
    assert_eq!(
        ask(&mut host, &loaded, "TopP1.m/arguments"),
        verdict(VerdictAnswer::Satisfied)
    );
    assert_quiet(&mut host);

    let (mut host, loaded) = load(THROUGH_GUARDED, "TopP1off");
    assert_eq!(
        ask(&mut host, &loaded, "TopP1off.m.leaf"),
        HostAnswer::Absent
    );
    assert_eq!(
        ask(&mut host, &loaded, "TopP1off.m/arguments"),
        verdict(VerdictAnswer::Violated)
    );
    assert_eq!(
        totals(&mut host, &loaded, "TopP1off/summary"),
        Totals {
            violated: 1,
            undetermined: 0,
            failed: 0
        }
    );
    assert_quiet(&mut host);

    let (mut host, loaded) = load(THROUGH_GUARDED, "TopP1guarded");
    assert_eq!(
        ask(&mut host, &loaded, "TopP1guarded.m/arguments"),
        verdict(VerdictAnswer::Satisfied)
    );
    assert_eq!(
        totals(&mut host, &loaded, "TopP1guarded/summary"),
        Totals {
            violated: 0,
            undetermined: 0,
            failed: 0
        }
    );
    assert_quiet(&mut host);
}

/// A hop whose presence is undetermined leaves the verdict undetermined.
#[test]
fn a_hop_of_undetermined_presence_leaves_the_verdict_undetermined() {
    const SOURCE: &str = "structure def Leaf { param t : Length = 3mm }\n\
                          structure def MidU { param has_leaf : Bool   sub leaf : Leaf where \
                          has_leaf }\n\
                          structure def TopU { sub m : MidU { leaf.t = 5mm } }\n";
    let (mut host, loaded) = load(SOURCE, "TopU");
    assert_eq!(
        ask(&mut host, &loaded, "TopU.m/arguments"),
        verdict(VerdictAnswer::Undetermined(Class::Other))
    );
}

/// The failure "not built yet" naming `unbuilt`, as the host answers it.
fn not_built(unbuilt: Unbuilt) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(unbuilt)))
}

/// Instances whose relation a path argument bears on, each beside an
/// unknown of its own: `TopX2.m`, given a path continuing below it; `W`,
/// whose table writes one in its sub's braces; `Up`, whose sub's definition
/// writes one.
const RELATION: &str = "structure def LeafW { param w : Length = 3mm }\n\
                        structure def Mid { sub leaf : LeafW }\n\
                        structure def MidX { param x : Length = auto   constraint x >= 1mm   \
                        sub leaf : LeafW }\n\
                        structure def TopX2 { sub m : MidX { leaf.w = 4mm } }\n\
                        structure def W { param y : Length = auto   constraint y >= 1mm   sub \
                        m : Mid { leaf.w = 4mm } }\n\
                        structure def WNoUnknown { sub m : Mid { leaf.w = 4mm } }\n\
                        structure def Up { param z : Length = auto   constraint z >= 1mm   sub \
                        w : WNoUnknown }\n";

/// The typed steps of `text`, written as a path's steps after its root:
/// `.x`, `/auto[m.leaf.t]`.
fn steps_of(text: &str) -> Vec<PathStep> {
    path(&format!("Root{text}")).steps().to_vec()
}

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

/// The problem the host answers at `at`, panicking on any other answer.
fn problem_at(host: &mut Host, loaded: &Loaded, at: &str) -> ProblemAnswer {
    match ask(host, loaded, at) {
        HostAnswer::Problem(problem) => problem,
        other => panic!("`{at}` answers a problem, not {other:?}"),
    }
}

/// Each unknown `problem` lists, by its typed steps.
fn listed(problem: &ProblemAnswer) -> Vec<Vec<PathStep>> {
    problem
        .unknowns
        .iter()
        .map(|unknown| unknown.at.clone())
        .collect()
}

/// An instance that lists an unknown of its own and is given a path that
/// continues below it lists its problem whole: the relation follows the
/// path one level at a time (leaf ψ₄ #12087), so `TopX2.m` lists the
/// handed `leaf.w` as an input, not an unknown, beside its own `x`.
#[test]
fn an_instance_given_a_path_through_it_lists_the_handed_input_beside_its_own_unknown() {
    let (mut host, loaded) = load(RELATION, "TopX2");
    let problem = problem_at(&mut host, &loaded, "TopX2.m/problem");
    assert_eq!(listed(&problem), [steps_of(".x")]);
    let relation = &problem.relation;
    let unknowns: Vec<Vec<PathStep>> = relation
        .unknowns
        .iter()
        .map(|listed| listed.unknown.typed())
        .collect();
    assert_eq!(unknowns, [steps_of(".x")], "{relation:#?}");
    let handed = Input::Handed(
        HandedPath::new(vec![name("leaf")], name("w")).expect("`leaf.w` passes through `leaf`"),
    );
    let inputs: Vec<&Input> = relation.inputs.iter().map(|given| &given.input).collect();
    assert_eq!(inputs, [&handed], "{relation:#?}");
    assert!(
        problem_at(&mut host, &loaded, "TopX2/problem")
            .unknowns
            .is_empty(),
        "`TopX2` lists no unknown of its own"
    );
    assert_quiet(&mut host);
}

/// An instance with an unknown of its own whose table, or a definition its
/// table reaches, writes a path argument lists its problem whole: `W`
/// lists `y`, `Up` lists `z`, and `Up.w`, which lists no unknown, is
/// listed as before.
#[test]
fn a_table_reaching_a_path_argument_lists_its_problem() {
    for (root, own) in [("W", ".y"), ("Up", ".z")] {
        let (mut host, loaded) = load(RELATION, root);
        let problem = problem_at(&mut host, &loaded, &format!("{root}/problem"));
        assert_eq!(listed(&problem), [steps_of(own)], "`{root}`");
        assert_quiet(&mut host);
    }
    let (mut host, loaded) = load(RELATION, "Up");
    assert!(
        problem_at(&mut host, &loaded, "Up.w/problem")
            .unknowns
            .is_empty(),
        "`Up.w` lists no unknown"
    );
}

/// An `auto` written by path is an unknown of its writer: the writer's
/// problem lists it at its site. The parameter it is written for reads the
/// writer's cell, so it answers what that cell answers.
#[test]
fn an_auto_written_by_path_is_listed_by_its_writer_s_problem() {
    const SOURCE: &str = "structure def LeafT { param t : Length = 3mm   constraint t >= 1mm }\n\
                          structure def MidT { sub leaf : LeafT }\n\
                          structure def TopAuto { sub m : MidT { leaf.t = auto } }\n";
    let (mut host, loaded) = load(SOURCE, "TopAuto");
    let problem = problem_at(&mut host, &loaded, "TopAuto/problem");
    assert_eq!(listed(&problem), [steps_of("/auto[m.leaf.t]")]);
    let claim = ask(&mut host, &loaded, "TopAuto/auto[m.leaf.t]");
    assert_ne!(claim, HostAnswer::Absent);
    assert_eq!(ask(&mut host, &loaded, "TopAuto.m.leaf.t"), claim);
}

/// The catalogue's path entries have no unknown in a writer or an instance
/// in between, so no problem of theirs is refused, and the final receiver
/// of a handed value lists no unknown for it.
#[test]
fn entries_with_no_unknown_on_the_way_refuse_nothing() {
    const USE_PATH: &str = "structure def LeafW { param w : Length = 3mm }\n\
                            structure def MidW { sub leaf : LeafW }\n\
                            structure def Outer { sub mid : MidW }\n\
                            structure def UsePath { sub s : Outer { mid.leaf.w = 7mm } }\n";
    const WRITTEN_TWICE: &str = "structure def Leaf { param t : Length = auto   constraint t \
                                 >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }\n\
                                 structure def Mid5 { sub leaf : Leaf { t = 5mm } }\n\
                                 structure def TopS4 { sub m : Mid5 { leaf.t = 4mm } }\n";
    for (source, root, problems) in [
        (
            THROUGH_GUARDED,
            "TopP1",
            &["TopP1", "TopP1.m", "TopP1.m.leaf"][..],
        ),
        (
            WRITTEN_TWICE,
            "TopS4",
            &["TopS4", "TopS4.m", "TopS4.m.leaf"][..],
        ),
        (
            USE_PATH,
            "UsePath",
            &[
                "UsePath",
                "UsePath.s",
                "UsePath.s.mid",
                "UsePath.s.mid.leaf",
            ][..],
        ),
    ] {
        let (mut host, loaded) = load(source, root);
        for at in problems {
            let HostAnswer::Problem(problem) = ask(&mut host, &loaded, &format!("{at}/problem"))
            else {
                panic!("`{at}`'s problem is listed");
            };
            assert!(
                problem.unknowns.is_empty(),
                "`{at}` lists no unknown: {:?}",
                problem.unknowns
            );
        }
        assert_quiet(&mut host);
    }
}

/// The claim entry's source (leaf ψ₄ #12087), with `TopOne` added, which
/// writes the one-name `auto` a claim is compared with.
const CLAIM_BY_PATH: &str = concat!(
    include_str!("../corpus/solve-claims/claim-by-path-lets-a-container-decide-at-any-depth.ri"),
    "\nstructure def TopOne { sub p : Leaf { t = auto } }\n"
);

/// A claim is a cell of its writer at `/auto[m.leaf.t]`, an unknown as a
/// one-name `auto` is: on a host with no solve kinds it answers what
/// `TopOne/auto[p.t]` answers. The leaf's parameter reads it there, never a
/// decision of its own, and the leaf's problem lists no unknown; the
/// instance in between declares no cell for it.
#[test]
fn a_claim_is_a_cell_of_its_writer_that_the_leaf_reads() {
    let (mut host, loaded) = load(CLAIM_BY_PATH, "TopOne");
    let one_name = ask(&mut host, &loaded, "TopOne/auto[p.t]");
    assert_ne!(one_name, HostAnswer::Absent, "a one-name `auto` is a cell");

    let (mut host, loaded) = load(CLAIM_BY_PATH, "Top");
    assert_eq!(ask(&mut host, &loaded, "Top/auto[m.leaf.t]"), one_name);
    assert_eq!(
        ask(&mut host, &loaded, "Top.m.leaf.t"),
        one_name,
        "the leaf's `t` reads the claimer's cell"
    );
    assert_eq!(
        ask(&mut host, &loaded, "Top.m/auto[leaf.t]"),
        HostAnswer::Absent,
        "`Mid` declares no cell for a claim passing through it"
    );
    let HostAnswer::Problem(leaf) = ask(&mut host, &loaded, "Top.m.leaf/problem") else {
        panic!("`Top.m.leaf`'s problem is listed");
    };
    assert!(
        leaf.unknowns.is_empty(),
        "the leaf decides nothing for a claimed parameter: {:?}",
        leaf.unknowns
    );
}

/// A claim is present only where each hop of its path is and its own
/// braces guard holds: `TopG1off`'s hop `leaf` is absent, and
/// `TopG1guarded`'s claim is written under `has_leaf`, which is false.
#[test]
fn a_claim_is_present_where_its_hops_and_its_own_guard_hold() {
    const SOURCE: &str = include_str!("../corpus/solve-claims/claim-through-a-guarded-sub.ri");
    for (root, present) in [
        ("TopG1", true),
        ("TopG1off", false),
        ("TopG1guarded", false),
    ] {
        let (mut host, loaded) = load(SOURCE, root);
        let at = format!("{root}/auto[m.leaf.t]");
        let answer = ask(&mut host, &loaded, &at);
        assert_eq!(answer != HostAnswer::Absent, present, "`{at}`: {answer:?}");
    }
}

/// Of `leaf.t = 5mm   leaf.t = auto` in one braces body the first holds:
/// the leaf reads 5 mm, and the `auto`, which holds for nothing, is no
/// cell.
#[test]
fn a_claim_that_does_not_hold_is_no_cell() {
    const SOURCE: &str = include_str!(
        "../corpus/solve-claims/two-assignments-in-one-braces-body-warn-and-the-first-wins-auto.ri"
    );
    let (mut host, loaded) = load(SOURCE, "TwoAuto");
    assert_value(
        "TwoAuto.m.leaf.t",
        &ask(&mut host, &loaded, "TwoAuto.m.leaf.t"),
        "5 mm",
    );
    assert_eq!(
        ask(&mut host, &loaded, "TwoAuto/auto[m.leaf.t]"),
        HostAnswer::Absent
    );
}

/// The one case left refused (#13092): a parameter whose own default is
/// `auto`, handed an argument by path under a guard. While the guard is
/// false the leaf keeps its own unknown, given under a guard cell of an
/// instance above it, which no problem can name.
#[test]
fn an_auto_parameter_handed_a_guarded_argument_refuses_its_problem() {
    const SOURCE: &str = "structure def Leaf { param t : Length = auto  constraint t >= 3mm }\n\
                          structure def Mid { sub leaf : Leaf }\n\
                          structure def TopF { param flag : Bool = false  sub m : Mid { leaf.t \
                          = 5mm where flag } }\n";
    let (mut host, loaded) = load(SOURCE, "TopF");
    assert_eq!(
        ask(&mut host, &loaded, "TopF.m.leaf/problem"),
        not_built(Unbuilt::GuardedHandedArgumentToAutoParameter)
    );
}
