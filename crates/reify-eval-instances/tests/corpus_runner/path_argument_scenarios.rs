//! A path argument on the new engine (docs/prds/solve-on-the-core.md leaf
//! ψ₃, #12085): a plain value written in a sub's braces by a path through
//! subs (`m.leaf.w = 4mm`) is carried down to the instance it names, read
//! where its braces' rule reads names, and an instance given one differs in
//! content from one given none (scenario P1).

use reify_eval_instances::{Host, HostAnswer, Loaded, MemberKinds, Settings};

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
