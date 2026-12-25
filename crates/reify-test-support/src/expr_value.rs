//! The value of one compiled cell, by reify-expr's expression evaluator.
//!
//! [`let_value`] evaluates the entry module's compiled value cells, from a
//! [`check_faithful`](crate::check_faithful) program, with
//! `reify_expr::eval_expr`, and returns the named cell's `reify_ir::Value`.
//!
//! # What it is not
//!
//! It is NOT `reify eval`'s engine. It runs no solver, so an `auto` cell stays
//! unset. It takes no determinacy snapshot, so `determined()` and the other
//! determinacy predicates read undef. It realizes no world and queries no
//! kernel, so a geometry value is undef awaiting realization. The engine a
//! test could build faithfully is the shared engine constructor, DCI α #6773.
//! What it does observe is operator semantics: `undef` propagation, Kleene
//! logic, conditionals and function application, which reify-expr implements.
//!
//! Its reader is the old engine's: `eval_expr` over a value map. Under it a
//! user function is not entered with an undefined argument, where spec §9.2.7
//! (as amended by instances-on-the-core D10(d)) enters it; only the new
//! core's pending reader (`reify_expr::eval_expr_or_pending`) does. The
//! helper reports what its reader answers and never corrects it.
//!
//! It is not a rung of [`crate::rung_ratchet`]: it compiles nothing itself.
//! The program it reads is the check-faithful rung's.
//!
//! # The algorithm
//!
//! The cell is found in the unique template that holds a value cell of that
//! name. Every cell of that template with a default expression is evaluated
//! in declaration order, and the pass is repeated until no cell's value
//! changes, so a cell may read one declared after it. A cell with no default
//! (a `param` without one, or an `auto`) stays unset and reads undef. The
//! function table is the module's own functions followed by the stdlib's
//! (`compile::prelude_backed_functions`).

use reify_compiler::{TopologyTemplate, ValueCellDecl};
use reify_expr::{EvalContext, eval_expr};
use reify_ir::{Value, ValueMap};

use crate::check_faithful::FaithfulCheck;
use crate::compile::prelude_backed_functions;

/// The value of the cell named `name` in `check`'s entry module.
///
/// # Errors
/// When the source did not parse, raised a compile Error, holds no cell
/// named `name`, holds one in more than one template (ambiguous), or its
/// cells did not settle.
pub fn let_value(check: &FaithfulCheck, name: &str) -> Result<Value, String> {
    let Some(program) = &check.program else {
        return Err(format!(
            "the source did not parse, so `{name}` has no value: {:?}",
            check.diagnostics
        ));
    };
    let errors = check.errors();
    if !errors.is_empty() {
        let messages: Vec<&str> = errors.iter().map(|d| d.message.as_str()).collect();
        return Err(format!(
            "the source does not compile, so `{name}` has no value: {}",
            messages.join("; ")
        ));
    }
    let module = program.entry();
    let (template, cell) = find_cell(&module.templates, name)?;
    let functions = prelude_backed_functions(module);
    let values = settle(template, &functions)?;
    Ok(values.get_or_undef(&cell.id))
}

/// The unique template holding a value cell named `name`, and that cell.
fn find_cell<'a>(
    templates: &'a [TopologyTemplate],
    name: &str,
) -> Result<(&'a TopologyTemplate, &'a ValueCellDecl), String> {
    let holders: Vec<(&TopologyTemplate, Vec<&ValueCellDecl>)> = templates
        .iter()
        .map(|t| {
            let cells = t
                .value_cells
                .iter()
                .filter(|vc| vc.id.member == name)
                .collect();
            (t, cells)
        })
        .filter(|(_, cells): &(_, Vec<_>)| !cells.is_empty())
        .collect();
    let (template, cells) = match holders.as_slice() {
        [] => {
            let names: Vec<&str> = templates.iter().map(|t| t.name.as_str()).collect();
            return Err(format!(
                "no template holds a value cell named `{name}` (templates: {})",
                names.join(", ")
            ));
        }
        [(template, cells)] => (*template, cells),
        many => {
            let names: Vec<&str> = many.iter().map(|(t, _)| t.name.as_str()).collect();
            return Err(format!(
                "`{name}` is ambiguous: templates {} each hold a value cell of that name",
                names.join(", ")
            ));
        }
    };
    // A sub's scoped override shares the member name; the template's own cell
    // is the one its source names.
    let own: Vec<&ValueCellDecl> = match cells.as_slice() {
        [only] => vec![*only],
        _ => cells
            .iter()
            .copied()
            .filter(|vc| vc.id.entity == template.name)
            .collect(),
    };
    match own.as_slice() {
        [cell] => Ok((template, *cell)),
        _ => {
            let entities: Vec<&str> = cells.iter().map(|vc| vc.id.entity.as_str()).collect();
            Err(format!(
                "`{name}` is ambiguous in template {}: entities {}",
                template.name,
                entities.join(", ")
            ))
        }
    }
}

/// Every defaulted cell of `template`, evaluated to a fixpoint: one pass per
/// cell at most settles a chain of reads, and one more confirms it.
fn settle(
    template: &TopologyTemplate,
    functions: &[reify_ir::CompiledFunction],
) -> Result<ValueMap, String> {
    let defaulted: Vec<_> = template
        .value_cells
        .iter()
        .filter_map(|vc| vc.default_expr.as_ref().map(|e| (&vc.id, e)))
        .collect();
    let mut values = ValueMap::new();
    for _ in 0..=defaulted.len() {
        let mut changed = false;
        for (id, expr) in &defaulted {
            let value = {
                let ctx = EvalContext::new(&values, functions);
                eval_expr(expr, &ctx)
            };
            if values.get(id) != Some(&value) {
                values.insert((*id).clone(), value);
                changed = true;
            }
        }
        if !changed {
            return Ok(values);
        }
    }
    Err(format!(
        "the cells of template {} did not settle within {} passes",
        template.name,
        defaulted.len() + 1
    ))
}
