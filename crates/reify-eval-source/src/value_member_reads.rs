//! The private-`let` rule (PRD D13 item 14) over the member reads a unit's
//! tree keeps, and the bodies of the functions written in source it reaches:
//! a read of a member of a structure value that no place holds (a value the
//! expression makes, an element of a list of values, a binder's value, a
//! function's parameter), which the evaluator answers by opening the value.
//! The reads that are references are checked by the reference walk
//! (`crate::reference_table`).
//!
//! A member read is an index by a string literal into an object typed by a
//! structure. A lambda's body is part of the unit's tree and is walked. The
//! body of a function written in source is compiled by the existing compile,
//! not as part of the unit; each function some unit reaches is walked once
//! per lowering ([`WalkedFunctions`]), its reads reported naming the
//! function, at the expression of the first unit that reaches it. A call's
//! arguments that the existing compile padded from the callee's parameter
//! defaults (`crate::padded_defaults`) are the function's text, walked with
//! the function, not the tree's. A structure's own instance associated
//! function, its `fn` or a trait default given to it, is its text, so it may
//! read the structure's private `let`s.
//!
//! The definition a read's object is a value of is found as the reference
//! walk finds it, through the member tables, wherever the object starts at a
//! reference: a member's value type binds in the module that wrote it, which
//! for an inherited member is its trait's. A quantifier's variable, while its
//! predicate is walked, is a value of the definition its collection's walk
//! ends at the values of, so a binder over an inherited member reads its
//! trait module's definition. Any other object (a value the expression makes,
//! a binder over anything else) is a value of its type in the tree's text:
//! the unit's, or for a function's body the module whose text wrote the
//! function, which for a trait default given to a structure is the trait's
//! module. An instance associated function's `self` stands at the structure
//! whose function it is.

use std::collections::{HashMap, HashSet};

use reify_core::{DefinitionName, Diagnostic, ModuleName, SourceSpan, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, Value};

use crate::inherited_members::conformed_traits;
use crate::module_context::{InstanceFunction, ModuleContext, ModuleSet};
use crate::padded_defaults::written_arguments;
use crate::reached_functions::Reached;
use crate::reference_table::{EndStandings, ForbiddenReads, Roots, Standing, Tables};

/// Report to `reports` each member read of the unit's `tree` that reads a
/// `let` that is not `pub`, once per read. `standings` holds what each of
/// the unit's references stands at; the tree's calls bind in `text`, the
/// module whose text the unit is.
pub(crate) fn private_lets<'m>(
    tree: &CompiledExpr,
    standings: &EndStandings,
    roots: &Roots<'_>,
    text: &ModuleContext<'m>,
    modules: &ModuleSet<'_, 'm>,
    tables: &impl Tables,
    reports: &mut ForbiddenReads<'_>,
) {
    let mut values = Values::new(standings, roots.text, text, modules, tables);
    values.read_members(tree, &mut |member, definition| {
        reports.private_let(member, definition)
    });
}

/// The functions written in source whose bodies one lowering has walked for
/// member reads, and what the walks reported.
#[derive(Default)]
pub(crate) struct WalkedFunctions {
    walked: HashSet<*const CompiledFunction>,
    reports: Vec<Diagnostic>,
}

impl WalkedFunctions {
    /// Walk the body of each function not walked yet of `reached`, what the
    /// unit whose expression is at `span` reaches, reporting there each
    /// member read that reads a `let` that is not `pub`, unless the `let` is
    /// of the structure whose own instance associated function it is. An
    /// instance associated function's `self` stands at that structure; a
    /// body's other references are local to the function, so its objects
    /// stand at their types, written in the module whose text wrote it.
    pub(crate) fn private_lets<'p, 'm>(
        &mut self,
        reached: &[Reached<'p, 'm>],
        modules: &ModuleSet<'p, 'm>,
        tables: &impl Tables,
        span: SourceSpan,
    ) {
        for &(function, declaring) in reached {
            if !self.walked.insert(function as *const CompiledFunction) {
                continue;
            }
            let instance = declaring.instance_function(function);
            let Some(text) = written_in(instance.as_ref(), declaring, modules) else {
                continue;
            };
            let owner = instance.map(|instance| instance.owner);
            let references: EndStandings = owner
                .iter()
                .map(|owner| {
                    let self_id = ValueCellId::new(&function.name, "self");
                    (self_id, Standing::Value(owner.clone()))
                })
                .collect();
            let mut reports = ForbiddenReads {
                reader: format!("the function `{}`", function.name),
                span,
                read_in: None,
                diagnostics: &mut self.reports,
            };
            let mut values = Values::new(&references, text.name(), declaring, modules, tables);
            let mut report = |member: &str, definition: &DefinitionName| {
                if owner.as_ref() != Some(definition) {
                    reports.private_let(member, definition);
                }
            };
            for expr in body(function) {
                values.read_members(expr, &mut report);
            }
        }
    }

    pub(crate) fn into_reports(self) -> Vec<Diagnostic> {
        self.reports
    }
}

