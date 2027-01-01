//! What each source of a definition's table reaches directly one level
//! below (specification 1, "Reads directly"; introduced by #13160): what
//! its value comes into without passing through another unknown a solve
//! decides, and nothing it reaches only through one.

use reify_core::{CallChain, DefinitionName, InstancePath, PathStep};

use super::DirectRoutes;
use crate::affect_sources::Sources;
use crate::affects_test_support::{
    accepted, affects, affects_handed, braces_affects, handed_path, name, writer,
};
use crate::table_affects::{BelowDirectly, ReachedDirectly, Source, TableAffects};

/// `Beam` decides its own `k` from its `len`, so what reads `k` reads
/// `len`'s source only through that solve; `Counter` is the same of an
/// `Int`.
const DEFINITIONS: &str = "structure def Beam { param len : Length   param k : Length = auto   \
                           constraint k == 100mm - len }\n\
                           structure def Leaf { param t : Length = 1mm   param s : Length = 1mm   \
                           constraint t + s <= 200mm }\n\
                           structure def Mid { sub leaf : Leaf }\n\
                           structure def Counter { param from : Int   param k : Int = auto   \
                           constraint k == from }\n\
                           structure def Bolt { param d : Length = 1mm }\n\
                           structure def Bolted { param b : Bolt   constraint b.d <= 9mm }\n\
                           structure def Named { param t : Length = 1mm   param s : Length = 1mm   \
                           param x : Length = 1mm   constraint t + s + x <= 200mm }\n";

/// `Top` with an unknown `u` a `Beam` is given as its `len`, and `rest`.
fn top(rest: &str) -> String {
    format!(
        "{DEFINITIONS}structure def Top {{ let u : Length = auto   sub a : Beam {{ len = self.u \
         }}   {rest} }}\n"
    )
}

fn member(text: &str) -> Source {
    Source::Member(name(text))
}

fn handed(text: &str) -> Source {
    Source::Handed(handed_path(text))
}

/// The unknown at the site `text` (`p.t`).
fn auto(text: &str) -> Source {
    let at: InstancePath = format!("Top/auto[{text}]")
        .parse()
        .unwrap_or_else(|error| panic!("`{text}` is a site: {error}"));
    match at.steps() {
        [PathStep::Auto(site)] => Source::Auto(site.clone()),
        other => panic!("`{text}` names one site, not {other:?}"),
    }
}

fn step(text: &str) -> PathStep {
    PathStep::Member(name(text))
}

/// The instance at `steps`, reached through `inputs`.
fn through(steps: &[PathStep], inputs: &[Source]) -> BelowDirectly {
    BelowDirectly {
        steps: steps.to_vec(),
        reached: ReachedDirectly::Inputs(inputs.to_vec()),
    }
}

fn whole(steps: &[PathStep]) -> BelowDirectly {
    BelowDirectly {
        steps: steps.to_vec(),
        reached: ReachedDirectly::Whole,
    }
}

/// `a`, which every [`top`] gives `u` as its `len`.
fn the_beam() -> BelowDirectly {
    through(&[step("a")], &[member("len")])
}

/// Asserts that `source`, which `affects` holds, reaches directly exactly
/// `expected`, and that each instance of `only_through_a_solve` is one it
/// reaches by some other route and not directly, so that what is missing
/// from the one is what a solve stands between.
fn assert_directly(
    affects: &TableAffects,
    source: &Source,
    expected: &[BelowDirectly],
    only_through_a_solve: &[&[PathStep]],
) {
    let reach = affects
        .of(source)
        .unwrap_or_else(|| panic!("the table holds no source {source:?}"));
    assert_eq!(affects.directly_of(source), expected, "{source:?}");
    for steps in only_through_a_solve {
        assert!(
            reach.below.iter().any(|below| below.steps == *steps),
            "{source:?} reaches {steps:?} by some route: {reach:#?}"
        );
        assert!(
            expected.iter().all(|below| below.steps != *steps),
            "{steps:?} is expected to be reached only through a solve"
        );
    }
}

