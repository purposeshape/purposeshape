//! Helpers the two sub-member typing suites (`prelude_sub_member_typing_tests`
//! and `forward_declared_sub_member_typing_tests`) share, kept as one copy so
//! both fail the same way.

use reify_compiler::{CompiledModule, TopologyTemplate};
use reify_core::{DimensionVector, Type};

/// The Length-dimensioned scalar type, spelled once.
pub(crate) fn scalar_length() -> Type {
    Type::Scalar {
        dimension: DimensionVector::LENGTH,
    }
}

/// Fetch the named template from a compiled module.
///
/// Thin wrapper over the crate's own `reify_compiler::find_template` — kept only
/// for the panic message, which lists every template actually compiled. Several
/// fixtures fail by producing no template at all, and the bare `.unwrap()` a
/// caller would otherwise write says nothing about why.
pub(crate) fn template<'a>(compiled: &'a CompiledModule, name: &str) -> &'a TopologyTemplate {
    reify_compiler::find_template(&compiled.templates, name).unwrap_or_else(|| {
        let names: Vec<&str> = compiled.templates.iter().map(|t| t.name.as_str()).collect();
        panic!("template {name} absent from compiled module; have: {names:?}")
    })
}
