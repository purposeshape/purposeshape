//! Read-only introspection of the compiled stdlib prelude.

use reify_compiler::{TopologyTemplate, ValueCellKind};
use reify_core::Type;
use reify_ir::CompiledFunction;

/// The compiled prelude template named `template_name`.
///
/// Panics naming the template when the prelude has none by that name.
pub fn template(template_name: &str) -> &'static TopologyTemplate {
    reify_compiler::stdlib_loader::load_stdlib()
        .iter()
        .find_map(|m| reify_compiler::find_template(&m.templates, template_name))
        .unwrap_or_else(|| panic!("prelude has no template {template_name}"))
}

/// The compiled prelude function named `fn_name`, whichever stdlib module
/// declares it.
///
/// Panics naming the function when the prelude declares none by that name.
pub fn function(fn_name: &str) -> &'static CompiledFunction {
    reify_compiler::stdlib_loader::load_stdlib()
        .iter()
        .flat_map(|m| m.functions.iter())
        .find(|f| f.name == fn_name)
        .unwrap_or_else(|| panic!("prelude has no function {fn_name}"))
}

/// The fields the prelude structure `structure` declares: its compiled
/// template's `param` members, in declaration order. Derived members (`let`)
/// are not fields. This is the filter the Engine applies when it registers a
/// structure's field layout (`populate_structure_registry`), so a test that
/// cannot reach an Engine reads the same declared field set.
///
/// Panics naming `structure` when the prelude has no template by that name.
pub fn declared_fields(structure: &str) -> Vec<&'static str> {
    template(structure)
        .value_cells
        .iter()
        .filter(|c| matches!(c.kind, ValueCellKind::Param))
        .map(|c| c.id.member.as_str())
        .collect()
}

/// The DECLARED type of `<template>.<member>`, read straight off the compiled
/// prelude's `value_cells`, so a test can assert an exact `Type` equality
/// rather than guess how a diagnostic renderer spells a type.
///
/// Panics, naming the template (and, for a missing member, the members it
/// does have), when either lookup fails.
pub fn member_type(template_name: &str, member: &str) -> Type {
    let tmpl = template(template_name);
    tmpl.value_cells
        .iter()
        .find(|c| c.id.member == member)
        .unwrap_or_else(|| {
            let members: Vec<&str> = tmpl
                .value_cells
                .iter()
                .map(|c| c.id.member.as_str())
                .collect();
            panic!("prelude template {template_name} has no member {member}; have: {members:?}")
        })
        .cell_type
        .clone()
}

#[cfg(test)]
mod tests {
    use super::{declared_fields, function, member_type, template};
    use crate::panic_capture::panic_message_of;
    use reify_core::{DimensionVector, Type};

    #[test]
    fn template_returns_the_named_prelude_template() {
        assert_eq!(template("Layer").name, "Layer");
        assert_eq!(template("Bead").name, "Bead");
    }

    /// Two differently-typed members of one template: the lookup selects by member.
    #[test]
    fn member_type_returns_each_members_declared_type() {
        assert_eq!(
            member_type("Layer", "z"),
            Type::Scalar {
                dimension: DimensionVector::LENGTH
            }
        );
        assert_eq!(member_type("Layer", "index"), Type::Int);
    }

    #[test]
    #[should_panic(expected = "prelude has no template NoSuchTemplate")]
    fn member_type_panics_naming_an_unknown_template() {
        member_type("NoSuchTemplate", "z");
    }

    /// The declared field set of a structure is its `param` members, in the
    /// order `crates/reify-compiler/stdlib/dynamics.ri` declares them.
    #[test]
    fn declared_fields_lists_a_structures_params_in_declaration_order() {
        assert_eq!(
            declared_fields("MassProperties"),
            ["mass", "com", "inertia"]
        );
    }

    /// `ThreadSpec` (`crates/reify-compiler/stdlib/ports_mechanical.ri`)
    /// declares `let` members beside its params; they are derived, not
    /// declared fields.
    #[test]
    fn declared_fields_omits_non_param_members() {
        let fields = declared_fields("ThreadSpec");
        assert!(
            fields.contains(&"nominal_diameter") && fields.contains(&"pitch"),
            "ThreadSpec's params must be listed; got {fields:?}"
        );
        for derived in [
            "minor_diameter",
            "pitch_diameter",
            "tap_drill",
            "clearance_hole",
        ] {
            assert!(
                !fields.contains(&derived),
                "ThreadSpec's let member {derived} is not a declared field; got {fields:?}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "NoSuchStructure")]
    fn declared_fields_panics_naming_an_unknown_structure() {
        declared_fields("NoSuchStructure");
    }

    /// `flexure_compliance` (`crates/reify-compiler/stdlib/flexures.ri`) is
    /// found by name, with its declared return type.
    #[test]
    fn function_returns_the_named_prelude_function() {
        let f = function("flexure_compliance");
        assert_eq!(f.name, "flexure_compliance");
        assert_eq!(
            f.return_type,
            Type::StructureRef("FlexureCompliance".to_string())
        );
    }

    #[test]
    #[should_panic(expected = "prelude has no function no_such_function")]
    fn function_panics_naming_an_unknown_function() {
        function("no_such_function");
    }

    /// The panic lists the template's real members, not just the missing name.
    #[test]
    fn member_type_panics_listing_members_for_an_unknown_member() {
        let message = panic_message_of(|| member_type("Layer", "no_such_member"));
        assert!(
            message.contains("prelude template Layer has no member no_such_member; have:"),
            "panic does not name the template and missing member; got: {message}"
        );
        assert!(
            message.contains("\"z\"") && message.contains("\"index\""),
            "panic does not list Layer's real members; got: {message}"
        );
    }
}
