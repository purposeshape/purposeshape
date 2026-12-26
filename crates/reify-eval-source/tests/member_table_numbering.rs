//! The numbers a member table assigns across the tables nested in it
//! (docs/prds/instances-on-the-core.md section 5.2), seen through
//! `compile_entry`; the order rule E reads the names a table declares in
//! (the name of a sub or a port before those its braces or body declare); and
//! the order the units of a sub are numbered in (its placement before its
//! braces' arguments).

use std::path::Path;

use reify_core::DiagnosticCode;
use reify_eval_source::{At, CollectionMember, Guard, MemberOrigin, SourceOutput};

mod common;
#[path = "common/members.rs"]
mod members;
use members::{error_codes, member, table};

fn accepted(source: &str) -> SourceOutput {
    common::accepted(Path::new("numbering.ri"), source)
}

/// The guard's number, and whether its condition has a unit.
fn numbered(guard: Option<Guard>) -> Option<(u64, bool)> {
    guard.map(|guard| (guard.index, guard.unit.is_some()))
}

/// A port's body numbers its guards from 0, on its own: it takes none of the
/// definition's sequence, and leaves it as it was.
#[test]
fn a_port_body_numbers_its_guards_on_its_own() {
    let output = accepted(
        r#"
trait Flow {}
structure def Box {
    param on : Bool = true
    param a : Length = 1mm where on
    port inlet : in Flow {
        param p : Length = 1mm where on
        param q : Length = 2mm where on
    }
    param b : Length = 1mm where on
}
"#,
    );
    assert_eq!(
        error_codes(&output),
        Vec::new(),
        "the source lowers with no error: {:#?}",
        output.diagnostics
    );
    let table = table(&output, "Box");
    assert_eq!(numbered(member(table, "a").guard), Some((0, true)));

    let body = &member(table, "inlet")
        .port
        .as_ref()
        .expect("a port lists its body")
        .cells;
    assert_eq!(
        numbered(member(body, "p").guard),
        Some((0, false)),
        "a body guard is numbered from 0, and has no unit"
    );
    assert_eq!(
        numbered(member(body, "q").guard),
        Some((1, false)),
        "and in the body's own table order"
    );

    assert_eq!(
        numbered(member(table, "b").guard),
        Some((1, true)),
        "the body took no `k` of the definition's sequence"
    );
}

/// The prelude of the connect sources: a sub's braces name its own and its
/// subs' ports.
const MOTOR: &str = "trait T {}\n\
                     structure def Gear { port input : in T {}  port input2 : in T {} }\n\
                     structure def Motor { port shaft : out T {}  sub g : Gear }\n";

/// A sub's braces, and a keyed entry's, number their connects from 0 on
/// their own and leave the table's sequence as it was; a group's branches
/// share the sequence of the table that holds the group.
#[test]
fn a_subs_braces_number_their_connects_on_their_own() {
    let output = accepted(&format!(
        "{MOTOR}structure def Asm {{
    param on : Bool = true
    sub a : Motor
    sub b : Gear
    connect a.shaft -> b.input
    sub m : Motor {{ connect shaft -> g.input   connect shaft -> g.input2 }}
    sub ks : Keyed<Motor> {{ \"x\" => {{ connect shaft -> g.input }} }}
    where on {{ connect a.shaft -> b.input2 }}
    connect a.shaft -> b.input
}}
"
    ));
    assert_eq!(
        error_codes(&output),
        Vec::new(),
        "the source lowers with no error: {:#?}",
        output.diagnostics
    );
    let asm = table(&output, "Asm");

    let outer: Vec<u64> = asm
        .iter()
        .filter_map(|m| m.connection.as_ref())
        .map(|connection| connection.index)
        .collect();
    assert_eq!(
        outer,
        vec![0, 2],
        "the table's own connects, which no braces' connect advanced"
    );

    let group = asm
        .iter()
        .find(|m| !m.branches.is_empty())
        .expect("the `where` group is listed");
    let in_branch: Vec<u64> = group
        .branches
        .iter()
        .flatten()
        .filter_map(|m| m.connection.as_ref())
        .map(|connection| connection.index)
        .collect();
    assert_eq!(
        in_branch,
        vec![1],
        "a group's branches share the table's numbering"
    );

    let braces = member(asm, "m").braces.as_ref().expect("`m` writes braces");
    let in_braces: Vec<u64> = braces
        .iter()
        .filter_map(|m| m.connection.as_ref())
        .map(|connection| connection.index)
        .collect();
    assert_eq!(in_braces, vec![0, 1], "a sub's braces number their own");

    let Some(CollectionMember::Keyed(entries)) = &member(asm, "ks").collection else {
        panic!("`ks` is a keyed collection: {:#?}", member(asm, "ks"));
    };
    let [entry] = entries.as_slice() else {
        panic!("`ks` writes one entry: {entries:#?}");
    };
    let in_entry: Vec<u64> = entry
        .braces
        .as_ref()
        .expect("an entry is written with braces")
        .iter()
        .filter_map(|m| m.connection.as_ref())
        .map(|connection| connection.index)
        .collect();
    assert_eq!(in_entry, vec![0], "a keyed entry's braces number their own");
}

