//! The one trait registry of a definition environment, with each stdlib
//! conformance target resolved by identity rather than by name (PRD
//! docs/prds/v0_6/check-surface-subject-and-measurement-context.md C6/D13).

use std::collections::{HashMap, HashSet};

use reify_compiler::{CompiledTrait, satisfies_trait_bound};

use crate::def_env::DefEnv;

/// A stdlib trait that a conformance check targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StdlibTrait {
    Buy,
    Discard,
    Input,
    Output,
    Physical,
    GeometricTolerance,
}

impl StdlibTrait {
    pub const ALL: [StdlibTrait; 6] = [
        StdlibTrait::Buy,
        StdlibTrait::Discard,
        StdlibTrait::Input,
        StdlibTrait::Output,
        StdlibTrait::Physical,
        StdlibTrait::GeometricTolerance,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            StdlibTrait::Buy => "Buy",
            StdlibTrait::Discard => "Discard",
            StdlibTrait::Input => "Input",
            StdlibTrait::Output => "Output",
            StdlibTrait::Physical => "Physical",
            StdlibTrait::GeometricTolerance => "GeometricTolerance",
        }
    }

    /// The dotted path of the std module that declares this trait.
    pub const fn declaring_module(self) -> &'static str {
        match self {
            StdlibTrait::Buy | StdlibTrait::Discard | StdlibTrait::Input | StdlibTrait::Output => {
                "std.io"
            }
            StdlibTrait::Physical => "std.structural.physical",
            StdlibTrait::GeometricTolerance => "std.tolerancing",
        }
    }
}

/// The traits an environment binds, by name, and which stdlib targets it
/// binds to the definition their std module declares.
pub struct TraitRegistry<'p> {
    by_name: HashMap<String, &'p CompiledTrait>,
    stdlib_bound: HashSet<StdlibTrait>,
}

/// The trait registry of `env`. A stdlib target counts as bound only when the
/// winning binding of its name is declared by its std module, so a
/// module-local trait sharing the name is never the stdlib trait.
pub fn trait_registry<'p>(env: &DefEnv<'p>) -> TraitRegistry<'p> {
    let bound = env.traits_with_declaring_module();
    let stdlib_bound = StdlibTrait::ALL
        .into_iter()
        .filter(|target| {
            bound.iter().any(|(definition, module)| {
                definition.name == target.name() && module.to_dotted() == target.declaring_module()
            })
        })
        .collect();
    let by_name = bound
        .into_iter()
        .map(|(definition, _)| (definition.name.clone(), definition))
        .collect();
    TraitRegistry {
        by_name,
        stdlib_bound,
    }
}

impl<'p> TraitRegistry<'p> {
    pub fn by_name(&self) -> &HashMap<String, &'p CompiledTrait> {
        &self.by_name
    }

    pub fn into_by_name(self) -> HashMap<String, &'p CompiledTrait> {
        self.by_name
    }

    /// Whether the environment binds `target`'s name to the stdlib definition.
    pub fn binds_stdlib(&self, target: StdlibTrait) -> bool {
        self.stdlib_bound.contains(&target)
    }

    /// Whether `bounds` equal or transitively refine the stdlib `target`.
    pub fn conforms(&self, bounds: &[String], target: StdlibTrait) -> bool {
        self.binds_stdlib(target) && satisfies_trait_bound(bounds, target.name(), &self.by_name)
    }
}
