//! A `connect`, as a host sees it (docs/prds/instances-on-the-core.md
//! section 5.2, design Part 10): its compatibility verdict numbered among
//! the instance's constraints, the connector sub a typed connect declares at
//! `/connect[k]`, that connector's `auto` parameters as unknowns of the
//! declarer, a connect written in a sub's braces, and the ends a compile
//! refuses.

use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, DiagnosticCode, PathName, PathStep};
use reify_eval_instances::{HostAnswer, MemberKinds};

use crate::ordered_answers::{
    answers, assert_in_both_orders, candidates, mm, satisfied, summary_totals, violated,
};
use crate::scenario_builders::compiled_with_errors;

const PART: &str = "trait T {}\n\
                    structure def Part { port o : out T {}  port i : in T {}  port i2 : in T {} \
                    }\n";

/// Each connect's verdict is a constraint of its declarer, numbered in table
/// order among the plain constraints; a direction mismatch is a violated
/// verdict, never a compile error.
#[test]
fn connect_compatibility_is_a_verdict_numbered_among_the_constraints() {
    let source = format!(
        "{PART}structure def Asm {{\n    param x : Length = 1mm\n    sub a : Part\n    sub b : \
         Part\n    constraint x > 2mm\n    connect a.o -> b.i\n    connect b.i -> a.i2\n    \
         constraint x < 5mm\n}}\n"
    );
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm/constraint[0]", violated()),
            ("Asm/constraint[1]", satisfied()),
            ("Asm/constraint[2]", violated()),
            ("Asm/constraint[3]", satisfied()),
            ("Asm/constraint[4]", HostAnswer::Absent),
        ],
    );
}

const HOSE: &str = "structure def Hose { param len : Length = 1mm  constraint len >= 2mm }\n";

/// A typed connect declares its connector, an instance of the connector's
/// definition with the arguments its declarer wrote, at `/connect[k]`; a
/// connect with no type declares nothing there.
#[test]
fn a_typed_connect_declares_its_connector_sub_at_connect_k() {
    let source = format!(
        "{PART}{HOSE}structure def Asm {{\n    sub a : Part\n    sub b : Part\n    connect a.o \
         -> b.i : Hose {{ len = 3mm }}\n    connect b.o -> a.i\n}}\n"
    );
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm/connect[0]", HostAnswer::Present),
            ("Asm/connect[0].len", HostAnswer::Value(mm(3.0))),
            ("Asm/connect[0]/constraint[0]", satisfied()),
            ("Asm/constraint[0]", satisfied()),
            ("Asm/constraint[1]", satisfied()),
            ("Asm/connect[1]", HostAnswer::Absent),
        ],
    );
    for asked in [
        &["Asm/summary"][..],
        &["Asm/connect[0].len", "Asm/summary"][..],
    ] {
        let answered = answers(&source, "Asm", &MemberKinds::built(), None, asked);
        let totals = summary_totals(answered.last().expect("the summary is asked"));
        assert_eq!(totals.violated, 0, "asked {asked:?}: {totals:?}");
    }
}

fn connector_site(k: u64, parameter: &str) -> AutoSite {
    AutoSite::new(
        AutoAnchor::Connect(k),
        vec![AutoSiteSegment::Argument(
            PathName::new(parameter).expect("an identifier"),
        )],
    )
    .expect("one segment")
}

/// A connector parameter written `auto` is an unknown of the instance that
/// declares the connect, at `/auto[connect[k].p]`: its `problem` lists the
/// unknown and the connector as a child, and the solve decides it under the
/// connector's own constraint.
#[test]
fn a_connector_parameter_written_auto_is_an_unknown_of_the_declarer() {
    let source = format!(
        "{PART}{HOSE}structure def Asm {{\n    sub a : Part\n    sub b : Part\n    connect a.o \
         -> b.i : Hose {{ len = auto }}\n}}\n"
    );
    let solving = candidates(&[("Asm/auto[connect[0].len]", &[mm(1.0), mm(4.0)])]);
    let kinds = MemberKinds::built().with_test_solver();

    let answered = answers(&source, "Asm", &kinds, Some(&solving), &["Asm/problem"]);
    let HostAnswer::Problem(problem) = &answered[0] else {
        panic!("Asm's problem is listed, not {:?}", answered[0]);
    };
    let unknown_at = vec![PathStep::Auto(connector_site(0, "len"))];
    assert!(
        problem
            .unknowns
            .iter()
            .any(|unknown| unknown.at == unknown_at),
        "the connector's `len` is Asm's unknown: {:?}",
        problem.unknowns
    );
    let children: Vec<&[PathStep]> = problem
        .children
        .iter()
        .map(|child| child.at.as_slice())
        .collect();
    assert!(
        children.contains(&&[PathStep::Connect(0)][..]),
        "the connector is a child of Asm's problem: {children:?}"
    );

    assert_in_both_orders(
        &source,
        "Asm",
        &kinds,
        Some(&solving),
        &[
            ("Asm/auto[connect[0].len]", HostAnswer::Value(mm(4.0))),
            ("Asm/connect[0].len", HostAnswer::Value(mm(4.0))),
        ],
    );
}

const MOTOR: &str = "trait T {}\n\
                     structure def Gear { port input : in T {} }\n\
                     structure def Coupler { param k : Length = 1mm }\n\
                     structure def Motor { port shaft : out T {}  sub g : Gear }\n\
                     structure def Other { port p : in T {} }\n";

/// A connect written in a sub's braces joins ports of the sub's instance or
/// of its subs: its verdict and its connector are the sub's, below
/// `/braces`. An end reached through the writer, `self`, names a sibling,
/// and is refused.
#[test]
fn a_connect_in_braces_joins_ports_of_the_sub_or_its_subs() {
    let source = format!(
        "{MOTOR}structure def Asm {{\n    sub m : Motor {{ connect shaft -> g.input }}\n    sub \
         n : Motor {{ connect shaft -> g.input : Coupler }}\n}}\n"
    );
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm.m/braces/constraint[0]", satisfied()),
            ("Asm.m/braces/connect[0]", HostAnswer::Absent),
            ("Asm.n/braces/constraint[0]", satisfied()),
            ("Asm.n/braces/connect[0]", HostAnswer::Present),
            ("Asm.n/braces/connect[0].k", HostAnswer::Value(mm(1.0))),
        ],
    );

    let sibling = format!(
        "{MOTOR}structure def Asm {{\n    sub other : Other\n    sub m : Motor {{ connect shaft \
         -> self.other.p }}\n}}\n"
    );
    let (_, errors) = compiled_with_errors(&sibling);
    let codes: Vec<Option<DiagnosticCode>> = errors.iter().map(|error| error.code).collect();
    assert_eq!(
        codes,
        [Some(DiagnosticCode::ConnectEndOutsideDeclarer)],
        "{errors:?}"
    );
}

/// An end whose root names no member of the declarer is reported.
#[test]
fn a_connect_end_naming_nothing_is_reported() {
    let source =
        format!("{PART}structure def Asm {{\n    sub b : Part\n    connect nothere.p -> b.i\n}}\n");
    let (_, errors) = compiled_with_errors(&source);
    let codes: Vec<Option<DiagnosticCode>> = errors.iter().map(|error| error.code).collect();
    assert_eq!(
        codes,
        [Some(DiagnosticCode::StructureMemberNotFound)],
        "{errors:?}"
    );
}
