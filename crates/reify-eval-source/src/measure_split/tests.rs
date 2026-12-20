//! What `split` makes of each constraint: its connective structure, each
//! comparison's op, and the members each side reads.

use std::collections::BTreeSet;
use std::path::Path;

use reify_core::{DefinitionName, PathName, PathStep, Severity, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind};

use super::split;
use crate::definition_list::Definition;
use crate::let_frame::LetFrame;
use crate::located_term::{Located, TermUnits};
use crate::member_kind::MemberKind;
use crate::member_table::Member;
use crate::reference_table::ReferenceRoot;
use crate::search_reads::{Comparing, MeasureShape};
use crate::{SourceOutput, compile_entry};

const PARAMETERS: &str = "param x : Length = 5mm\n    param y : Length = 2mm\n    param flag : \
                          Bool = true\n    param n : Int = 2\n";

/// Each definition holds one constraint that gives a verdict.
fn source() -> String {
    let definitions: &[(&str, &str)] = &[
        ("One", "constraint x >= 3mm"),
        ("Both", "constraint x >= 3mm and x <= 9mm"),
        ("Either", "constraint x < 1mm or y > 1mm"),
        ("Implied", "constraint x > 1mm implies y > 1mm"),
        ("Negated", "constraint not (x > 9mm)"),
        (
            "ThroughLet",
            "let ok = x <= 9mm\n    constraint ok and y > 1mm",
        ),
        (
            "Twice",
            "param wide : Bool = true\n    where wide { let ok = x <= 9mm } else { let ok = x \
             <= 4mm }\n    constraint ok",
        ),
        (
            "Guarded",
            "param wide : Bool = true\n    let ok = x <= 9mm where wide\n    constraint ok",
        ),
        (
            "Enumerated",
            "param mode : Mode = Mode.A\n    constraint mode == Mode.A",
        ),
        ("Flagged", "constraint flag"),
        (
            "Counted",
            "param xs : List<Length> = [1mm, 2mm]\n    constraint xs.count == n",
        ),
        (
            "Element",
            "sub vents : List<Vent>\n    constraint vents.count == 2\n    forall v in vents : \
             constraint v.w <= 5mm",
        ),
        ("BoolCompared", "constraint (x > 1mm) == flag"),
        ("Mixed", "constraint x > 1mm and flag"),
        (
            "InBraces",
            "sub p : P { let lim = 4mm   constraint t <= lim }",
        ),
    ];
    let mut source = String::from(
        "enum Mode { A, B }\nstructure def Vent { param w : Length = 2mm }\nstructure def P { \
         param t : Length = 2mm }\n",
    );
    for (name, body) in definitions {
        source.push_str(&format!(
            "structure def {name} {{\n    {PARAMETERS}    {body}\n}}\n"
        ));
    }
    source
}

fn accepted(source: &str) -> SourceOutput {
    let output = compile_entry(Path::new("measures.ri"), source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the source has errors: {errors:#?}\n{source}"
    );
    output
}

fn definition<'o>(output: &'o SourceOutput, name: &str) -> &'o Definition {
    let name = DefinitionName::new(None, PathName::new(name).expect("an identifier"));
    output
        .definitions
        .get(&name)
        .unwrap_or_else(|| panic!("the source defines {name:?}"))
}

/// The one member of `members` that gives a verdict.
fn constraint<'t>(members: impl IntoIterator<Item = &'t Member>) -> &'t Member {
    let found: Vec<_> = members
        .into_iter()
        .filter(|member| member.kind.gives_verdict())
        .collect();
    match found.as_slice() {
        [member] => member,
        _ => panic!("one member gives a verdict: {found:#?}"),
    }
}

/// A measure as a test reads it: the connectives, and each comparison's op
/// with what each side reads.
#[derive(Debug, PartialEq, Eq)]
enum Shown {
    Leaf(Comparing, BTreeSet<String>, BTreeSet<String>),
    Not(Box<Shown>),
    And(Box<Shown>, Box<Shown>),
    Or(Box<Shown>, Box<Shown>),
    Implies(Box<Shown>, Box<Shown>),
}

fn leaf(op: Comparing, left: &[&str], right: &[&str]) -> Shown {
    Shown::Leaf(op, names(left), names(right))
}

