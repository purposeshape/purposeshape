//! A `connect`, as a host sees it (docs/prds/instances-on-the-core.md
//! section 5.2, design Part 10): its compatibility verdict numbered among
//! the instance's constraints, the connector sub a typed connect declares at
//! `/connect[k]`, that connector's `auto` parameters as unknowns of the
//! declarer, a connect written in a sub's braces and read against the sub's
//! names, and the ends a compile refuses: one that names nothing, one
//! reached through the writer, one that names a place, or a member of one,
//! that is no port, and one that names no one place of its sub. A sub
//! written in several arms is an end through any arm that declares the
//! port.

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, Diagnostic, DiagnosticCode, PathName, PathStep,
};
use reify_eval_instances::{HostAnswer, MemberKinds};

use crate::ordered_answers::{
    answers, assert_in_both_orders, candidates, mm, satisfied, summary_totals, violated,
};
use crate::scenario_builders::compiled_with_errors;
use crate::solving::solve_kinds;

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
    let (_, errors) = compiled_with_errors(&source);
    assert!(errors.is_empty(), "{errors:?}");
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
    let kinds = solve_kinds();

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

fn error_codes(errors: &[Diagnostic]) -> Vec<Option<DiagnosticCode>> {
    errors.iter().map(|error| error.code).collect()
}

/// An end written in a sub's braces is read against the sub's names: a
/// sibling of the sub named bare is no member there, and the message says
/// whose names it was read against; a `let` of the braces is a value held in
/// a cell of the sub's instance.
#[test]
fn a_braces_end_is_read_against_the_subs_names() {
    let sibling = format!(
        "{MOTOR}structure def Asm {{\n    sub other : Other\n    sub m : Motor {{ connect shaft \
         -> other.p }}\n}}\n"
    );
    let (_, errors) = compiled_with_errors(&sibling);
    assert_eq!(
        error_codes(&errors),
        [Some(DiagnosticCode::StructureMemberNotFound)],
        "{errors:?}"
    );
    let message = &errors[0].message;
    assert!(
        ["`m`", "`other`", "`Motor`"]
            .iter()
            .all(|named| message.contains(named))
            && !message.contains("`Asm`"),
        "the message names the sub, the end's root and the sub's definition, not the writer: \
         {message}"
    );

    let braces_let = format!(
        "{MOTOR}structure def Asm {{\n    sub m : Motor {{ let mylet : Length = 1mm  connect \
         mylet -> shaft }}\n}}\n"
    );
    let (_, errors) = compiled_with_errors(&braces_let);
    assert_eq!(
        error_codes(&errors),
        [Some(DiagnosticCode::ConnectEndNotAPlace)],
        "{errors:?}"
    );
}

/// An end whose root names no member of the declarer, or whose port the
/// sub's definition lacks, is reported; the second names the sub's
/// definition and the missing member.
#[test]
fn a_connect_end_naming_nothing_is_reported() {
    let cases = [
        (
            "a root that names no member",
            format!(
                "{PART}structure def Asm {{\n    sub b : Part\n    connect nothere.p -> b.i\n}}\n"
            ),
        ),
        (
            "a port the sub's definition lacks",
            format!(
                "{PART}structure def Asm {{\n    sub a : Part\n    sub b : Part\n    connect \
                 a.nope -> b.i\n}}\n"
            ),
        ),
    ];
    for (label, source) in &cases {
        let (_, errors) = compiled_with_errors(source);
        assert_eq!(
            error_codes(&errors),
            [Some(DiagnosticCode::StructureMemberNotFound)],
            "{label}: {errors:?}"
        );
    }

    let (_, errors) = compiled_with_errors(&cases[1].1);
    let message = &errors[0].message;
    assert!(
        message.contains("Part") && message.contains("nope"),
        "the message names the sub's definition and the missing port: {message}"
    );
}

const KEYED: &str = "    sub ks : Keyed<Part> {\n        \"a\" => {}\n    }\n";

