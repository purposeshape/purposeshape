//! The receiving parameter's type a constructor `auto` is solved as:
//! [`node_at`] and [`parameter_type`] over a compiled unit's tree, and the
//! [`SiteArgument::parameter_type`] each site records from them.

use std::path::Path;

use reify_core::{DefinitionName, PathName, Severity, Type};
use reify_ir::CompiledExprKind;

use super::{ConstructorSite, node_at, parameter_type};
use crate::{Unit, compile_entry};

/// `Plate(t: auto, w: 2mm)` nested below a field read and a product, so
/// the call's place is not the tree's root.
const NESTED: &str = "structure def Plate { param t : Length   param w : Length }\n\
     structure def Top { let e = Plate(t: auto, w: 2mm).w * 2 }\n";

/// The unit of `Top`'s member `member` in `source`, compiled with no error,
/// with its one constructor site.
fn site_of(source: &str, member: &str, check: impl FnOnce(&Unit, &ConstructorSite)) {
    let output = compile_entry(Path::new("sites.ri"), source)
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
    let top = DefinitionName::new(None, PathName::new("Top").expect("an identifier"));
    let definition = output
        .definitions
        .get(&top)
        .unwrap_or_else(|| panic!("Top is defined"));
    let declared = definition
        .members
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == member))
        .unwrap_or_else(|| panic!("{member} is a member"));
    let unit = definition
        .units
        .get(declared.unit.expect("the member has a unit"));
    let sites: Vec<_> = unit.sites.iter().collect();
    assert_eq!(sites.len(), 1, "{member} makes one call: {sites:?}");
    check(unit, sites[0]);
}

/// The node at a nested call's place is that constructor call; no node
/// stands past the tree.
#[test]
fn a_nested_call_s_place_finds_its_constructor_node() {
    site_of(NESTED, "e", |unit, site| {
        assert!(!site.place.is_empty(), "the call is nested: {site:?}");
        let node = node_at(&unit.tree, &site.place).expect("a node stands at the site's place");
        assert!(
            matches!(node.kind, CompiledExprKind::StructureInstanceCtor { .. }),
            "the node at {:?} is the call: {:?}",
            site.place,
            node.kind
        );
        let mut past = site.place.clone();
        past.push(usize::MAX);
        assert!(node_at(&unit.tree, &past).is_none());
    });
}

/// An argument written `auto` takes the declared type of the parameter it
/// fills; an argument written otherwise records none, though the call
/// passes it.
#[test]
fn only_an_argument_written_auto_records_its_parameter_s_type() {
    site_of(NESTED, "e", |unit, site| {
        let recorded: Vec<(&str, Option<&Type>)> = site
            .arguments
            .iter()
            .map(|argument| {
                (
                    argument.parameter.as_str(),
                    argument.parameter_type.as_ref(),
                )
            })
            .collect();
        assert_eq!(recorded, vec![("t", Some(&Type::length())), ("w", None)]);
        assert_eq!(
            parameter_type(&unit.tree, &site.place, "t"),
            Some(Type::length())
        );
    });
}

/// A request whose place has no node breaks the compile's invariant, and
/// says so rather than solving the `auto` as some other sort.
#[test]
#[should_panic(expected = "is a node of its tree")]
fn a_place_with_no_node_panics() {
    site_of(NESTED, "e", |unit, site| {
        let mut past = site.place.clone();
        past.push(usize::MAX);
        parameter_type(&unit.tree, &past, "t");
    });
}

/// A parameter the call does not pass breaks the compile's invariant too,
/// naming the call and the parameter.
#[test]
#[should_panic(expected = "passes the argument `depth` its request lists")]
fn a_parameter_the_call_does_not_pass_panics() {
    site_of(NESTED, "e", |unit, site| {
        parameter_type(&unit.tree, &site.place, "depth");
    });
}