/// The module whose text wrote the function `declaring` registers, which
/// `instance` is when it is an instance associated function: for a trait
/// default given to a structure, the module of that trait among those the
/// structure conforms to; else `declaring`. `None` when the structure's
/// bounds reach no trait of the default's name, which its lowering reports.
fn written_in<'p, 'm>(
    instance: Option<&InstanceFunction<'_>>,
    declaring: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Option<&'p ModuleContext<'m>> {
    let Some(InstanceFunction {
        owner,
        bounds,
        trait_default: Some(trait_name),
    }) = instance
    else {
        return Some(declaring);
    };
    conformed_traits(owner, bounds, declaring, modules)
        .iter()
        .find(|conformed| conformed.name().as_str() == *trait_name)
        .and_then(|conformed| modules.module(conformed.module()))
}

/// The expressions of `function`'s text: its parameters' defaults, its
/// `let`s' values and its result.
fn body(function: &CompiledFunction) -> impl Iterator<Item = &CompiledExpr> {
    function
        .param_defaults
        .iter()
        .flatten()
        .chain(function.body.let_bindings.iter().map(|(_, value)| value))
        .chain(std::iter::once(&function.body.result_expr))
}

/// What the objects of a tree stand at: a tree whose references stand at
/// `references`, written in the module `text`, whose calls bind in
/// `calls_in`, one of `modules`, and the quantifier variables bound where
/// the walk is.
struct Values<'v, 'm, T> {
    references: &'v EndStandings,
    binders: HashMap<ValueCellId, Standing>,
    text: Option<&'v ModuleName>,
    calls_in: &'v ModuleContext<'m>,
    modules: &'v ModuleSet<'v, 'm>,
    tables: &'v T,
}

impl<'v, 'm, T: Tables> Values<'v, 'm, T> {
    fn new(
        references: &'v EndStandings,
        text: Option<&'v ModuleName>,
        calls_in: &'v ModuleContext<'m>,
        modules: &'v ModuleSet<'v, 'm>,
        tables: &'v T,
    ) -> Self {
        Self {
            references,
            binders: HashMap::new(),
            text,
            calls_in,
            modules,
            tables,
        }
    }

    /// Give `report` each member read of `node`'s tree that reads a `let`
    /// that is not `pub`, with the definition whose `let` it is.
    fn read_members(
        &mut self,
        node: &CompiledExpr,
        report: &mut impl FnMut(&str, &DefinitionName),
    ) {
        if let Some((object, member)) = member_read(node)
            && let Standing::Value(definition) = self.standing(object)
            && self
                .tables
                .member(&definition, member)
                .is_some_and(|view| view.private_let)
        {
            report(member, &definition);
        }
        match &node.kind {
            CompiledExprKind::Quantifier {
                variable_id,
                collection,
                predicate,
                ..
            } => {
                self.read_members(collection, report);
                let element = match self.standing(collection) {
                    Standing::Values(definition) => Some(Standing::Value(definition)),
                    _ => None,
                };
                let shadowed = self.bind(variable_id, element);
                self.read_members(predicate, report);
                self.bind(variable_id, shadowed);
            }
            CompiledExprKind::UserFunctionCall {
                function_name,
                args,
            } => {
                let callees = self.modules.functions_called(self.calls_in, function_name);
                let callees = callees.iter().map(|&(function, _)| function);
                for argument in written_arguments(args, callees) {
                    self.read_members(argument, report);
                }
            }
            _ => node.for_each_child(&mut |child| self.read_members(child, report)),
        }
    }

    /// Bind the quantifier variable `id` to `standing`, or unbind it, so it
    /// stands at its type; what it was bound to.
    fn bind(&mut self, id: &ValueCellId, standing: Option<Standing>) -> Option<Standing> {
        match standing {
            Some(standing) => self.binders.insert(id.clone(), standing),
            None => self.binders.remove(id),
        }
    }

    /// What `expr` stands at: from a reference, its walk's end, then one
    /// step per member read or element taken from it; otherwise its type.
    fn standing(&self, expr: &CompiledExpr) -> Standing {
        let from_reference = match &expr.kind {
            CompiledExprKind::ValueRef(id) => self
                .binders
                .get(id)
                .or_else(|| self.references.get(id))
                .cloned(),
            CompiledExprKind::IndexAccess { object, .. } => {
                match (self.standing(object), member_read(expr)) {
                    (Standing::Values(definition), _) => Some(Standing::Value(definition)),
                    (Standing::Value(definition), Some((_, member))) => self
                        .tables
                        .member(&definition, member)
                        .map(|view| view.standing),
                    _ => None,
                }
            }
            _ => None,
        };
        from_reference.unwrap_or_else(|| self.tables.value(self.text, &expr.result_type))
    }
}

/// `node` as a member read: its object and the member's name.
fn member_read(node: &CompiledExpr) -> Option<(&CompiledExpr, &str)> {
    let CompiledExprKind::IndexAccess { object, index } = &node.kind else {
        return None;
    };
    match &index.kind {
        CompiledExprKind::Literal(Value::String(member)) => Some((object, member)),
        _ => None,
    }
}
