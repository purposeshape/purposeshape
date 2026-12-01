//! A specialisation of a generic definition: each of the generic's type
//! parameters with the definition its name gives as the argument, and the
//! generic's template with them substituted, as the existing compile
//! substitutes a monomorph's.

use std::collections::HashMap;

use reify_compiler::{TopologyTemplate, substituted_template, substituted_type};
use reify_core::{DefinitionName, Type};

use crate::module_context::ModuleSet;

/// Each type parameter of a definition, with its argument and the name of
/// the argument's existing-compile template; none for a definition that is
/// not specialised.
pub(crate) struct Substitution {
    arguments: Vec<SubstitutedParameter>,
}

struct SubstitutedParameter {
    parameter: String,
    argument: DefinitionName,
    template: String,
}

impl Substitution {
    /// The substitution of a definition that is not specialised.
    pub(crate) fn none() -> Self {
        Self {
            arguments: Vec::new(),
        }
    }

    /// The substitution `specialisation` names over its generic, whose
    /// existing-compile template is `generic`: each type parameter, in
    /// order, with the type argument at its position.
    pub(crate) fn of(
        specialisation: &DefinitionName,
        generic: &TopologyTemplate,
        modules: &ModuleSet<'_, '_>,
    ) -> Self {
        let arguments = generic
            .type_params
            .iter()
            .zip(specialisation.type_arguments())
            .map(|(param, argument)| {
                let template = modules
                    .module(argument.module())
                    .and_then(|module| module.own_template(argument.name().as_str()))
                    .map_or_else(|| argument.name().as_str().to_string(), |t| t.name.clone());
                SubstitutedParameter {
                    parameter: param.name.clone(),
                    argument: argument.clone(),
                    template,
                }
            })
            .collect();
        Self { arguments }
    }

    /// The argument the type parameter `parameter` is given.
    pub(crate) fn argument(&self, parameter: &str) -> Option<&DefinitionName> {
        self.arguments
            .iter()
            .find(|substituted| substituted.parameter == parameter)
            .map(|substituted| &substituted.argument)
    }

    /// The names of the type parameters given arguments.
    pub(crate) fn parameters(&self) -> impl Iterator<Item = &str> {
        self.arguments
            .iter()
            .map(|substituted| substituted.parameter.as_str())
    }

    /// Each type parameter with its argument's type, as the auto phase
    /// substitutes a monomorph's.
    pub(crate) fn types(&self) -> HashMap<String, Type> {
        self.arguments
            .iter()
            .map(|substituted| {
                (
                    substituted.parameter.clone(),
                    Type::StructureRef(substituted.template.clone()),
                )
            })
            .collect()
    }

    /// `ty` with each type parameter replaced by its argument's type.
    pub(crate) fn substitute(&self, ty: &Type) -> Type {
        if self.arguments.is_empty() {
            return ty.clone();
        }
        substituted_type(ty, &self.types())
    }

    /// `generic` with each type parameter replaced by its argument. It keeps
    /// the generic's own name, so a scope and a diagnostic read the
    /// definition as written.
    pub(crate) fn template(&self, generic: &TopologyTemplate) -> TopologyTemplate {
        substituted_template(generic, generic.name.clone(), &self.types())
    }
}