/// The members a definition inherits are lowered before its own and share
/// their sequence: an inherited guard takes its `k` first.
#[test]
fn an_inherited_guard_takes_its_k_before_the_definitions_own() {
    let output = accepted(
        "
trait Gated { param on : Bool = true   param s : Length = 1mm where on }
structure def Plate : Gated { param t : Length = 2mm where on }
",
    );
    assert_eq!(
        error_codes(&output),
        Vec::new(),
        "the source lowers with no error: {:#?}",
        output.diagnostics
    );
    let plate = table(&output, "Plate");
    let s = member(plate, "s");
    assert!(
        matches!(s.origin, MemberOrigin::Inherited(_)),
        "`s` is the trait's: {s:#?}"
    );
    assert_eq!(numbered(s.guard), Some((0, true)));
    assert_eq!(numbered(member(plate, "t").guard), Some((1, true)));
}

/// The declaration each rule-E report of `output`, which is of `source`,
/// points at as the one that declares its name again, in report order: the
/// text its first label's span covers.
fn rule_e_sites<'s>(output: &SourceOutput, source: &'s str) -> Vec<&'s str> {
    output
        .diagnostics
        .iter()
        .filter(|d| {
            matches!(
                d.code,
                Some(
                    DiagnosticCode::OneNameDifferentMemberKinds
                        | DiagnosticCode::OneNameDeclaredTwiceInOneContext
                )
            )
        })
        .map(|d| {
            let label = d
                .labels
                .first()
                .unwrap_or_else(|| panic!("a rule-E report labels its later declaration: {d:#?}"));
            &source[label.span.start as usize..label.span.end as usize]
        })
        .collect()
}

/// Rule E reports names in the order they were first declared, and a sub's
/// name is declared before the names its braces declare: the two reports of
/// `s`, which `param s` declares again, come before the report of `k`, which
/// the braces' second `let k` declares again, though that is written first.
#[test]
fn rule_e_reports_a_subs_name_before_the_names_its_braces_declare() {
    let source = r#"
structure def Part { param t : Length = 1mm }
structure def Asm {
    sub s : Part { let k : Length = 1mm   let k : Length = 2mm }
    param s : Length = 1mm
}
"#;
    let output = accepted(source);
    assert_eq!(
        rule_e_sites(&output, source),
        vec![
            "param s : Length = 1mm",
            "param s : Length = 1mm",
            "let k : Length = 2mm"
        ],
        "the sub's name was declared first: {:#?}",
        output.diagnostics
    );
}

/// The same holds of a port's body: the port's name is declared before the
/// names its body declares.
#[test]
fn rule_e_reports_a_ports_name_before_the_names_its_body_declares() {
    let source = r#"
trait Flow {}
structure def Box {
    port p : in Flow { param c : Length = 1mm   param c : Length = 2mm }
    param p : Length = 1mm
}
"#;
    let output = accepted(source);
    assert_eq!(
        rule_e_sites(&output, source),
        vec![
            "param p : Length = 1mm",
            "param p : Length = 1mm",
            "param c : Length = 2mm"
        ],
        "the port's name was declared first: {:#?}",
        output.diagnostics
    );
}

/// A sub's placement is lowered before its braces, so its unit is numbered
/// before the units of the braces' arguments, though the grammar has the
/// braces written first.
#[test]
fn a_subs_placement_unit_is_numbered_before_its_braces_arguments() {
    let output = accepted(
        r#"
structure def Beam { param len : Length = 1mm }
structure def Asm { let p : Length = 2mm   sub b : Beam { len = 3mm } at p }
"#,
    );
    assert_eq!(
        error_codes(&output),
        Vec::new(),
        "the source lowers with no error: {:#?}",
        output.diagnostics
    );
    let b = member(table(&output, "Asm"), "b");
    let Some(At::Pose(Some(at_unit))) = &b.at else {
        panic!("`b` is placed at a pose with a unit: {b:#?}");
    };
    let [argument] = b.arguments.as_slice() else {
        panic!("`b` writes one argument: {b:#?}");
    };
    let arg_unit = argument.unit.expect("the argument has a unit");
    assert!(
        *at_unit < arg_unit,
        "the placement's unit {at_unit:?} comes before the argument's {arg_unit:?}"
    );
}
