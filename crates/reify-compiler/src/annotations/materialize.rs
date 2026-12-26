//! Materialization-time annotation argument compilation.
//!
//! Implements the compiler-side helper that extracts the annotation arg slots
//! named by each schema entry's `materialization_args` declarations from a
//! `TopologyTemplate`'s annotations, compiles each `reify_ast::Expr` arg into a
//! `reify_ir::CompiledExpr`, and returns one [`MaterializationAnnotationArg`]
//! per matched slot.
//!
//! The public surface is:
//! - [`MaterializationAnnotationArg`] — one compiled slot ready for the eval driver;
//!   its `expected` field is a [`MaterializationArgType`], declared in the schema table.
//! - [`compile_materialization_annotation_args`] — the main entry point.
//!
//! See annotation-args PRD §4 (Phase 2, LEAF) and design decision 2 in plan.json.

use std::collections::HashSet;

use reify_core::Type;

use crate::expr::compile_expr;
use crate::scope::CompilationScope;
use crate::scope::module_env_view::{EmptyModuleEnv, EnvWithTables, NoModules};
use crate::types::TopologyTemplate;
use reify_ir::{AnnotationArgValue, CompiledExpr, CompiledFunction, EnumDef};

use super::schema::{self, MaterializationArgType};

// ─── Public types ────────────────────────────────────────────────────────────

/// A compiled materialization-time annotation argument, ready for the eval driver.
///
/// Produced by [`compile_materialization_annotation_args`] for every annotation
/// arg slot its schema entry declares in `materialization_args` and whose
/// current value is an `AnnotationArgValue::Expr`.
#[derive(Debug, Clone)]
pub struct MaterializationAnnotationArg {
    /// Annotation name (e.g. `"test_eval"`).
    pub annotation: String,
    /// Arg name from the schema (e.g. `"value"`, keyed by `positional_index 0`).
    pub arg_name: String,
    /// Compiled expression to evaluate at materialization time.
    pub expr: CompiledExpr,
    /// Expected value kind; checked after evaluation to detect type mismatches.
    pub expected: MaterializationArgType,
}

// ─── Main entry point ────────────────────────────────────────────────────────

/// Collect all materialization-time annotation arg slots from `template`'s
/// annotations and compile each `Expr` arg into a `CompiledExpr`.
///
/// For each annotation on `template`:
/// 1. Look up the annotation schema via [`schema::lookup_schema`].
/// 2. For each declaration in its `materialization_args`, take the annotation's
///    positional arg at `positional_index`.
/// 3. If the arg value is [`AnnotationArgValue::Expr`], compile the expression
///    using a minimal `CompilationScope` over the template's module's empty env
///    ([`EmptyModuleEnv`]) and [`NoModules`], which binds none of the
///    template's params and resolves no constructor.
/// 4. Record the result as a [`MaterializationAnnotationArg`].
///
/// Expression compile diagnostics are routed to a **throwaway sink** so
/// unresolved-ident compile errors surface at materialization as runtime
/// `AnnotationEvalFailed`, not as compile errors (PRD §2 Q-AA-6).
///
/// Each `Expr` arg is compiled against `functions` reduced to the first
/// function per name and parameter types. The engine's table lists every
/// function of the program's modules (PRD cross-module-lexical-scoping C-I9),
/// so it can hold two modules' same-signature functions, and this compile
/// resolves a call by bare name: unreduced, the two would make the call
/// ambiguous (cell F-12). The reduction is today's table plus the signatures
/// it lacks, and is built only when an `Expr` arg needs compiling. #11493
/// compiles these args where they are written and retires it.
///
/// Interim leak, owned by #11493: the signatures today's table lacks are other
/// modules' functions the template's module cannot see, so this bare-name
/// compile sees them too. A library's private `helper(Int)` beside the
/// entry's `helper(Real)` makes `@test_eval(helper(3))` resolve to the
/// library's function; a library-private name the entry does not declare
/// resolves where it was an unresolved name; and `compile_expr`'s bare-name
/// probes for a user function shadowing a builtin (`box`, `filter`, `cost`,
/// `generate`, …) see other modules' private functions. The slice is the
/// held engine's installed table, which carries no boundary between today's
/// entries and C-I9's extension, so the reduction cannot keep only the
/// visible prefix here.
///
/// Returns an empty `Vec` when there are no materialization-time arg slots,
/// allowing the call site to fast-path structures with no materialization-time
/// annotations.
pub fn compile_materialization_annotation_args(
    template: &TopologyTemplate,
    enum_defs: &[EnumDef],
    functions: &[CompiledFunction],
) -> Vec<MaterializationAnnotationArg> {
    let mut result = Vec::new();
    let mut first_per_signature: Option<Vec<CompiledFunction>> = None;
    // Called after a module's compile, where no enum is hidden: every enum is
    // nameable.
    let enum_table = crate::type_resolution::EnumTable::all_nameable_borrowed(enum_defs);

    for ann in &template.annotations {
        let Some(schema) = schema::lookup_schema(&ann.name) else {
            continue;
        };
        for decl in schema.materialization_args {
            // Take the positional arg at this index (if present).
            let Some(ann_arg) = ann.args.get(decl.positional_index) else {
                continue;
            };
            // Only `Expr`-valued args reach the materialization driver;
            // literals/idents/strings are handled at validate time.
            let AnnotationArgValue::Expr(ref ast_expr) = ann_arg.value else {
                continue;
            };
            // Compile with a minimal scope that binds none of the template's params.
            // Throwaway diagnostics: unresolved-ident errors surface as Undef at
            // materialization time, triggering AnnotationEvalFailed there.
            // The scope reads the enum table and the reduced function slice
            // over an env that resolves no constructor.
            let reduced: &[CompiledFunction] =
                first_per_signature.get_or_insert_with(|| first_function_per_signature(functions));
            let module_env = EmptyModuleEnv::at(&template.module);
            let module_tables = EnvWithTables::over(&module_env, &enum_table, reduced);
            let scope = CompilationScope::new(&template.name, &module_tables, &NoModules);
            let mut throwaway: Vec<reify_core::Diagnostic> = Vec::new();
            let compiled = compile_expr(ast_expr, &scope, &enum_table, reduced, &mut throwaway);

            result.push(MaterializationAnnotationArg {
                annotation: ann.name.clone(),
                arg_name: decl.name.to_string(),
                expr: compiled,
                expected: decl.expected,
            });
        }
    }

    result
}

// ─── Internal helpers ────────────────────────────────────────────────────────

/// The first function of `functions` per name and parameter types, in order.
fn first_function_per_signature(functions: &[CompiledFunction]) -> Vec<CompiledFunction> {
    let mut seen: HashSet<(&str, Vec<&Type>)> = HashSet::new();
    functions
        .iter()
        .filter(|f| seen.insert((f.name.as_str(), f.params.iter().map(|(_, ty)| ty).collect())))
        .cloned()
        .collect()
}
