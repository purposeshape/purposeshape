//! The definition a structure name in a value's type names: a listed
//! specialisation, by the name a unit's scope registers a sub naming it
//! under, or else the definition the module the type is written in binds the
//! name to.

use std::collections::HashMap;

use reify_core::{DefinitionName, InstancePath};

use crate::module_context::ModuleContext;

/// The name a unit's scope registers a sub naming `specialisation` under, so
/// a value read from that sub is typed by it. It is the specialisation's path
/// text, which no source writes as a name, so two subs of one generic with
/// different type arguments do not collide.
pub(crate) fn registered_name(specialisation: &DefinitionName) -> String {
    InstancePath::new(specialisation.clone()).to_string()
}

/// Every listed definition whose name has type arguments, by the name it is
/// registered under.
pub(crate) struct StructureNames {
    specialisations: HashMap<String, DefinitionName>,
}

impl StructureNames {
    pub(crate) fn new<'a>(listed: impl IntoIterator<Item = &'a DefinitionName>) -> Self {
        let specialisations = listed
            .into_iter()
            .filter(|name| !name.type_arguments().is_empty())
            .map(|name| (registered_name(name), name.clone()))
            .collect();
        Self { specialisations }
    }

    /// The definition the structure name `written`, written in `module`,
    /// names: the listed specialisation registered as `written`, else the
    /// definition `module` binds it to as a sub's target. A registered name
    /// holds `<`, which no identifier does, so the two never collide.
    pub(crate) fn definition(
        &self,
        written: &str,
        module: &ModuleContext<'_>,
    ) -> Option<DefinitionName> {
        self.specialisations
            .get(written)
            .cloned()
            .or_else(|| module.sub_target(written).map(|target| target.name))
    }
}
