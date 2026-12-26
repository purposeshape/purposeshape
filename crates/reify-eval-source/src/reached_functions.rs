//! The functions written in source that a unit reaches, calling them or
//! through a function that does, for the instances adapter to evaluate the
//! unit with. Each is a copy whose constructor nodes name their definitions
//! by path text, bound as the function's declaring module binds them, so a
//! constructor in a function body names the right definition wherever the
//! function is called from. Which functions a unit reaches is the walk that
//! folds them into the unit's content (`crate::unit_content`), and whether
//! two of them share one name and the same parameter types is
//! [`indistinguishable`].

use std::collections::HashMap;
use std::sync::Arc;

use reify_core::DefinitionName;
use reify_ir::CompiledFunction;

use crate::constructor_sites::name_by_binding;
use crate::module_context::ModuleContext;

/// A function a unit reaches, with the module that declares it.
pub(crate) type Reached<'p, 'm> = (&'m CompiledFunction, &'p ModuleContext<'m>);

/// The rewritten copies of the functions the units of one lowering reach,
/// each made once and shared by every unit reaching the same functions.
#[derive(Default)]
pub(crate) struct ReachedFunctions {
    copies: HashMap<*const CompiledFunction, CompiledFunction>,
    shared: HashMap<Vec<*const CompiledFunction>, Arc<[CompiledFunction]>>,
}

impl ReachedFunctions {
    /// The functions of `reached`, in the order given.
    pub(crate) fn of_unit(&mut self, reached: &[Reached<'_, '_>]) -> Arc<[CompiledFunction]> {
        let key: Vec<*const CompiledFunction> = reached
            .iter()
            .map(|(function, _)| *function as *const CompiledFunction)
            .collect();
        if let Some(shared) = self.shared.get(&key) {
            return Arc::clone(shared);
        }
        let functions: Arc<[CompiledFunction]> = reached
            .iter()
            .map(|&(function, module)| {
                self.copies
                    .entry(function as *const CompiledFunction)
                    .or_insert_with(|| named_in(function, module))
                    .clone()
            })
            .collect();
        self.shared.insert(key, Arc::clone(&functions));
        functions
    }
}

/// `function` with each constructor node naming its definition by path
/// text, as `module`, which declares the function, binds the name.
pub(crate) fn named_in(
    function: &CompiledFunction,
    module: &ModuleContext<'_>,
) -> CompiledFunction {
    let constructors: HashMap<&str, DefinitionName> = module
        .constructors()
        .map(|(written, target)| (written, target.name))
        .collect();
    let mut bound = |written: &str| {
        constructors.get(written).cloned().unwrap_or_else(|| {
            panic!(
                "the constructor call of `{written}` in the function `{}` names a definition \
                 its module binds",
                function.name
            )
        })
    };
    let mut copy = function.clone();
    for default in copy.param_defaults.iter_mut().flatten() {
        name_by_binding(default, &mut bound);
    }
    for (_, binding) in copy.body.let_bindings.iter_mut() {
        name_by_binding(binding, &mut bound);
    }
    name_by_binding(&mut copy.body.result_expr, &mut bound);
    copy
}

/// The name two functions of `reached` share, with the same parameter
/// types, for the first such pair in the order given. reify-expr's evaluator
/// now looks a called function up by its module, name and parameter types
/// (`reify_expr::find_matching_compiled_function`, PRD
/// cross-module-lexical-scoping C-I8), so two such functions of different
/// modules are no longer confused and this refusal over-approximates: it
/// ignores the module. Its removal is owned by #11206.
pub(crate) fn indistinguishable(reached: &[Reached<'_, '_>]) -> Option<String> {
    reached.iter().enumerate().find_map(|(k, (first, _))| {
        reached[k + 1..]
            .iter()
            .any(|(second, _)| {
                first.name == second.name
                    && first.params.len() == second.params.len()
                    && first
                        .params
                        .iter()
                        .zip(&second.params)
                        .all(|((_, a), (_, b))| a == b)
            })
            .then(|| first.name.clone())
    })
}