fn names(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn shown(frame: LetFrame<'_>, shape: &MeasureShape) -> Shown {
    match shape {
        MeasureShape::Comparison { op, left, right } => {
            Shown::Leaf(*op, reads(frame, left), reads(frame, right))
        }
        MeasureShape::Not(operand) => Shown::Not(Box::new(shown(frame, operand))),
        MeasureShape::And(left, right) => {
            Shown::And(Box::new(shown(frame, left)), Box::new(shown(frame, right)))
        }
        MeasureShape::Or(left, right) => {
            Shown::Or(Box::new(shown(frame, left)), Box::new(shown(frame, right)))
        }
        MeasureShape::Implies(left, right) => {
            Shown::Implies(Box::new(shown(frame, left)), Box::new(shown(frame, right)))
        }
    }
}

/// What the subexpression at `at` reads: a member of the instance by its
/// first step's name, one of the braces as `braces.<name>`, one of a forall
/// block's element as `element.<name>`.
fn reads(frame: LetFrame<'_>, at: &Located) -> BTreeSet<String> {
    let unit = at.unit(frame);
    let mut ids = Vec::new();
    collect_refs(at.expr(frame), &mut ids);
    unit.references
        .iter()
        .filter(|reference| ids.contains(&reference.id))
        .map(|reference| {
            let first = |steps: &[PathStep]| match steps.first() {
                Some(PathStep::Member(name)) => name.as_str().to_owned(),
                other => format!("{other:?}"),
            };
            match (&reference.root, reference.steps.as_slice()) {
                (ReferenceRoot::Instance, [PathStep::Braces, rest @ ..]) => {
                    format!("braces.{}", first(rest))
                }
                (ReferenceRoot::Instance, steps) => first(steps),
                (ReferenceRoot::Element, steps) => format!("element.{}", first(steps)),
                (root, steps) => format!("{root:?}.{}", first(steps)),
            }
        })
        .collect()
}

fn collect_refs(expr: &CompiledExpr, ids: &mut Vec<ValueCellId>) {
    if let CompiledExprKind::ValueRef(id) = &expr.kind {
        ids.push(id.clone());
    }
    expr.for_each_child(&mut |child| collect_refs(child, ids));
}

/// The measure of the one constraint of `name`'s own table.
fn measure(output: &SourceOutput, name: &str) -> Option<Shown> {
    let definition = definition(output, name);
    let frame = LetFrame::own(definition);
    let member = constraint(definition.members.iter());
    let unit = member.unit.expect("the constraint has a unit");
    split(unit, frame).map(|shape| shown(frame, &shape))
}

#[test]
fn a_comparison_is_one_leaf_with_both_sides() {
    let output = accepted(&source());
    assert_eq!(
        measure(&output, "One"),
        Some(leaf(Comparing::Ge, &["x"], &[]))
    );
}

#[test]
fn connectives_are_kept_with_their_comparisons_in_written_order() {
    let output = accepted(&source());
    assert_eq!(
        measure(&output, "Both"),
        Some(Shown::And(
            Box::new(leaf(Comparing::Ge, &["x"], &[])),
            Box::new(leaf(Comparing::Le, &["x"], &[])),
        ))
    );
    assert_eq!(
        measure(&output, "Either"),
        Some(Shown::Or(
            Box::new(leaf(Comparing::Lt, &["x"], &[])),
            Box::new(leaf(Comparing::Gt, &["y"], &[])),
        ))
    );
    assert_eq!(
        measure(&output, "Implied"),
        Some(Shown::Implies(
            Box::new(leaf(Comparing::Gt, &["x"], &[])),
            Box::new(leaf(Comparing::Gt, &["y"], &[])),
        ))
    );
    assert_eq!(
        measure(&output, "Negated"),
        Some(Shown::Not(Box::new(leaf(Comparing::Gt, &["x"], &[]))))
    );
}

#[test]
fn a_let_written_once_is_looked_through() {
    let output = accepted(&source());
    assert_eq!(
        measure(&output, "ThroughLet"),
        Some(Shown::And(
            Box::new(leaf(Comparing::Le, &["x"], &[])),
            Box::new(leaf(Comparing::Gt, &["y"], &[])),
        ))
    );
}

#[test]
fn a_let_declared_twice_or_under_a_guard_is_not_looked_through() {
    let output = accepted(&source());
    assert_eq!(measure(&output, "Twice"), None);
    assert_eq!(measure(&output, "Guarded"), None);
}

#[test]
fn a_comparison_of_sides_that_are_not_numbers_has_no_measure() {
    let output = accepted(&source());
    assert_eq!(measure(&output, "Enumerated"), None);
    assert_eq!(measure(&output, "BoolCompared"), None);
}

#[test]
fn a_bool_leaf_leaves_the_whole_constraint_with_no_measure() {
    let output = accepted(&source());
    assert_eq!(measure(&output, "Flagged"), None);
    assert_eq!(measure(&output, "Mixed"), None);
}

#[test]
fn int_sides_are_numbers() {
    let output = accepted(&source());
    assert_eq!(
        measure(&output, "Counted"),
        Some(leaf(Comparing::Eq, &["xs"], &["n"]))
    );
}

#[test]
fn a_forall_blocks_member_has_the_measure_of_its_body() {
    let output = accepted(&source());
    let definition = definition(&output, "Element");
    let member = constraint(definition.members.iter());
    assert_eq!(member.kind, MemberKind::ForallConstraint);
    assert_eq!(
        measure(&output, "Element"),
        Some(leaf(Comparing::Le, &["element.w"], &[]))
    );
}

#[test]
fn a_braces_constraints_sides_stand_in_the_writers_units() {
    let output = accepted(&source());
    let writer = definition(&output, "InBraces");
    let target = definition(&output, "P");
    let sub = writer
        .members
        .iter()
        .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == "p"))
        .expect("InBraces declares p");
    let table = sub.braces.as_ref().expect("p is written with braces");
    let frame = LetFrame::braces(target, table, writer);
    let member = constraint(table.iter());
    let unit = member.unit.expect("the braces constraint has a unit");
    let shape = split(unit, frame).expect("the braces constraint has a measure");
    // A side is kept as written: only the connective spine looks through
    // a `let`, so the braces' `lim` is read where it is declared.
    assert_eq!(
        shown(frame, &shape),
        leaf(Comparing::Le, &["t"], &["braces.lim"])
    );
    for (_, left, right) in shape.comparisons() {
        assert_eq!(left.units, TermUnits::Writer);
        assert_eq!(right.units, TermUnits::Writer);
    }
}
