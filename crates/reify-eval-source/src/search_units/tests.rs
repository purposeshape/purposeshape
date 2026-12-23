//! The second output gives each objective term and each measure a unit of
//! its own, recorded per table by the unit of the member it is built from.

use std::collections::BTreeSet;
use std::path::Path;

use reify_core::{DefinitionName, PathName, PathStep, Severity, ValueCellId};
use reify_ir::{BinOp, CompiledExpr, CompiledExprKind, UnOp};

use crate::definition_list::Definition;
use crate::let_frame::nth_child;
use crate::member_kind::MemberKind;
use crate::member_table::{Member, MemberTable};
use crate::reference_table::ReferenceRoot;
use crate::table_reads::TableReads;
use crate::unit::{Unit, references_read};
use crate::unit_id::UnitId;
use crate::{SourceOutput, compile_entry};

const AUTOS: &str = "param rail : Length = auto   param post : Length = auto";

fn source() -> String {
    let objectives: &[(&str, &str)] = &[
        ("Frame", "minimize rail + post"),
        ("FrameLet", "let total = rail + post   minimize total"),
        ("FrameTwo", "minimize rail   minimize post"),
        ("FrameScaled", "minimize 2 * (rail + post)"),
        ("Halved", "minimize (rail + post) / 2"),
        ("Less", "minimize rail - post"),
        ("Twice2", "minimize 2 * rail"),
        ("Twice3", "minimize 3 * rail"),
    ];
    let mut source = String::new();
    for (name, body) in objectives {
        source.push_str(&format!("structure def {name} {{ {AUTOS}   {body} }}\n"));
    }
    source.push_str(
        "structure def S { param w : Length = auto   constraint w >= 1mm }\n\
         structure def Holder { sub s : S { minimize w } }\n\
         structure def Measured { param x : Length = 5mm   param y : Length = 2mm   param \
         flag : Bool = true   constraint x >= 3mm and y <= x   constraint flag }\n\
         structure def Vent { param w : Length = 2mm }\n\
         structure def Vented { sub vents : List<Vent>   constraint vents.count == 2   forall \
         v in vents : constraint v.w <= 5mm }\n\
         structure def Plate { param t : Length = 2mm   param w : Length = 3mm }\n\
         structure def Made { param u : Length = 1mm   constraint Plate(t: u).w <= 5mm }\n",
    );
    source
}

fn accepted(source: &str) -> SourceOutput {
    let output = compile_entry(Path::new("search.ri"), source)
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

fn collect_refs(expr: &CompiledExpr, ids: &mut Vec<ValueCellId>) {
    if let CompiledExprKind::ValueRef(id) = &expr.kind {
        ids.push(id.clone());
    }
    expr.for_each_child(&mut |child| collect_refs(child, ids));
}

/// What `expr`, a subtree of `unit`'s tree, reads: a member of the
/// instance by its first step's name, one of a forall block's element as
/// `element.<name>`.
fn reads(unit: &Unit, expr: &CompiledExpr) -> BTreeSet<String> {
    let mut ids = Vec::new();
    collect_refs(expr, &mut ids);
    ids.iter()
        .map(|id| {
            let reference = unit
                .references
                .get(id)
                .unwrap_or_else(|| panic!("the reference table resolves {id:?}"));
            let first = match reference.steps.first() {
                Some(PathStep::Member(name)) => name.as_str().to_owned(),
                other => format!("{other:?}"),
            };
            match reference.root {
                ReferenceRoot::Instance => first,
                ReferenceRoot::Element => format!("element.{first}"),
                ref root => format!("{root:?}.{first}"),
            }
        })
        .collect()
}

/// A unit built here is whole: its reference table resolves every
/// reference of its tree, and its read set is what its tree reads.
fn assert_whole(unit: &Unit) {
    let mut ids = Vec::new();
    collect_refs(&unit.tree, &mut ids);
    for id in &ids {
        assert!(
            unit.references.get(id).is_some(),
            "the reference table resolves {id:?}: {unit:#?}"
        );
    }
    assert_eq!(unit.read_references, references_read(&unit.tree));
}

/// A term as a test reads it: its top node, and what it reads.
type TermSeen = (&'static str, BTreeSet<String>);

fn top(expr: &CompiledExpr) -> &'static str {
    match &expr.kind {
        CompiledExprKind::ValueRef(_) => "ref",
        CompiledExprKind::BinOp { op: BinOp::Mul, .. } => "mul",
        CompiledExprKind::BinOp { op: BinOp::Div, .. } => "div",
        CompiledExprKind::UnOp { op: UnOp::Neg, .. } => "neg",
        CompiledExprKind::ListLiteral(_) => "list",
        _ => "other",
    }
}

fn names(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// The term units of each objective of `table`, whose units are
/// `units_of`'s, checked against the affect pass's terms.
fn term_units<'o>(table: &MemberTable, units_of: &'o Definition) -> Vec<Vec<&'o Unit>> {
    let objectives: Vec<&Member> = table
        .iter()
        .filter(|member| member.kind == MemberKind::Objective)
        .collect();
    let affects = &table.affects().objectives;
    assert_eq!(objectives.len(), affects.len());
    objectives
        .iter()
        .zip(affects)
        .map(|(objective, affects)| {
            let unit = objective.unit.expect("an objective has a unit");
            let terms = table
                .search()
                .terms_of(unit)
                .unwrap_or_else(|| panic!("the objective's terms are recorded: {objective:#?}"));
            assert_eq!(terms.len(), affects.terms.len());
            terms.iter().map(|&id| units_of.units.get(id)).collect()
        })
        .collect()
}

