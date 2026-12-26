//! Phase-9 fields: compile every `field def` declaration.
//!
//! Each field resolves against the merged `resolution_enums` and
//! `resolution_functions` tables populated by earlier phases, against
//! `ctx.alias_registry`, and against the module's structure-name and trait-name
//! sets. The trait set arrives as a parameter because `phase_traits` moves
//! `ctx.resolution_trait_names` out and returns it, mirroring
//! `phase_constraint_defs` and `phase_entities`. No cross-field dependency
//! ordering is needed — the subsequent field composition check runs as a
//! post-pass. [`build_field_registry`] is the one field registry the entity
//! scope and both composed-field post-passes read.

use std::collections::{HashMap, HashSet};

use reify_ast::FieldDef;

use crate::call_table::CallTable;
use crate::compile_builder::ctx::CompilationCtx;
use crate::compile_builder::module_env::{ModuleEnv, ModuleEnvs};
use crate::functions::compile_field;
use crate::module_dir::ModuleDir;
use crate::type_resolution::ResolutionCtx;
use crate::types::CompiledField;

/// Run phase-9 (fields). Compiles each `field_def` into a `CompiledField`
/// pushed onto `ctx.fields`, resolving relative imported paths against
/// `module_dir` when the module has a file.
pub(crate) fn phase_fields(
    ctx: &mut CompilationCtx,
    trait_names: &HashSet<String>,
    field_refs: &[&FieldDef],
    module_dir: Option<&ModuleDir>,
    envs: &ModuleEnvs<'_>,
) {
    for field_def in field_refs {
        let compiled = compile_field(
            field_def,
            &ctx.resolution_enums,
            CallTable::with_pending(&ctx.resolution_functions, &ctx.fns_with_pending_defaults),
            &ResolutionCtx::module(
                &ctx.alias_registry,
                &ctx.resolution_ctors,
                trait_names,
                &ctx.enum_shadow,
            ),
            module_dir,
            &ctx.module,
            envs,
            &mut ctx.diagnostics,
        );
        ctx.fields.push(compiled);
    }
}

/// Build the field registry: every name `env` binds
/// ([`ModuleEnv::field_defs`]; NS-P1: local, then imports, then std modules,
/// first wins). Every local field binds; a prelude module contributes only its
/// `pub` fields.
pub(crate) fn build_field_registry<'a>(env: &ModuleEnv<'a>) -> HashMap<&'a str, &'a CompiledField> {
    env.field_defs()
        .winners()
        .map(|field| (field.name.as_str(), field))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::ptr;

    use reify_core::ModulePath;

    use super::build_field_registry;
    use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
    use crate::compile_builder::test_support::compile_src;
    use crate::types::{CompiledField, CompiledModule};

    /// One `field def` line; `visibility` is `"pub "` or `""`.
    fn field_def(visibility: &str, name: &str) -> String {
        format!(
            "{visibility}field def {name} : Real -> Real {{ source = analytical {{ |x| 1.0 }} }}\n"
        )
    }

    #[track_caller]
    fn compile_at(dotted: &str, source: &str) -> CompiledModule {
        let parsed = reify_syntax::parse(source, ModulePath::from_dotted(dotted).unwrap());
        assert!(
            parsed.errors.is_empty(),
            "fixture `{dotted}` must parse: {:?}",
            parsed.errors
        );
        crate::compile(&parsed)
    }

    #[track_caller]
    fn field_of<'m>(module: &'m CompiledModule, name: &str) -> &'m CompiledField {
        module
            .fields
            .iter()
            .find(|field| field.name == name)
            .unwrap_or_else(|| panic!("{} declares field `{name}`", module.path.to_dotted()))
    }

    /// The local module declares a private `shared`. Import `a` declares pub
    /// `shared`, `first` and `ranked`, and a private `hidden`; import `b`
    /// declares pub `first`; `std.lo`, listed FIRST in the prelude, declares
    /// pub `ranked`.
    #[test]
    fn build_field_registry_binds_local_then_first_import_then_std_and_skips_private() {
        let local = compile_src(&field_def("", "shared"));
        let a = compile_at(
            "a",
            &[
                field_def("pub ", "shared"),
                field_def("pub ", "first"),
                field_def("pub ", "ranked"),
                field_def("", "hidden"),
            ]
            .concat(),
        );
        let b = compile_at("b", &field_def("pub ", "first"));
        let std_lo = compile_at("std.lo", &field_def("pub ", "ranked"));

        let registry = build_field_registry(&ModuleEnv::of(
            OwnDefinitions::none(&local.path).with_fields(&local.fields),
            &[&std_lo, &a, &b],
        ));

        assert!(
            ptr::eq(registry["shared"], field_of(&local, "shared")),
            "a local field, pub or not, beats an imported pub field of its name"
        );
        assert!(
            ptr::eq(registry["first"], field_of(&a, "first")),
            "the first import's pub field beats a later import's"
        );
        assert!(
            ptr::eq(registry["ranked"], field_of(&a, "ranked")),
            "an import-tier pub field beats a std-tier one listed before it"
        );
        assert!(
            !registry.contains_key("hidden"),
            "an import's non-pub field is not bound"
        );
    }
}
