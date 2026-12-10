//! A purpose's parameters, classified once at its declaration (PRD D10(e)):
//! one whose declared type is a structure or occurrence definition, a trait
//! or `Structure` is a subject, the place an application binds it to; any
//! other is a value, given the application's argument.

use std::collections::HashSet;

use reify_ast::{PurposeParam, TypeExpr, TypeExprKind};
use reify_core::{DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, PathName, Type};

use crate::module_context::{ModuleContext, ModuleSet, identifier};

/// The kind a subject of any definition is written with: the existing
/// compile's wildcard (`WILDCARD_STRUCTURE_KIND`, crate-private to
/// reify-compiler).
const ANY_DEFINITION: &str = "Structure";

/// The kinds a purpose's parameter may not be of (PRD 5.7). A parameter of
/// one is reported, and is neither a subject nor a value.
const REFUSED_KINDS: [&str; 2] = ["Constraint", "Field"];

/// A purpose's parameters, each in the order written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurposeParameters {
    pub subjects: Vec<Subject>,
    /// Each value parameter with its type: a `param` of the purpose's table.
    pub values: Vec<(PathName, Type)>,
}

/// A parameter of a purpose that names a place: what an application binds
/// it to is an instance, read where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub name: PathName,
    pub declared: SubjectType,
}

/// What a subject is declared to be an instance of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubjectType {
    /// `Structure`: an instance of any definition.
    Any,
    /// An instance of this structure or occurrence definition.
    Definition(DefinitionName),
    /// An instance of a definition conforming to this trait.
    Trait(DefinitionName),
}

/// One parameter as classified, with the kind it is written with.
pub(crate) enum Classified<'p> {
    Subject(Subject, &'p str),
    Value(PathName, Type),
    /// Of a kind a purpose's parameter may not be of.
    Refused,
}

/// Each of `params`, of the purpose `purpose` declared in `module`, with
/// the type parameters `type_params`, classified by the kind it is written
/// with. A parameter of a refused kind is reported; a value whose type does
/// not resolve is reported and typed [`Type::Error`].
pub(crate) fn classified<'a, 'p, 'm>(
    purpose: &str,
    params: &'a [PurposeParam],
    type_params: &HashSet<String>,
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Classified<'a>> {
    params
        .iter()
        .map(|param| {
            let kind = param.entity_kind.as_str();
            let name = identifier(&param.name);
            if REFUSED_KINDS.contains(&kind) {
                diagnostics.push(refused(param));
                return Classified::Refused;
            }
            if let Some(declared) = subject_type(kind, module, modules) {
                return Classified::Subject(Subject { name, declared }, kind);
            }
            let written = TypeExpr {
                kind: TypeExprKind::Named {
                    name: kind.to_string(),
                    type_args: Vec::new(),
                },
                span: param.span,
            };
            let ty = module
                .written_types()
                .resolve(&written, type_params)
                .unwrap_or_else(|| {
                    diagnostics.push(unresolved(purpose, param));
                    Type::Error
                });
            Classified::Value(name, ty)
        })
        .collect()
}

/// What a parameter of `kind`, written in `module`, is declared to be an
/// instance of; `None` for a kind that names no definition or trait.
fn subject_type<'p, 'm>(
    kind: &str,
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Option<SubjectType> {
    if kind == ANY_DEFINITION {
        return Some(SubjectType::Any);
    }
    if let Some(target) = module.sub_target(kind) {
        return Some(SubjectType::Definition(target.name));
    }
    let found = modules.trait_named(module, kind)?;
    Some(SubjectType::Trait(found.name))
}

impl PurposeParameters {
    pub(crate) fn of(classified: &[Classified<'_>]) -> Self {
        let mut parameters = Self {
            subjects: Vec::new(),
            values: Vec::new(),
        };
        for parameter in classified {
            match parameter {
                Classified::Subject(subject, _) => parameters.subjects.push(subject.clone()),
                Classified::Value(name, ty) => parameters.values.push((name.clone(), ty.clone())),
                Classified::Refused => {}
            }
        }
        parameters
    }
}

fn refused(param: &PurposeParam) -> Diagnostic {
    Diagnostic::error(format!(
        "a purpose's parameter may not be of kind {}",
        param.entity_kind
    ))
    .with_code(DiagnosticCode::PurposeParameterKindRefused)
    .with_label(DiagnosticLabel::new(param.span, "this parameter"))
}

fn unresolved(purpose: &str, param: &PurposeParam) -> Diagnostic {
    Diagnostic::error(format!(
        "in `{purpose}`: the type of `{}` does not resolve",
        param.name
    ))
    .with_code(DiagnosticCode::UnresolvedType)
    .with_label(DiagnosticLabel::new(param.span, "this parameter"))
}