/// The terms of each objective of `name`'s own table, as a test reads them.
fn terms(output: &SourceOutput, name: &str) -> Vec<Vec<TermSeen>> {
    let definition = definition(output, name);
    term_units(&definition.members, definition)
        .into_iter()
        .map(|units| {
            units
                .into_iter()
                .map(|unit| {
                    assert_whole(unit);
                    (top(&unit.tree), reads(unit, &unit.tree))
                })
                .collect()
        })
        .collect()
}

/// The members of `table` that give a verdict, in table order.
fn constraints(table: &MemberTable) -> Vec<&Member> {
    table
        .iter()
        .filter(|member| member.kind.gives_verdict())
        .collect()
}

/// The measure unit of `constraint` of `definition`'s own table, as what
/// each element of its list reads.
fn measure(definition: &Definition, constraint: &Member) -> Option<Vec<BTreeSet<String>>> {
    let unit = constraint.unit.expect("the constraint has a unit");
    let measure = definition.members.search().measure_of(unit)?;
    let built = definition.units.get(measure.unit);
    assert_whole(built);
    let CompiledExprKind::ListLiteral(elements) = &built.tree.kind else {
        panic!("a measure unit is a list of its sides: {:#?}", built.tree);
    };
    assert_eq!(elements.len(), 2 * measure.shape.comparisons().len());
    Some(
        elements
            .iter()
            .map(|element| reads(built, element))
            .collect(),
    )
}

#[test]
fn each_term_of_an_objective_has_a_unit_of_its_own() {
    let output = accepted(&source());
    let both = vec![vec![("ref", names(&["rail"])), ("ref", names(&["post"]))]];
    assert_eq!(terms(&output, "Frame"), both);
    assert_eq!(terms(&output, "FrameLet"), both);
    assert_eq!(
        terms(&output, "FrameTwo"),
        vec![
            vec![("ref", names(&["rail"]))],
            vec![("ref", names(&["post"]))]
        ]
    );
}

#[test]
fn a_terms_unit_carries_its_constant_factors_and_its_sign() {
    let output = accepted(&source());
    assert_eq!(
        terms(&output, "FrameScaled"),
        vec![vec![("mul", names(&["rail"])), ("mul", names(&["post"]))]]
    );
    assert_eq!(
        terms(&output, "Halved"),
        vec![vec![("div", names(&["rail"])), ("div", names(&["post"]))]]
    );
    assert_eq!(
        terms(&output, "Less"),
        vec![vec![("ref", names(&["rail"])), ("neg", names(&["post"]))]]
    );
}

#[test]
fn a_braces_objectives_term_unit_is_one_of_the_writers_units() {
    let output = accepted(&source());
    let writer = definition(&output, "Holder");
    let sub = writer
        .members
        .iter()
        .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == "s"))
        .expect("Holder declares s");
    let table = sub.braces.as_ref().expect("s is written with braces");
    let units = term_units(table, writer);
    assert_eq!(units.len(), 1);
    let [unit] = units[0].as_slice() else {
        panic!("one term: {:#?}", units[0]);
    };
    assert_whole(unit);
    assert_eq!(reads(unit, &unit.tree), names(&["w"]));
}

