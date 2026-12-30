//! The text other modules write that the existing compile compiles again in
//! a module. An error in it is among that module's own, with offsets into the
//! file that writes the text, and a span names no file, so such an error
//! cannot be told by its place from one of the module's own text.
//!
//! It is the defaults, of any kind, of each trait another module declares
//! that a definition of the module conforms to: the existing compile compiles
//! them for each structure given them, in that structure's module.

use reify_core::{DefinitionName, SourceSpan};

use crate::inherited_members::conformed_traits;
use crate::module_context::{ModuleContext, ModuleSet};

/// Where each text another of `modules` writes and `module`'s compile
/// compiled lies, in the file that writes it.
pub(crate) fn compiled_in<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<SourceSpan> {
    let mut conformed: Vec<DefinitionName> = Vec::new();
    for (definition, bounds) in module.conformers() {
        for declared in conformed_traits(&definition, bounds, module, modules) {
            if !conformed.contains(&declared) {
                conformed.push(declared);
            }
        }
    }
    conformed
        .iter()
        .filter_map(|declared| {
            let declared_in = modules.module(declared.module())?;
            if std::ptr::eq(declared_in, module) {
                return None;
            }
            declared_in.own_trait(declared.name().as_str())
        })
        .flat_map(|declared| declared.defaults.iter().map(|default| default.span))
        .collect()
}
