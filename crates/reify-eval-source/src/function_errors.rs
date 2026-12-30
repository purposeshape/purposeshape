//! The errors the existing compile raised in a function's text. A function's
//! body and its parameters' defaults are compiled by the existing compile
//! alone, and the second output takes the compiled function as built. A part
//! that compile refused is `undef` there, so without its error a unit calling
//! the function would answer undefined with no report. Every other text is
//! compiled again by the second output, which reports it itself.
//!
//! Only errors are forwarded, never warnings.
//!
//! Whose error it is cannot always be told by its place. The existing compile
//! compiles some text of other modules again in a module (`foreign_text`), as
//! a trait's defaults for each structure given them, and an error there is
//! among that module's own, with offsets into the other file. A span names no
//! file. So an error at the offsets of a function the module writes may be
//! another file's, and an error at the offsets of a default given to one of
//! its structures may be one of the module's own text, which the second
//! output may not share.
//!
//! In both, the sign that the function itself was refused is an `undef`
//! literal in its compiled form beyond those its text writes: only then is
//! the error taken for its own. An error of a function the module writes that
//! no other file's text can hold needs no sign, and is taken as it is.
//!
//! So in a place two files may hold, these errors stay unreported: one whose
//! refusal leaves no such literal, as a sum of two dimensions leaves a sum;
//! one in a `fn` with no `self` of an own trait no structure of the module
//! conforms to, whose compile is paired with no text here; and one in a
//! structure's `fn` whose signature is not its trait's, whose compile the
//! existing compile does not keep. A literal that a call in the function was
//! padded with, from a parameter's default that writes `undef`, counts as the
//! sign too.

use std::collections::HashSet;

use reify_ast::{Declaration, ExprKind, FnDef, MemberDecl};
use reify_compiler::DefaultKind;
use reify_core::{DefinitionName, Diagnostic, DiagnosticLabel, SourceSpan, Type};
use reify_ir::{CompiledExprKind, CompiledFunction, Value};

use crate::expression_children::subexpressions;
use crate::foreign_text;
use crate::function_expressions::function_expressions;
use crate::module_context::{InstanceFunction, ModuleContext, ModuleSet};
use crate::value_member_reads::{body, written_in};
use crate::written_members::{each_member, each_nested_member};

/// The errors raised in the text of the functions `module` writes, called or
/// not, each as it was raised. An error in a trait's default is there once
/// for each structure of the module given that default. One whose place text
/// of another of `modules` may also hold is there only where the existing
/// compile refused the function at that place.
pub(crate) fn raised<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<Diagnostic> {
    let written = written_functions(&module.parsed().declarations);
    let mut found: Vec<(SourceSpan, &Diagnostic)> = module
        .own_errors()
        .filter(|(at, _)| written.iter().any(|function| holds(function.span, *at)))
        .collect();
    if !found.is_empty() {
        let foreign = foreign_text::compiled_in(module, modules);
        let refused = refused_functions(&written, module, modules);
        found.retain(|(at, _)| {
            !foreign.iter().any(|text| holds(*text, *at))
                || refused.iter().any(|function| holds(function.span, *at))
        });
    }
    found.into_iter().map(|(_, error)| error.clone()).collect()
}

/// Each of `written`, the functions `module` writes, a part of which the
/// existing compile refused. A structure's `fn` and a trait's default are
/// compared with each compile of their own. Which of two top-level functions
/// of one name a compile is of is not told, so those are compared, and
/// refused, together.
fn refused_functions<'p, 'm>(
    written: &[&'m FnDef],
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<&'m FnDef> {
    let of_definitions = module
        .instance_functions()
        .filter_map(|(instance, function)| {
            let text = match instance.trait_default {
                Some(_) => {
                    given_default(module, &instance, function, modules)
                        .filter(|default| std::ptr::eq(default.written_in, module))?
                        .text
                }
                None => own_fn(written, module, &instance)?,
            };
            was_refused([function], [text]).then_some(text)
        });
    let declarations = &module.parsed().declarations;
    let top_level = || declarations.iter().filter_map(as_top_level_fn);
    let of_module = top_level().filter(|function| {
        let named = top_level().filter(|other| other.name == function.name);
        was_refused(module.own_functions(&function.name), named)
    });
    of_definitions.chain(of_module).collect()
}

/// The `fn` of its own that the structure or occurrence of `instance` writes
/// in place of a trait's: the first of that name among `written`, the
/// functions `module` writes, as the existing compile finds it.
fn own_fn<'m>(
    written: &[&'m FnDef],
    module: &ModuleContext<'m>,
    instance: &InstanceFunction<'m>,
) -> Option<&'m FnDef> {
    let owner = module.own_definition_span(instance.owner.name().as_str())?;
    let mut functions = written.iter().copied();
    functions.find(|function| function.name == instance.name && holds(owner, function.span))
}