/// An argument by name, one by path, and a made value's each reach the
/// input they are written for from what they read past no solve: `t`, given
/// `a`'s `k`, is reached by nothing here, though `u` affects it.
#[test]
fn a_source_reaches_directly_only_the_inputs_it_comes_into_past_no_solve() {
    let output = accepted(&top(
        "param v : Length = 1mm   sub p : Leaf { t = self.a.k   s = self.v }   \
         sub m : Mid { leaf.t = self.a.k   leaf.s = self.u }   \
         let d = Leaf(t: self.a.k, s: self.u)",
    ));
    let made = PathStep::Made(CallChain::new(vec![0]).expect("a chain"));
    let affects = affects(&output, "Top");
    assert_directly(
        affects,
        &member("v"),
        &[through(&[step("p")], &[member("s")])],
        &[],
    );
    assert_directly(
        affects,
        &member("u"),
        &[
            the_beam(),
            through(&[step("m")], &[handed("leaf.s")]),
            through(&[step("d"), made], &[member("s")]),
        ],
        &[&[step("p")]],
    );
}

/// An argument's guard decides its parameter's value, by name and by path.
#[test]
fn a_source_an_argument_s_guard_reads_reaches_what_the_argument_is_for() {
    let output = accepted(&top("sub p : Leaf { t = 2mm where self.u > 1mm }   \
         sub m : Mid { leaf.t = 2mm where self.u > 1mm }   \
         sub q : Leaf { t = 2mm where self.a.k > 1mm }   \
         sub n : Mid { leaf.t = 2mm where self.a.k > 1mm }"));
    assert_directly(
        affects(&output, "Top"),
        &member("u"),
        &[
            the_beam(),
            through(&[step("p")], &[member("t")]),
            through(&[step("m")], &[handed("leaf.t")]),
        ],
        &[&[step("q")], &[step("n")]],
    );
}

/// What decides whether an instance exists, its own guard or a list's
/// count, reaches it whole, whatever it is given besides; through a solve
/// it is not listed.
#[test]
fn a_source_that_decides_an_instance_exists_reaches_it_whole() {
    let output = accepted(&top("sub r : Leaf where self.u > 1mm { t = self.u }   \
         sub q : Leaf where self.a.k > 1mm"));
    assert_directly(
        affects(&output, "Top"),
        &member("u"),
        &[the_beam(), whole(&[step("r")])],
        &[&[step("q")]],
    );
    let output = accepted(&format!(
        "{DEFINITIONS}structure def Top {{ let n : Int = auto   sub c : Counter {{ from = self.n }}   \
         sub xs : List<Leaf>   constraint xs.count == n   \
         sub ys : List<Leaf>   constraint ys.count == self.c.k }}\n"
    ));
    assert_directly(
        affects(&output, "Top"),
        &member("n"),
        &[
            through(&[step("c")], &[member("from")]),
            whole(&[step("xs")]),
        ],
        &[&[step("ys")]],
    );
}

/// An `auto` is the value of what it is written for: as the whole argument,
/// by name and by path, and inside a constructor's call the argument is.
#[test]
fn a_written_auto_reaches_the_input_it_is_written_for() {
    let output = accepted(&top(
        "sub p : Leaf { t = auto }   sub m : Mid { leaf.t = auto }   \
         sub q = Bolted(b: Bolt(d: auto))",
    ));
    let affects = affects(&output, "Top");
    for (site, sub, input) in [
        ("p.t", "p", member("t")),
        ("m.leaf.t", "m", handed("leaf.t")),
        ("q.b#0.d", "q", member("b")),
    ] {
        assert_directly(
            affects,
            &auto(site),
            &[through(&[step(sub)], &[input])],
            &[],
        );
    }
}

