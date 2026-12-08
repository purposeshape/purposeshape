//! The definition a structure name in a value's type names: a definition the
//! second output registers, by its registered name, or else the definition
//! the module the type is written in binds the name to.

use std::collections::HashMap;

use reify_core::{DefinitionName, InstancePath};

use crate::module_context::ModuleContext;

/// The name the second output registers `definition` under, a specialisation
/// or a type argument substituted into one, in every scope over it and in a
/// value's type: its always-qualified path text, with `::` before the text of
/// a definition of the entry file, which has no module name (`::MySeal`,
/// `::Holder<GasketSeal>`, `lib::Holder<MySeal>`). This is the key's one
/// home, and the text is never parsed.
///
/// Every registered name holds `::`, which no structure name the compiler
/// types a value by holds, so a registered name never equals a written one.
/// It is a string because `Type::StructureRef(String)` names a definition by
/// text; a typed definition identity is owned by #10943.
pub(crate) fn registered_name(definition: &DefinitionName) -> String {
    let text = InstancePath::new(definition.clone()).to_string();
    match definition.module() {
        Some(_) => text,
        None => format!("::{text}"),
    }
}

/// Every listed definition whose name has type arguments, and each of its
/// type arguments, by its registered name.
pub(crate) struct StructureNames {
    registered: HashMap<String, DefinitionName>,
}

impl StructureNames {
    pub(crate) fn new<'a>(listed: impl IntoIterator<Item = &'a DefinitionName>) -> Self {
        let registered = listed
            .into_iter()
            .filter(|name| !name.type_arguments().is_empty())
            .flat_map(|name| std::iter::once(name).chain(name.type_arguments()))
            .map(|name| (registered_name(name), name.clone()))
            .collect();
        Self { registered }
    }

    /// The definition the structure name `written`, written in `module`,
    /// names: the definition registered as `written`, else the definition
    /// `module` binds it to as a sub's target. A registered name holds `::`,
    /// which no written structure name does, so the two never collide.
    pub(crate) fn definition(
        &self,
        written: &str,
        module: &ModuleContext<'_>,
    ) -> Option<DefinitionName> {
        self.registered
            .get(written)
            .cloned()
            .or_else(|| module.sub_target(written).map(|target| target.name))
    }
}
