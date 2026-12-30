//! The text other modules write that the existing compile compiles again in
//! a module. An error in it is among that module's own, with offsets into the
//! file that writes the text, and a span names no file, so such an error
//! cannot be told by its place from one of the module's own text.
//!
//! It is of two kinds. The defaults, of any kind, of each trait another
//! module declares are compiled for each structure of the module given them.
//! The predicates of a constraint definition are compiled where the module's
//! text applies it. Only what the module conforms to and applies counts, not
//! all it can name, which would make places ambiguous that no text compiled
//! here can hold: every module can name the standard library's.
//!
//! A third kind needs nothing here. For a sub of a generic another module
//! declares whose type argument is `auto`, the existing compile copies the
//! generic, and labels an error at the generic's members. The second output
//! raises the same error at the same place when it lowers that
//! specialisation, and `specialisation_reports::report_unrepeated` drops the
//! repeat.

use reify_ast::{ForallConstraintBody, MemberDecl};
use reify_core::{DefinitionName, SourceSpan};

use crate::inherited_members::conformed_traits;
use crate::module_context::{ModuleContext, ModuleSet};
use crate::written_members::{each_member, each_nested_member};

/// Where each text another of `modules` writes and `module`'s compile
/// compiled lies, in the file that writes it. The predicates of a constraint
/// definition `module` itself writes are among them if it applies it: they
/// are this file's, and no function holds them.
pub(crate) fn compiled_in<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<SourceSpan> {
    let mut places = given_defaults(module, modules);
    places.extend(applied_predicates(module));
    places
}

/// Where each default lies of the traits another of `modules` declares that a
/// definition of `module` conforms to.
fn given_defaults<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<SourceSpan> {
    let mut conformed: Vec<DefinitionName> = Vec::new();
    for (definition, bounds) in module.conformers() {
        for declared in conformed_traits(&definition, bounds, module, modules) {
            if !conformed.contains(&declared) {
                conformed.push(declared);
            }
        }
    }
    conformed
        .iter()
        .filter_map(|declared| {
            let declared_in = modules.module(declared.module())?;
            if std::ptr::eq(declared_in, module) {
                return None;
            }
            declared_in.own_trait(declared.name().as_str())
        })
        .flat_map(|declared| declared.defaults.iter().map(|default| default.span))
        .collect()
}

/// Where each predicate lies of the constraint definitions `module`'s text
/// applies.
fn applied_predicates(module: &ModuleContext<'_>) -> Vec<SourceSpan> {
    let mut places = Vec::new();
    let mut visit = |member: &MemberDecl| {
        if let Some(definition) = applied_name(member).and_then(|name| module.constraint_def(name))
        {
            places.extend(definition.predicates.iter().map(|predicate| predicate.span));
        }
    };
    let declarations = &module.parsed().declarations;
    each_member(declarations, &mut visit);
    each_nested_member(declarations, &mut visit);
    places
}

/// The name of the constraint definition `member` applies, if it applies one.
fn applied_name(member: &MemberDecl) -> Option<&str> {
    match member {
        MemberDecl::ConstraintInst(applied) => Some(&applied.name),
        MemberDecl::ForallConstraint(forall) => match &forall.body {
            ForallConstraintBody::Instantiation(applied) => Some(&applied.name),
            ForallConstraintBody::Constraint(_) => None,
        },
        _ => None,
    }
}
