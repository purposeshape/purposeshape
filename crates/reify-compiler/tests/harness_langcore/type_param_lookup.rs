//! Per-declaration-kind type-parameter lookup shared by this harness's
//! type-parameter tests: one copy, so every consumer misses the same way and
//! fails with the same message.

use reify_compiler::CompiledModule;
use reify_ir::TypeParam;
use reify_test_support::get_function_in;

/// The declaration kinds whose compiled IR carries a `type_params` list.
#[derive(Debug, Clone, Copy)]
pub(crate) enum DeclKind {
    Structure,
    Trait,
    Function,
    ConstraintDef,
    TypeAlias,
    Enum,
}

/// The lowered `type_params` of the `kind` declaration called `name`, or a panic
/// naming the declarations of that kind that WERE available (mirrors
/// `cell_type_lookup::member_cell_type`'s idiom). A function goes through
/// [`get_function_in`], which also rejects an overloaded name.
pub(crate) fn type_params_of(
    module: &CompiledModule,
    kind: DeclKind,
    name: &str,
) -> Vec<TypeParam> {
    fn find<T>(
        items: &[T],
        name_of: impl Fn(&T) -> &str,
        params_of: impl Fn(&T) -> &[TypeParam],
        kind: DeclKind,
        name: &str,
    ) -> Vec<TypeParam> {
        let item = items
            .iter()
            .find(|item| name_of(item) == name)
            .unwrap_or_else(|| {
                panic!(
                    "{kind:?} {name:?} not found; available: {:?}",
                    items.iter().map(&name_of).collect::<Vec<_>>()
                )
            });
        params_of(item).to_vec()
    }
    match kind {
        DeclKind::Structure => find(
            &module.templates,
            |t| &t.name,
            |t| &t.type_params,
            kind,
            name,
        ),
        DeclKind::Trait => find(
            &module.trait_defs,
            |t| &t.name,
            |t| &t.type_params,
            kind,
            name,
        ),
        DeclKind::Function => get_function_in(module, name).type_params.clone(),
        DeclKind::ConstraintDef => find(
            &module.constraint_defs,
            |c| &c.name,
            |c| &c.type_params,
            kind,
            name,
        ),
        DeclKind::TypeAlias => find(
            &module.type_aliases,
            |a| &a.name,
            |a| &a.type_params,
            kind,
            name,
        ),
        DeclKind::Enum => find(
            &module.enum_defs,
            |e| &e.name,
            |e| &e.type_params,
            kind,
            name,
        ),
    }
}
