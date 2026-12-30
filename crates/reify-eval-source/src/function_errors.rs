//! The errors the existing compile raised in a function's text. A function's
//! body and its parameters' defaults are compiled by the existing compile
//! alone, and the second output takes the compiled function as built. A part
//! that compile refused is `undef` there, so without its error a unit calling
//! the function would answer undefined with no report. Every other text is
//! compiled again by the second output, which reports it itself.
//!
//! Only errors are forwarded, never warnings.
//!
//! A trait's default is compiled for each structure given it, in that
//! structure's module, so where another module writes the trait its error has
//! offsets into that module's file, among the errors of this one's own text.
//! A span names no file, so its offsets alone do not tell it from an error of
//! this module's text, which may be one the second output does not share. The
//! sign that the default itself was refused is an `undef` literal in its
//! compiled body beyond those its text writes: only then are the errors at
//! its offsets taken for its own. A refused part that leaves no such literal,
//! as a sum of two dimensions leaves a sum, goes unreported in such a
//! default. A literal that a call in the default was padded with, from a
//! parameter's default that writes `undef`, counts as the sign too.

use std::collections::HashSet;

use reify_ast::{Declaration, ExprKind, FnDef, MemberDecl};
use reify_compiler::DefaultKind;
use reify_core::{DefinitionName, Diagnostic, DiagnosticLabel, SourceSpan, Type};
use reify_ir::{CompiledExprKind, CompiledFunction, Value};

use crate::expression_children::subexpressions;
use crate::function_expressions::function_expressions;
use crate::module_context::{InstanceFunction, ModuleContext, ModuleSet};
use crate::value_member_reads::{body, written_in};
use crate::written_members::each_member;

/// The errors raised in the text of the functions `module` writes, called or
/// not, each as it was raised. An error in a trait's default is there once
/// for each structure of the module given that default.
pub(crate) fn raised(module: &ModuleContext<'_>) -> Vec<Diagnostic> {
    let written: Vec<SourceSpan> = written_functions(&module.parsed().declarations)
        .into_iter()
        .map(|function| function.span)
        .collect();
    module
        .own_errors()
        .filter(|(at, _)| written.iter().any(|text| holds(*text, *at)))
        .map(|(_, error)| error.clone())
        .collect()
}

/// The errors raised in the text of the trait's defaults that `module` gives
/// to its structures and another of `modules` writes, each once, at the
/// structures given the default.
pub(crate) fn raised_in_given_defaults<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<Diagnostic> {
    let mut refused: Vec<RefusedDefault<'m>> = Vec::new();
    for (instance, function) in module.instance_functions() {
        let Some((declared_by, text)) = default_of_another(module, &instance, function, modules)
        else {
            continue;
        };
        if undef_literals(function) <= written_undefs(text) {
            continue;
        }
        match refused.iter_mut().find(|r| std::ptr::eq(r.text, text)) {
            Some(known) => known.given_to.push(instance.owner),
            None => refused.push(RefusedDefault {
                text,
                declared_by,
                given_to: vec![instance.owner],
            }),
        }
    }
    refused
        .iter()
        .flat_map(|default| default.reports(module))
        .collect()
}

/// A trait's default another module writes, a part of which the existing
/// compile refused.
struct RefusedDefault<'m> {
    text: &'m FnDef,
    /// The trait's name.
    declared_by: &'m str,
    /// The structures given the default whose compile of it was refused.
    given_to: Vec<DefinitionName>,
}

impl RefusedDefault<'_> {
    /// Each error `module`'s compile raised in the default, once however many
    /// of the structures raised it: which of them did is not told, though the
    /// message may name one. It is reported at them all, since its own place
    /// is in another file.
    fn reports(&self, module: &ModuleContext<'_>) -> Vec<Diagnostic> {
        let structures: Vec<&str> = self
            .given_to
            .iter()
            .map(|owner| owner.name().as_str())
            .collect();
        let labels: Vec<DiagnosticLabel> = structures
            .iter()
            .map(|structure| {
                let at = module.own_definition_span(structure).unwrap_or_else(|| {
                    panic!("`{structure}` is declared in the module that compiled it")
                });
                DiagnosticLabel::new(at, "given the default here")
            })
            .collect();
        let given = format!(
            "in `{}`, the default of trait `{}` given to `{}`",
            self.text.name,
            self.declared_by,
            structures.join("`, `")
        );
        let mut reported = HashSet::new();
        module
            .own_errors()
            .filter(|(at, _)| holds(self.text.span, *at))
            .filter(|(at, error)| reported.insert((*at, error.message.as_str())))
            .map(|(_, error)| {
                let mut error = error.clone();
                error.message = format!("{given}: {}", error.message);
                error.labels.clone_from(&labels);
                error
            })
            .collect()
    }
}

/// Every function `declarations` write: each structure's, occurrence's and
/// trait's `fn`, then each top-level one and each `fn` of a structure nested
/// in a purpose, which is built outside it too.
fn written_functions(declarations: &[Declaration]) -> Vec<&FnDef> {
    let mut functions = Vec::new();
    each_member(declarations, &mut |member| functions.extend(as_fn(member)));
    for declaration in declarations {
        match declaration {
            Declaration::Function(function) => functions.push(function),
            Declaration::Purpose(purpose) => {
                let nested = purpose.structures.iter();
                functions.extend(nested.flat_map(|def| &def.members).filter_map(as_fn));
            }
            _ => {}
        }
    }
    functions
}

fn as_fn(member: &MemberDecl) -> Option<&FnDef> {
    match member {
        MemberDecl::Fn(function) => Some(function),
        _ => None,
    }
}

/// The trait's default that `function`, which is `instance` of `module`, was
/// compiled from, where another module writes it, after the trait's name.
fn default_of_another<'p, 'm>(
    module: &'p ModuleContext<'m>,
    instance: &InstanceFunction<'m>,
    function: &CompiledFunction,
    modules: &ModuleSet<'p, 'm>,
) -> Option<(&'m str, &'m FnDef)> {
    let declared_by = instance.trait_default?;
    let text = written_in(Some(instance), module, modules)?;
    if std::ptr::eq(text, module) {
        return None;
    }
    let mut defaults = text.own_trait(declared_by)?.defaults.iter();
    defaults.find_map(|default| match &default.kind {
        DefaultKind::Fn { fn_def, sig }
            if fn_def.name == instance.name && takes(function, sig.has_self, &sig.params) =>
        {
            Some((declared_by, fn_def))
        }
        _ => None,
    })
}

/// Whether `function` takes parameters of the types `params`, after its
/// `self` where it `has_self`: what tells one of a trait's defaults from
/// another of the same name.
fn takes(function: &CompiledFunction, has_self: bool, params: &[Type]) -> bool {
    let written = function.params.iter().skip(usize::from(has_self));
    written.map(|(_, ty)| ty).eq(params)
}

/// How many `undef` literals the compiled `function` holds, of any type.
fn undef_literals(function: &CompiledFunction) -> usize {
    let mut count = 0;
    for expr in body(function) {
        expr.walk(&mut |node| {
            let undef = matches!(node.kind, CompiledExprKind::Literal(Value::Undef));
            count += usize::from(undef);
        });
    }
    count
}

/// How many `undef`s the text of `function` writes.
fn written_undefs(function: &FnDef) -> usize {
    function_expressions(function)
        .flat_map(subexpressions)
        .filter(|expr| matches!(expr.kind, ExprKind::Undef))
        .count()
}

/// Whether `inner` lies within `outer`, two spans of one file.
fn holds(outer: SourceSpan, inner: SourceSpan) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}
