//! A path argument on the new engine (docs/prds/solve-on-the-core.md leaf
//! ψ₃, #12085): a plain value written in a sub's braces by a path through
//! subs (`m.leaf.w = 4mm`) is carried down to the instance it names, read
//! where its braces' rule reads names, and an instance given one differs in
//! content from one given none (scenario P1).

use reify_eval_instances::{
    AnswerFailure, Class, Host, HostAnswer, InstanceFailure, Loaded, MemberKinds, Settings, Totals,
    Unbuilt, VerdictAnswer,
};

use crate::debug_mode::assert_quiet;
use crate::expected_value;
use crate::scenario_builders::{compiled, in_entry, path};
use crate::value_match::value_mismatch;

/// The instance kind, whose body runs once per instance node the core
/// makes: two instances it shares are one node, and run it once.
const INSTANCE: &str = "instances.instance";

/// Scenario P1's source: `Holder`'s `m` has one writer and the same own
/// arguments under `Given` and `Bare`, and differs only by the path
/// argument `Given` writes for it.
const P1: &str = "structure def LeafW { param w : Length = 3mm }\n\
                  structure def Mid { sub leaf : LeafW }\n\
                  structure def Holder { sub m : Mid }\n\
                  structure def Given { sub h : Holder { m.leaf.w = 4mm } }\n\
                  structure def Bare { sub h : Holder }\n\
                  structure def Root { sub a : Given  sub b : Given  sub c : Bare }\n";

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

/// The instance bodies asking `at` runs, on `host` as it stands.
fn instance_runs(host: &mut Host, loaded: &Loaded, at: &str) -> u64 {
    let before = host.body_runs();
    let _ = ask(host, loaded, at);
    host.body_runs().since(&before).of_kind(INSTANCE)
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

    let (mut host, loaded) = load(P1, "Root");
    let _ = ask(&mut host, &loaded, "Root.a.h.m/summary");
    // `Root.c` and `Root.c.h` differ from `Root.a`'s for reasons of their
    // own, so they are asked first, by presence, which runs no summary
    // below them: only `m` is left to share or not.
    assert_eq!(ask(&mut host, &loaded, "Root.c.h"), HostAnswer::Present);
    let runs = instance_runs(&mut host, &loaded, "Root.c.h.m/summary");
    assert!(
        runs >= 1,
        "`Root.c.h.m`, given no path argument, is no node `Root.a.h.m` made: {runs} instance \
         bodies ran for it"
    );

    let (mut host, loaded) = load(P1, "Root");
    let first = instance_runs(&mut host, &loaded, "Root.a.h.m/summary");
    assert!(first >= 1, "the first ask runs instance bodies");
    let runs = instance_runs(&mut host, &loaded, "Root.b.h.m/summary");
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
    assert_value("TopG.m.leaf.t", &ask(&mut host, &loaded, "TopG.m.leaf.t"), "5 mm");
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
    assert_eq!(ask(&mut host, &loaded, "TopP1off.m.leaf"), HostAnswer::Absent);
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