/// An end that names a place, or a member of one, that is no port is
/// refused: a sub or element written without its port, a member of an own
/// port, a sub or cell of a sub's definition, an end of no port's shape, and
/// an end that names no one place of its sub.
#[test]
fn a_connect_end_that_names_no_port_is_refused() {
    let cases = [
        (
            "a bare sub",
            format!(
                "{PART}structure def Asm {{\n    sub a : Part\n    sub b : Part\n    connect a -> \
                 b.i\n}}\n"
            ),
        ),
        (
            "a bare sub through self",
            format!(
                "{PART}structure def Asm {{\n    sub a : Part\n    sub b : Part\n    connect \
                 self.a -> b.i\n}}\n"
            ),
        ),
        (
            "an element written with no port",
            format!(
                "{PART}structure def Asm {{\n    sub ps : List<Part>\n    constraint ps.count == \
                 2\n    sub b : Part\n    connect ps[0] -> b.i\n}}\n"
            ),
        ),
        (
            "a member of an own port",
            format!(
                "{PART}structure def Asm {{\n    port mine : in T {{ param x : Length = 1mm }}\n    \
                 sub b : Part\n    connect mine.x -> b.i\n}}\n"
            ),
        ),
        (
            "a sub of a sub's definition",
            format!(
                "{MOTOR}structure def Asm {{\n    sub m : Motor\n    sub o : Other\n    connect \
                 m.g -> o.p\n}}\n"
            ),
        ),
        (
            "a cell of a sub's definition",
            format!(
                "{MOTOR}structure def Asm {{\n    sub c : Coupler\n    sub o : Other\n    connect \
                 c.k -> o.p\n}}\n"
            ),
        ),
        (
            "in a sub's braces, a sub of the sub's definition",
            format!(
                "{MOTOR}structure def Asm {{\n    sub m : Motor {{ connect g -> shaft }}\n}}\n"
            ),
        ),
        (
            "a port of a sub's sub",
            format!(
                "{MOTOR}structure def Asm {{\n    sub m : Motor\n    sub o : Other\n    connect \
                 m.g.input -> o.p\n}}\n"
            ),
        ),
        (
            "a call",
            format!(
                "{PART}structure def Asm {{\n    sub b : Part\n    connect f(1mm) -> b.i\n}}\n"
            ),
        ),
        (
            "a literal",
            format!("{PART}structure def Asm {{\n    sub b : Part\n    connect 3 -> b.i\n}}\n"),
        ),
        (
            "an element whose index is no literal",
            format!(
                "{PART}structure def Asm {{\n    sub ps : List<Part>\n    constraint ps.count == \
                 2\n    sub b : Part\n    connect ps[1 - 1].o -> b.i\n}}\n"
            ),
        ),
        (
            "an element of an own port",
            format!(
                "{PART}structure def Asm {{\n    port mine : in T {{}}\n    sub b : Part\n    \
                 connect mine[0] -> b.i\n}}\n"
            ),
        ),
        (
            "an element of a single sub",
            format!(
                "{PART}structure def Asm {{\n    sub a : Part\n    sub b : Part\n    connect \
                 a[0].o -> b.i\n}}\n"
            ),
        ),
        (
            "a list written with no element",
            format!(
                "{PART}structure def Asm {{\n    sub ps : List<Part>\n    constraint ps.count == \
                 2\n    sub b : Part\n    connect ps.o -> b.i\n}}\n"
            ),
        ),
        (
            "a key on a list",
            format!(
                "{PART}structure def Asm {{\n    sub ps : List<Part>\n    constraint ps.count == \
                 2\n    sub b : Part\n    connect ps[\"k\"].o -> b.i\n}}\n"
            ),
        ),
        (
            "a position on a keyed sub",
            format!(
                "{PART}structure def Asm {{\n{KEYED}    sub b : Part\n    connect ks[0].o -> \
                 b.i\n}}\n"
            ),
        ),
        (
            "a key the keyed sub does not write",
            format!(
                "{PART}structure def Asm {{\n{KEYED}    sub b : Part\n    connect ks[\"zz\"].o -> \
                 b.i\n}}\n"
            ),
        ),
    ];
    for (label, source) in &cases {
        let (_, errors) = compiled_with_errors(source);
        assert_eq!(
            error_codes(&errors),
            [Some(DiagnosticCode::ConnectEndNotAPort)],
            "{label}: {errors:?}"
        );
    }
}

