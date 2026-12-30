//! The callee a user-function call node carries (PRD
//! cross-module-lexical-scoping C-I7): the function's definition, named by its
//! defining module and name, and its declared parameter types.
//!
//! Imports only `reify_core`, never `crate::expr`/`crate::value`, so it adds no
//! intra-crate module cycle.

use std::fmt;

use reify_core::hash::ContentHash;
use reify_core::ty::Type;
use reify_core::DefRef;

/// A reference to one user function: `def` names the module that declares it
/// and its name, `params` its declared parameter types (including a leading
/// `self` for an instance method). Equal to `CompiledFunction::fn_ref()` of the
/// function the compiler matched.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FnRef {
    pub def: DefRef,
    pub params: Vec<Type>,
}

impl FnRef {
    pub fn new(def: DefRef, params: Vec<Type>) -> Self {
        Self { def, params }
    }

    /// The bare function name (`f`, `Trait::m`, `Conformer::Trait::m`).
    pub fn name(&self) -> &str {
        &self.def.name
    }

    /// Folds `def.content_hash()`, then each parameter type by its `Display`
    /// spelling, as `compile_fn_body` hashes parameter types.
    pub fn content_hash(&self) -> ContentHash {
        self.params.iter().fold(self.def.content_hash(), |acc, ty| {
            acc.combine(ContentHash::of_str(&format!("{ty}")))
        })
    }
}

/// The bare name, so diagnostics and goldens that print a callee do not move.
impl fmt::Display for FnRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.def, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::{DefRef, ModulePath, Type};

    fn fn_ref(module: &str, name: &str, params: Vec<Type>) -> FnRef {
        FnRef::new(
            DefRef::new(ModulePath::from_dotted(module).unwrap(), name),
            params,
        )
    }

    #[test]
    fn equality_is_structural() {
        assert_eq!(
            fn_ref("a.b", "f", vec![Type::Int]),
            fn_ref("a.b", "f", vec![Type::Int])
        );
        assert_ne!(
            fn_ref("a.b", "f", vec![Type::Int]),
            fn_ref("a.c", "f", vec![Type::Int])
        );
        assert_ne!(
            fn_ref("a.b", "f", vec![Type::Int]),
            fn_ref("a.b", "f", vec![Type::Bool])
        );
    }

    #[test]
    fn content_hash_moves_with_module_name_and_each_param() {
        let base = fn_ref("a", "f", vec![Type::Int, Type::Bool]);
        assert_eq!(
            base.content_hash(),
            fn_ref("a", "f", vec![Type::Int, Type::Bool]).content_hash()
        );
        for other in [
            fn_ref("b", "f", vec![Type::Int, Type::Bool]),
            fn_ref("a", "g", vec![Type::Int, Type::Bool]),
            fn_ref("a", "f", vec![Type::Bool, Type::Bool]),
            fn_ref("a", "f", vec![Type::Int, Type::Int]),
        ] {
            assert_ne!(base.content_hash(), other.content_hash(), "{other:?}");
        }
    }

    /// A parameter's enum type is its definition (C-I10), so its module moves
    /// the hash although both types display as `Enum(Grade)` (C-I6).
    #[test]
    fn the_module_of_an_enum_parameter_moves_identity_and_hash() {
        let taking = |module: &str| {
            let grade = DefRef::new(ModulePath::single(module), "Grade");
            fn_ref("a", "f", vec![Type::Enum(grade)])
        };
        assert_ne!(taking("nmod"), taking("main"));
        assert_ne!(taking("nmod").content_hash(), taking("main").content_hash());
    }

    #[test]
    fn name_and_display_are_the_bare_name() {
        let r = fn_ref("a.b", "f", vec![Type::Int]);
        assert_eq!(r.name(), "f");
        assert_eq!(format!("{r}"), "f");
    }
}
