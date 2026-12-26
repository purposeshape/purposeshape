//! A `purpose Name(args)` line of a definition (PRD 5.4; D2, D9, D10(e)):
//! the purpose it applies, bound as the existing compile binds the name;
//! each argument matched to a parameter, positionally and then by name;
//! each subject's argument read as a place, of the definition or trait the
//! subject is declared of; and each value argument a call-form argument of
//! the applier's text, whose unit the applier compiles.

use std::collections::HashSet;

use reify_ast::{Expr, PurposeApplicationDecl, PurposeParam};
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, PathName, PathStep, SourceSpan,
    Type,
};

use crate::inherited_members::conforms_to;
use crate::module_context::{ModuleSet, ResolvedPurpose};
use crate::purpose_parameters::{self, Classified, SubjectType};
use crate::subject_path::{self, InstanceOf};
use crate::subject_reads::SubjectCheck;
use crate::unit::{self, Argument, UnitScope, UnitSink};

/// What a well-formed application applies: the purpose, and each of its
/// subjects, in the order declared, with the steps from the applying
/// instance to the place the application binds it to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppliedPurpose {
    pub purpose: DefinitionName,
    pub subjects: Vec<(PathName, Vec<PathStep>)>,
}

/// An application line, lowered: what it applies, `None` for one that is
/// reported; its value arguments, in the order of the purpose's
/// parameters; and its subjects typed `Structure` or a trait, whose reads
/// are checked once every unit is typed. The last two are empty for one
/// that is reported.
#[derive(Default)]
pub(crate) struct Application {
    pub(crate) applied: Option<AppliedPurpose>,
    pub(crate) arguments: Vec<Argument>,
    pub(crate) subject_checks: Vec<SubjectCheck>,
}

/// The application `decl`, written in the text of `applier`, whose value
/// arguments' units compile in `own` when given. A purpose it cannot bind,
/// an argument no parameter takes, a parameter given no argument, and a
/// subject argument that names no instance, or one of another definition
/// than its subject is declared of, are each reported.
pub(crate) fn lower<'t, 'p, 'm>(
    decl: &PurposeApplicationDecl,
    applier: InstanceOf<'t, 'p, 'm>,
    modules: &ModuleSet<'p, 'm>,
    own: Option<&UnitScope<'_, '_>>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Application
where
    'm: 't,
{
    let Some(purpose) = modules.purpose_named(applier.module, &decl.name) else {
        diagnostics.push(unknown_purpose(decl));
        return Application::default();
    };
    let params = &purpose.decl.params;
    let classified = classified(&purpose, modules);
    let Some(given) = matched(decl, params, &classified, diagnostics) else {
        return Application::default();
    };
    let mut subjects = Vec::new();
    let mut subject_checks = Vec::new();
    let mut values = Vec::new();
    let mut value_types = Vec::new();
    let mut well_formed = true;
    for ((param, parameter), argument) in params.iter().zip(&classified).zip(given) {
        let Some(argument) = argument else {
            continue;
        };
        match parameter {
            Classified::Subject(subject, _) => {
                match subject_path::place(argument, applier.clone(), modules) {
                    Ok(place) if fits(&subject.declared, &place.instance, modules) => {
                        if !matches!(subject.declared, SubjectType::Definition(_)) {
                            subject_checks.push(SubjectCheck {
                                applier: applier.definition.clone(),
                                purpose: purpose.name.clone(),
                                subject: subject.name.clone(),
                                bound: place.instance.definition.clone(),
                                written: subject_path::written(&place.steps),
                                span: decl.span,
                            });
                        }
                        subjects.push((subject.name.clone(), place.steps));
                    }
                    Ok(place) => {
                        well_formed = false;
                        diagnostics.push(of_another_definition(
                            decl,
                            param,
                            &place.instance.definition,
                            argument.span,
                        ));
                    }
                    Err(reported) => {
                        well_formed = false;
                        diagnostics.extend(reported);
                    }
                }
            }
            Classified::Value(name, ty) => {
                values.push((param.name.clone(), argument.clone()));
                value_types.push((name.as_str(), ty));
            }
            Classified::Refused => {}
        }
    }
    if !well_formed {
        return Application::default();
    }
    let value_type = |parameter: &str| {
        value_types
            .iter()
            .find(|(name, _)| *name == parameter)
            .map(|(_, ty)| *ty)
            .filter(|ty| **ty != Type::Error)
    };
    let arguments = unit::call_arguments(
        &values,
        &decl.name,
        applier.module,
        own,
        value_type,
        diagnostics,
        sink,
    );
    Application {
        applied: Some(AppliedPurpose {
            purpose: purpose.name,
            subjects,
        }),
        arguments,
        subject_checks,
    }
}