/// The errors raised in the text of the trait's defaults that `module` gives
/// to its structures and another of `modules` writes, each once, at the
/// structures given the default. A default with no `self` is left out: no
/// call runs its compile for a structure, and the compile a call does run is
/// the trait's module's, whose own lowering reports its errors.
pub(crate) fn raised_in_given_defaults<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<Diagnostic> {
    if module.own_errors().next().is_none() {
        return Vec::new();
    }
    let mut refusals: Vec<RefusedDefault<'p, 'm>> = Vec::new();
    for (instance, function) in module.instance_functions() {
        let Some(default) = given_default(module, &instance, function, modules)
            .filter(|default| !std::ptr::eq(default.written_in, module))
            .filter(|default| default.has_self)
            .filter(|default| was_refused([function], [default.text]))
        else {
            continue;
        };
        match refusals
            .iter_mut()
            .find(|known| std::ptr::eq(known.default.text, default.text))
        {
            Some(known) => known.given_to.push(instance.owner),
            None => refusals.push(RefusedDefault {
                default,
                given_to: vec![instance.owner],
            }),
        }
    }
    refusals
        .iter()
        .flat_map(|refusal| refusal.reports(module))
        .collect()
}

/// A trait's default another module writes, a part of which the existing
/// compile refused.
struct RefusedDefault<'p, 'm> {
    default: GivenDefault<'p, 'm>,
    /// The structures given the default whose compile of it was refused.
    given_to: Vec<DefinitionName>,
}

impl RefusedDefault<'_, '_> {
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
            self.default.text.name,
            self.default.declared_by,
            structures.join("`, `")
        );
        let mut reported = HashSet::new();
        module
            .own_errors()
            .filter(|(at, _)| holds(self.default.text.span, *at))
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
/// trait's `fn`, each `fn` of a structure nested in a purpose, which is built
/// outside it too, then each top-level one.
fn written_functions(declarations: &[Declaration]) -> Vec<&FnDef> {
    let mut functions = Vec::new();
    each_member(declarations, &mut |member| functions.extend(as_fn(member)));
    each_nested_member(declarations, &mut |member| functions.extend(as_fn(member)));
    functions.extend(declarations.iter().filter_map(as_top_level_fn));
    functions
}

fn as_top_level_fn(declaration: &Declaration) -> Option<&FnDef> {
    match declaration {
        Declaration::Function(function) => Some(function),
        _ => None,
    }
}

fn as_fn(member: &MemberDecl) -> Option<&FnDef> {
    match member {
        MemberDecl::Fn(function) => Some(function),
        _ => None,
    }
}

/// A trait's default that a structure of a module was given.
struct GivenDefault<'p, 'm> {
    text: &'m FnDef,
    /// Whether it takes a `self`, so a call runs its compile for a structure.
    has_self: bool,
    /// The trait's name.
    declared_by: &'m str,
    /// The module whose text writes the trait.
    written_in: &'p ModuleContext<'m>,
}

/// The trait's default that `function`, which is `instance` of `module`, was
/// compiled from, if it is one.
fn given_default<'p, 'm>(
    module: &'p ModuleContext<'m>,
    instance: &InstanceFunction<'m>,
    function: &CompiledFunction,
    modules: &ModuleSet<'p, 'm>,
) -> Option<GivenDefault<'p, 'm>> {
    let declared_by = instance.trait_default?;
    let written_in = written_in(Some(instance), module, modules)?;
    let mut defaults = written_in.own_trait(declared_by)?.defaults.iter();
    defaults.find_map(|default| match &default.kind {
        DefaultKind::Fn { fn_def, sig }
            if fn_def.name == instance.name && takes(function, sig.has_self, &sig.params) =>
        {
            Some(GivenDefault {
                text: fn_def,
                has_self: sig.has_self,
                declared_by,
                written_in,
            })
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

/// Whether the existing compile refused a part of `texts`, whose compiles are
/// `compiled`: it leaves an `undef` literal in place of a part it refuses, so
/// they hold more of those than the texts write.
fn was_refused<'f>(
    compiled: impl IntoIterator<Item = &'f CompiledFunction>,
    texts: impl IntoIterator<Item = &'f FnDef>,
) -> bool {
    let literals: usize = compiled.into_iter().map(undef_literals).sum();
    let written: usize = texts.into_iter().map(written_undefs).sum();
    literals > written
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
