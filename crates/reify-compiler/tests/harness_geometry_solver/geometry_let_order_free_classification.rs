//! β (task #8731): a let's kind does not depend on where it is declared.
//!
//! PRD docs/prds/v0_6/compiler-declaration-passes.md §6 B1/B1b. Each test
//! compiles the same members in two orders, one whose aliases all point
//! backward and one with a forward alias, and asserts that both compile
//! alike. The cyclic-alias guard stays in
//! `harness_langcore::let_scope_tests::cyclic_ident_alias_does_not_crash`.

use std::collections::BTreeSet;

use reify_core::{Severity, Type};
use reify_test_support::bootstrap_compile_source_with_stdlib;

fn compile(members: &str) -> reify_compiler::CompiledModule {
    bootstrap_compile_source_with_stdlib(&format!("structure S {{\n{members}\n}}"))
}

fn error_messages(module: &reify_compiler::CompiledModule) -> Vec<String> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

fn template(module: &reify_compiler::CompiledModule) -> &reify_compiler::TopologyTemplate {
    module
        .templates
        .iter()
        .find(|t| t.name == "S")
        .expect("S template not found")
}

fn realization_names(module: &reify_compiler::CompiledModule) -> BTreeSet<String> {
    template(module)
        .realizations
        .iter()
        .filter_map(|r| r.name.clone())
        .collect()
}

fn cell_type(module: &reify_compiler::CompiledModule, member: &str) -> Type {
    let cells: Vec<_> = template(module)
        .value_cells
        .iter()
        .filter(|c| c.id.member == member)
        .collect();
    assert_eq!(
        cells.len(),
        1,
        "expected exactly one value cell for `{member}`: {cells:#?}"
    );
    cells[0].cell_type.clone()
}

const COMPARABLE_KIND_ERROR: &str =
    "comparison `>` left operand must be a comparable kind, got `Geometry`";

/// B1: a geometry alias declared before its referent is geometry, so the
/// comparison over it is rejected exactly as the backward alias is. Mirrors
/// tests/prd-gate/fixtures/decl_passes_{forward,backward}_geometry_alias.ri.
#[test]
fn forward_geometry_alias_reports_the_backward_alias_error() {
    let forward = compile(
        "let shifted = base\n\
         let base = box(10mm, 10mm, 10mm)\n\
         constraint shifted > 0",
    );
    let backward = compile(
        "let base = box(10mm, 10mm, 10mm)\n\
         let shifted = base\n\
         constraint shifted > 0",
    );
    for (order, module) in [("backward", &backward), ("forward", &forward)] {
        let errors = error_messages(module);
        assert!(
            errors.len() == 1 && errors[0].contains(COMPARABLE_KIND_ERROR),
            "{order} order: expected exactly one `{COMPARABLE_KIND_ERROR}` error, got {errors:#?}"
        );
    }
    assert_eq!(error_messages(&forward), error_messages(&backward));
}

/// B1b: a selector alias declared before its referent is a selector, so a
/// `union` over it is a selector composition, not a CSG union of a Real.
#[test]
fn forward_selector_alias_compiles_like_backward_order() {
    let forward = compile(
        "let b = box(10mm, 10mm, 10mm)\n\
         let s = t\n\
         let t = faces(b)\n\
         let u = union(s, s)",
    );
    let backward = compile(
        "let b = box(10mm, 10mm, 10mm)\n\
         let t = faces(b)\n\
         let s = t\n\
         let u = union(s, s)",
    );
    for (order, module) in [("backward", &backward), ("forward", &forward)] {
        let errors = error_messages(module);
        assert!(
            errors.is_empty(),
            "{order} order: unexpected errors {errors:#?}"
        );
        let u = cell_type(module, "u");
        assert!(
            matches!(u, Type::Selector(_)),
            "{order} order: `u` must be a selector cell, got {u:?}"
        );
    }
    assert_eq!(cell_type(&forward, "u"), cell_type(&backward, "u"));
    assert_eq!(realization_names(&forward), realization_names(&backward));
}

/// An alias chain declared in reverse dependency order realizes every link,
/// as the chain declared in dependency order does.
#[test]
fn forward_alias_chain_realizes_like_backward_chain() {
    let forward = compile(
        "let c = b\n\
         let b = a\n\
         let a = cylinder(5mm, 10mm)",
    );
    let backward = compile(
        "let a = cylinder(5mm, 10mm)\n\
         let b = a\n\
         let c = b",
    );
    let expected: BTreeSet<String> = ["a", "b", "c"].map(String::from).into();
    for (order, module) in [("backward", &backward), ("forward", &forward)] {
        let errors = error_messages(module);
        assert!(
            errors.is_empty(),
            "{order} order: unexpected errors {errors:#?}"
        );
        assert_eq!(
            realization_names(module),
            expected,
            "{order} order: every link of the chain must realize"
        );
        for name in ["a", "b", "c"] {
            assert_eq!(
                cell_type(module, name),
                Type::Geometry,
                "{order} order: `{name}` must be a Geometry value cell"
            );
        }
    }
}

/// An alias of a geometry `param` declared after it is geometry too.
#[test]
fn forward_alias_of_a_geometry_param_types_as_geometry() {
    let forward = compile(
        "let a = g\n\
         param g : Solid = cylinder(5mm, 10mm)\n\
         constraint a > 0",
    );
    let backward = compile(
        "param g : Solid = cylinder(5mm, 10mm)\n\
         let a = g\n\
         constraint a > 0",
    );
    for (order, module) in [("backward", &backward), ("forward", &forward)] {
        let errors = error_messages(module);
        assert!(
            errors.len() == 1 && errors[0].contains(COMPARABLE_KIND_ERROR),
            "{order} order: expected exactly one `{COMPARABLE_KIND_ERROR}` error, got {errors:#?}"
        );
    }
    assert_eq!(error_messages(&forward), error_messages(&backward));
}
