//! The errors the existing compile raised in a function's text. A function's
//! body and its parameters' defaults are compiled by the existing compile
//! alone, and the second output takes the compiled function as built. A part
//! that compile refused is `undef` there, so without its error a unit calling
//! the function would answer undefined with no report. Every other text is
//! compiled again by the second output, which reports it itself.
//!
//! Only errors are forwarded, never warnings.

use reify_ast::{Declaration, FnDef, MemberDecl};
use reify_core::{Diagnostic, SourceSpan};

use crate::module_context::ModuleContext;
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

/// Every function `declarations` write: each structure's, occurrence's and
/// trait's `fn`, then each top-level one.
fn written_functions(declarations: &[Declaration]) -> Vec<&FnDef> {
    let mut functions = Vec::new();
    each_member(declarations, &mut |member| {
        if let MemberDecl::Fn(function) = member {
            functions.push(function);
        }
    });
    functions.extend(
        declarations
            .iter()
            .filter_map(|declaration| match declaration {
                Declaration::Function(function) => Some(function),
                _ => None,
            }),
    );
    functions
}

/// Whether `inner` lies within `outer`, two spans of one file.
fn holds(outer: SourceSpan, inner: SourceSpan) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}