/// A name the braces of an instance read reaches it by that name, which is
/// no parameter of the same name: `b`'s own `x` is given nothing. A name
/// that reads another solve's answer, `w`, is not reached. The braces' own
/// table records nothing: it holds no instance below.
#[test]
fn a_source_of_a_name_the_braces_read_reaches_them_by_that_name() {
    let output = accepted(&top("let w = self.a.k   let x = self.u * 2   \
         sub b : Named { constraint t >= self.w - 200mm   constraint s <= self.x }"));
    let own = affects(&output, "Top");
    assert_directly(
        own,
        &member("u"),
        &[
            the_beam(),
            through(&[step("b")], &[Source::Writer(writer("x"))]),
        ],
        &[],
    );
    let braces = braces_affects(&output, "Top", "b");
    assert!(
        braces.of(&Source::Writer(writer("x"))).is_some(),
        "the braces read `x`: {braces:#?}"
    );
    for held in &braces.sources {
        assert!(held.directly.is_empty(), "{held:#?}");
    }
}

/// A path handed on reaches the sub it passes through by the path it
/// continues as there, or the parameter it ends at.
#[test]
fn a_handed_path_reaches_the_sub_it_passes_through_by_what_is_left_of_it() {
    let output = accepted(&format!(
        "{DEFINITIONS}structure def Hold {{ sub m : Mid }}\n\
         structure def Top {{ sub h : Hold {{ m.leaf.t = 2mm }} }}\n"
    ));
    assert_directly(
        affects(&output, "Hold"),
        &handed("m.leaf.t"),
        &[through(&[step("m")], &[handed("leaf.t")])],
        &[],
    );
    assert_directly(
        affects(&output, "Mid"),
        &handed("leaf.t"),
        &[through(&[step("leaf")], &[member("t")])],
        &[],
    );
}

/// Under a guard a handed path replaces nothing, so the argument the
/// definition writes counts beside it; under none the argument decides
/// nothing, and what it reads reaches nothing.
#[test]
fn an_argument_counts_beside_a_handed_path_only_where_the_path_does_not_replace_it() {
    let output = accepted(&format!(
        "{DEFINITIONS}structure def Gives {{ param on : Bool = true   param y : Length = 1mm   \
         sub leaf : Leaf {{ t = self.y }} }}\n\
         structure def TopGuarded {{ sub m : Gives {{ leaf.t = 2mm where on }} }}\n\
         structure def TopPlain {{ sub m : Gives {{ leaf.t = 2mm }} }}\n"
    ));
    let at_t = [through(&[step("leaf")], &[member("t")])];
    for (guarded, by_the_argument) in [(true, &at_t[..]), (false, &[])] {
        let affects = affects_handed(&output, "Gives", &[("leaf.t", guarded)]);
        assert_directly(affects, &handed("leaf.t"), &at_t, &[]);
        assert_directly(affects, &member("y"), by_the_argument, &[]);
    }
}

/// A sub declared in both arms of a `where` is one instance below: what
/// either arm gives it is listed once, together, and the guard that picks
/// the arm reaches it whole.
#[test]
fn a_sub_declared_in_two_arms_is_listed_once() {
    let output = accepted(&top("param on : Bool = true   \
         where on { sub p : Leaf { t = self.u } } else { sub p : Leaf { s = self.u   t = self.u \
         } }"));
    let affects = affects(&output, "Top");
    assert_directly(
        affects,
        &member("u"),
        &[
            the_beam(),
            through(&[step("p")], &[member("s"), member("t")]),
        ],
        &[],
    );
    assert_directly(affects, &member("on"), &[whole(&[step("p")])], &[]);
}

/// An instance is given no input named by an `auto`, so recording one names
/// the definition, the instance below and the input there, and not where a
/// problem reads the record.
#[test]
#[should_panic(expected = "gives the instance below at [Member(PathName(\"p\"))]")]
fn an_auto_recorded_as_what_an_instance_is_given_panics_naming_the_instance() {
    let mut routes = DirectRoutes { below: Vec::new() };
    routes.at(vec![step("p")]).comes_in_by(
        &DefinitionName::new(None, name("Top")),
        auto("p.t"),
        Sources::from([member("u")]),
    );
}