#[test]
fn a_measure_unit_is_the_list_of_its_comparisons_sides() {
    let output = accepted(&source());
    let measured = definition(&output, "Measured");
    let [both, flag] = constraints(&measured.members)[..] else {
        panic!("Measured has two constraints");
    };
    assert_eq!(
        measure(measured, both),
        Some(vec![
            names(&["x"]),
            names(&[]),
            names(&["y"]),
            names(&["x"])
        ])
    );
    assert_eq!(measure(measured, flag), None);
}

#[test]
fn a_forall_members_measure_reads_through_the_element() {
    let output = accepted(&source());
    let vented = definition(&output, "Vented");
    let [block] = constraints(&vented.members)[..] else {
        panic!("Vented has one constraint that gives a verdict");
    };
    assert_eq!(block.kind, MemberKind::ForallConstraint);
    assert_eq!(
        measure(vented, block),
        Some(vec![names(&["element.w"]), names(&[])])
    );
}

#[test]
fn a_constructor_call_in_a_side_keeps_its_site_in_the_new_tree() {
    let output = accepted(&source());
    let made = definition(&output, "Made");
    let [constraint] = constraints(&made.members)[..] else {
        panic!("Made has one constraint");
    };
    assert_eq!(
        measure(made, constraint),
        Some(vec![names(&["u"]), names(&[])])
    );
    let unit = constraint.unit.expect("the constraint has a unit");
    let measure = made
        .members
        .reads()
        .search
        .measure_of(unit)
        .expect("the constraint has a measure");
    let built = made.units.get(measure.unit);
    let sites: Vec<_> = built.sites.iter().collect();
    let [site] = sites.as_slice() else {
        panic!("one constructor site: {sites:#?}");
    };
    let node = site.place.iter().fold(&built.tree, |node, &index| {
        nth_child(node, index).expect("the site's place is in the new tree")
    });
    assert!(
        matches!(node.kind, CompiledExprKind::StructureInstanceCtor { .. }),
        "the site's place holds the call: {node:#?}"
    );
    assert!(site.chain.is_some(), "the site's chain is recomputed");
}

/// The content of the first term unit of `name`'s first objective.
fn first_term_content(output: &SourceOutput, name: &str) -> crate::UnitContent {
    let definition = definition(output, name);
    term_units(&definition.members, definition)[0][0].content
}

#[test]
fn a_term_units_content_follows_its_pieces() {
    let output = accepted(&source());
    assert_ne!(
        first_term_content(&output, "Twice2"),
        first_term_content(&output, "Twice3")
    );
    let again = accepted(&source());
    for name in ["Frame", "FrameLet", "FrameScaled", "Less", "Twice2"] {
        assert_eq!(
            first_term_content(&output, name),
            first_term_content(&again, name),
            "{name}'s first term"
        );
    }
}

#[test]
fn a_built_unit_never_replaces_a_written_one() {
    let output = accepted(&source());
    let frame = definition(&output, "Frame");
    let objective = frame
        .members
        .iter()
        .find(|member| member.kind == MemberKind::Objective)
        .expect("Frame has an objective");
    let written = objective.unit.expect("an objective has a unit");
    let terms = frame
        .members
        .reads()
        .search
        .terms_of(written)
        .expect("the objective's terms are recorded");
    assert!(
        terms.iter().all(|&term: &UnitId| term > written),
        "the term units are appended after every unit a member names"
    );
}

#[test]
fn recording_affects_and_search_leaves_what_the_table_can_read_as_can_read_recorded_it() {
    let output = accepted(&source());
    for name in ["Measured", "Frame", "Holder"] {
        // What the table can read holds only what can_read records: a
        // field the later passes added would break this pattern.
        let TableReads {
            constraints: _,
            written: _,
            making: _,
            inside: _,
            unlisted: _,
        } = definition(&output, name).members.reads();
    }
    let measured = &definition(&output, "Measured").members;
    assert!(!measured.affects().sources.is_empty());
    assert!(!measured.search().measures.is_empty());
    let frame = &definition(&output, "Frame").members;
    assert!(!frame.affects().objectives.is_empty());
    assert!(!frame.search().terms.is_empty());
    let holder = definition(&output, "Holder");
    let braces = holder
        .members
        .iter()
        .find_map(|member| member.braces.as_ref())
        .expect("Holder writes s with braces");
    assert!(!braces.affects().objectives.is_empty());
    assert!(!braces.search().terms.is_empty());
}