/// The parameters of `purpose`, classified as its declaration classifies
/// them; what that reports is reported there, not at each application.
fn classified<'p, 'm>(
    purpose: &ResolvedPurpose<'p, 'm>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<Classified<'m>> {
    let type_params: HashSet<String> = purpose
        .decl
        .type_params
        .iter()
        .map(|param| param.name.clone())
        .collect();
    let mut reported_at_declaration = Vec::new();
    purpose_parameters::classified(
        &purpose.decl.name,
        &purpose.decl.params,
        &type_params,
        purpose.module,
        modules,
        &mut reported_at_declaration,
    )
}

/// The argument `decl` writes for each of `params`, positional arguments
/// in order and then each named one by its name; `None` when an argument
/// takes no parameter, or a parameter not of a refused kind takes none,
/// each reported.
fn matched<'d>(
    decl: &'d PurposeApplicationDecl,
    params: &[PurposeParam],
    classified: &[Classified<'_>],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<Option<&'d Expr>>> {
    let mut given: Vec<Option<&Expr>> = vec![None; params.len()];
    let mut well_formed = true;
    let mut next_position = 0;
    for (argument, label) in decl.args.iter().zip(&decl.arg_names) {
        let taken_by = match label {
            None => {
                next_position += 1;
                Some(next_position - 1).filter(|at| *at < params.len())
            }
            Some(label) => params.iter().position(|param| param.name == *label),
        };
        match taken_by {
            Some(at) if given[at].is_none() => given[at] = Some(argument),
            Some(at) => {
                well_formed = false;
                diagnostics.push(given_twice(decl, &params[at], argument.span));
            }
            None => {
                well_formed = false;
                diagnostics.push(no_parameter(decl, label.as_deref(), argument.span));
            }
        }
    }
    for ((param, parameter), argument) in params.iter().zip(classified).zip(&given) {
        if argument.is_none() && !matches!(parameter, Classified::Refused) {
            well_formed = false;
            diagnostics.push(missing(decl, param));
        }
    }
    well_formed.then_some(given)
}

/// Whether an instance of `instance`'s definition fits a subject declared
/// of `declared`.
fn fits(
    declared: &SubjectType,
    instance: &InstanceOf<'_, '_, '_>,
    modules: &ModuleSet<'_, '_>,
) -> bool {
    match declared {
        SubjectType::Any => true,
        SubjectType::Definition(definition) => instance.definition == *definition,
        SubjectType::Trait(wanted) => conforms_to(
            &instance.definition,
            &instance.template.trait_bounds,
            instance.module,
            modules,
            wanted,
        ),
    }
}

fn error(code: DiagnosticCode, message: String, span: SourceSpan, label: &str) -> Diagnostic {
    Diagnostic::error(message)
        .with_code(code)
        .with_label(DiagnosticLabel::new(span, label))
}

fn unknown_purpose(decl: &PurposeApplicationDecl) -> Diagnostic {
    error(
        DiagnosticCode::UnknownPurpose,
        format!("unknown purpose `{}`", decl.name),
        decl.span,
        "this application",
    )
}

fn no_parameter(
    decl: &PurposeApplicationDecl,
    label: Option<&str>,
    span: SourceSpan,
) -> Diagnostic {
    let message = match label {
        Some(label) => format!("purpose `{}` has no parameter `{label}`", decl.name),
        None => format!("purpose `{}` has no parameter for this argument", decl.name),
    };
    error(
        DiagnosticCode::PurposeArgumentUnknown,
        message,
        span,
        "this argument",
    )
}

fn given_twice(
    decl: &PurposeApplicationDecl,
    param: &PurposeParam,
    span: SourceSpan,
) -> Diagnostic {
    error(
        DiagnosticCode::PurposeArgumentUnknown,
        format!(
            "purpose `{}` has no parameter left for this argument: `{}` is given already",
            decl.name, param.name
        ),
        span,
        "this argument",
    )
}

fn missing(decl: &PurposeApplicationDecl, param: &PurposeParam) -> Diagnostic {
    error(
        DiagnosticCode::PurposeArgumentMissing,
        format!(
            "purpose `{}` is applied without its parameter `{}`",
            decl.name, param.name
        ),
        decl.span,
        "this application",
    )
}

fn of_another_definition(
    decl: &PurposeApplicationDecl,
    param: &PurposeParam,
    given: &DefinitionName,
    span: SourceSpan,
) -> Diagnostic {
    error(
        DiagnosticCode::ArgTypeMismatch,
        format!(
            "purpose `{}` declares its subject `{}` of `{}`, and this is an instance of `{}`",
            decl.name,
            param.name,
            param.entity_kind,
            given.name().as_str()
        ),
        span,
        "this subject",
    )
}
