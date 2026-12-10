//! The definition a structure name in a value's type names: a definition the
//! second output registers, by its registered name, or else the definition
//! the module the type is written in binds the name to. It also gives a type
//! argument's spelling in a value's type, for the scope that reads it.

use std::collections::HashMap;

use reify_core::{DefinitionName, InstancePath};

use crate::module_context::{ModuleContext, SubTarget};

/// The name the second output registers `definition` under, a specialisation
/// or a type argument substituted into one, in every scope over it: its
/// always-qualified path text, with `::` before the text of a definition of
/// the entry file, which has no module name (`::MySeal`,
/// `::Holder<GasketSeal>`, `lib::Holder<MySeal>`). This is the key's one
/// home, and the text is never parsed. It is also a type argument's marker
/// spelling in a value's type, used where the reader cannot write the
/// argument's name ([`spelling`]).
///
/// Every registered name holds `::`, which no structure name the compiler
/// types a value by holds, so a registered name never equals a written one.
/// It is a string because `Type::StructureRef(String)` names a definition by
/// text. #11485 owns a typed definition identity in `Type`, and #10943 owns
/// removing this interim key.
pub(crate) fn registered_name(definition: &DefinitionName) -> String {
    let text = InstancePath::new(definition.clone()).to_string();
    match definition.module() {
        Some(_) => text,
        None => format!("::{text}"),
    }
}

/// How a value's type spells the type argument `argument` in a scope whose
/// names bind in `reader`: its written name iff `reader` binds that bare
/// name to exactly `argument` both as a constructor call's definition and as
/// a sub's target; otherwise its registered name, the marker
/// ([`registered_name`]).
///
/// Both tables, because they differ (an import's private definition is in
/// the constructor view, but not among the sub targets) and each is read:
/// the scope's registry is the constructor view, overridden by the sub and
/// match-arm names bound through the sub targets, and the reference walk
/// and the uses resolve a written name through the sub targets
/// ([`StructureNames::definition`]). So a plain spelling names the argument
/// wherever the type is compiled or walked in `reader`.
///
/// A plain spelling is a name the scope already binds to the argument, so
/// no scope gains a binding under a written name.
pub(crate) fn spelling(argument: &DefinitionName, reader: &ModuleContext<'_>) -> String {
    let written = argument.name().as_str();
    let names_argument =
        |bound: Option<SubTarget<'_>>| bound.is_some_and(|definition| definition.name == *argument);
    if names_argument(reader.constructor(written)) && names_argument(reader.sub_target(written)) {
        written.to_string()
    } else {
        registered_name(argument)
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