/// An element of a collection, named as the collection names its elements,
/// is an end: a list's by position and a keyed sub's by a key it writes.
#[test]
fn an_element_of_a_collection_is_an_end() {
    let source = format!(
        "{PART}structure def Asm {{\n    sub ps : List<Part>\n    constraint ps.count == 2\n\
         {KEYED}    connect ps[0].o -> ks[\"a\"].i\n}}\n"
    );
    let (_, errors) = compiled_with_errors(&source);
    assert!(errors.is_empty(), "{errors:?}");
}

/// A sub written in several arms is an end through any arm whose definition
/// declares the port: the arm that lacks it, written first, does not make
/// the end a refusal.
#[test]
fn a_port_one_arm_of_a_sub_declares_is_an_end() {
    let source = "trait T {}\n\
                  enum Mode { A, B }\n\
                  structure def WithP { port p : in T {} }\n\
                  structure def WithoutP { param w : Length = 1mm }\n\
                  structure def Feed { port o : out T {} }\n\
                  structure def Asm {\n    param mode : Mode = Mode.A\n    match mode { A => sub \
                  q : WithoutP, B => sub q : WithP }\n    sub f : Feed\n    connect f.o -> q.p\n}\n";
    let (_, errors) = compiled_with_errors(source);
    let refused = [
        DiagnosticCode::ConnectEndNotAPort,
        DiagnosticCode::ConnectEndNotAPlace,
        DiagnosticCode::StructureMemberNotFound,
    ];
    assert!(
        errors
            .iter()
            .all(|error| error.code.is_none_or(|code| !refused.contains(&code))),
        "the end `q.p` is a port of the arm `B`: {errors:?}"
    );
}

/// A generic whose type argument declares different ports from its own:
/// `Box<Bolt>` declares `q`, which `Bolt` does not, and `o` out where `Bolt`
/// declares it in; `Bolt` declares `r`, which `Box` does not.
const GENERIC: &str = "trait Seal {}\n\
                       structure def Bolt : Seal { port o : in T {}  port r : in T {} }\n\
                       structure def Box<S: Seal> { port o : out T {}  port q : out T {} }\n";

/// The reproducing test for the defect `followup:7839:7839-sub-target-nonkeyed-first-type-arg`:
/// a non-keyed generic sub's end resolves against the generic's own ports,
/// not against its type argument's. The end `b.q` is a port, `b.o -> p.i` is
/// out -> in, a satisfied verdict, and `b.q -> p.o` is out -> out, a violated
/// one: an end that resolved to nothing would give a satisfied verdict for
/// every connect, so the violated one pins that Box's own direction is read.
#[test]
fn a_generic_subs_end_reads_the_generics_own_ports() {
    for writing in ["sub b : Box<Bolt>", "sub b = Box<Bolt>()"] {
        let source = format!(
            "{PART}{GENERIC}structure def Asm {{\n    {writing}\n    sub p : Part\n    connect \
             b.o -> p.i\n    connect b.q -> p.i2\n    connect b.q -> p.o\n}}\n"
        );
        let (_, errors) = compiled_with_errors(&source);
        assert!(errors.is_empty(), "{writing}: {errors:?}");
        assert_in_both_orders(
            &source,
            "Asm",
            &MemberKinds::built(),
            None,
            &[
                ("Asm/constraint[0]", satisfied()),
                ("Asm/constraint[1]", satisfied()),
                ("Asm/constraint[2]", violated()),
            ],
        );
    }
}

/// A port only the generic's type argument declares is no end of the generic
/// sub: the one error names `Box`, the sub's definition, not `Bolt`.
#[test]
fn a_port_only_the_type_argument_declares_is_refused_naming_the_generic() {
    for writing in ["sub b : Box<Bolt>", "sub b = Box<Bolt>()"] {
        let source = format!(
            "{PART}{GENERIC}structure def Asm {{\n    {writing}\n    sub p : Part\n    connect \
             p.o -> b.r\n}}\n"
        );
        let (_, errors) = compiled_with_errors(&source);
        assert_eq!(
            error_codes(&errors),
            [Some(DiagnosticCode::StructureMemberNotFound)],
            "{writing}: {errors:?}"
        );
        let message = &errors[0].message;
        assert!(
            message.contains("`Box`") && message.contains("`r`") && !message.contains("Bolt"),
            "{writing}: the message names the sub's definition, not its type argument: {message}"
        );
    }
}
