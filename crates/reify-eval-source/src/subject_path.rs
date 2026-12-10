//! A purpose application's subject argument, read as a place (PRD D2,
//! D10(e)): `self`, or a sub of the applying instance, named by `self.` or
//! by its bare name, then subs and elements below it, an element named by a
//! literal index or key. Each step is read against the existing compile's
//! template of the definition the instance before it is of, so a name
//! resolves as a read of it in that definition's text does.

use reify_ast::{Expr, ExprKind};
use reify_compiler::{SubComponentDecl, TopologyTemplate};
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, PathElement, PathKey, PathStep,
    SourceSpan, Type,
};

use crate::definition_scope::{declares, template_cell_type};
use crate::module_context::{ModuleContext, ModuleSet, identifier};

/// An instance a subject can be bound to: of which definition, and where
/// that definition is declared.
#[derive(Clone)]
pub(crate) struct InstanceOf<'t, 'p, 'm> {
    pub(crate) definition: DefinitionName,
    pub(crate) template: &'t TopologyTemplate,
    pub(crate) module: &'p ModuleContext<'m>,
}

/// The place a subject argument names: the steps from the applying
/// instance to it, and the instance there.
pub(crate) struct SubjectPlace<'t, 'p, 'm> {
    pub(crate) steps: Vec<PathStep>,
    pub(crate) instance: InstanceOf<'t, 'p, 'm>,
}

/// One step a subject argument writes, before it is read.
enum Written<'e> {
    Member(&'e str),
    Element(&'e Expr),
}

/// The place `argument`, written in the text of `applier`, names. An
/// argument that names no instance is reported; `Err(None)` where a
/// definition on the way does not resolve, which its sub reports.
pub(crate) fn place<'t, 'p, 'm>(
    argument: &Expr,
    applier: InstanceOf<'t, 'p, 'm>,
    modules: &ModuleSet<'p, 'm>,
) -> Result<SubjectPlace<'t, 'p, 'm>, Option<Diagnostic>>
where
    'm: 't,
{
    let span = argument.span;
    let mut written = Vec::new();
    if !steps_written(argument, &mut written) {
        return Err(Some(not_an_instance(span)));
    }
    let mut at = applier;
    let mut steps = Vec::new();
    let mut written = written.into_iter();
    while let Some(step) = written.next() {
        let Written::Member(name) = step else {
            return Err(Some(not_an_instance(span)));
        };
        let Some(sub) = at
            .template
            .sub_components
            .iter()
            .find(|sub| sub.name == name)
        else {
            return Err(Some(if declares(at.template, name) {
                held_in_a_cell(name, template_cell_type(at.template, name), span)
            } else {
                member_not_found(&at.definition, name, span)
            }));
        };
        steps.push(PathStep::Member(identifier(name)));
        if sub.is_collection || !sub.keyed_members.is_empty() {
            let Some(Written::Element(index)) = written.next() else {
                return Err(Some(whole_collection(sub, span)));
            };
            steps.push(PathStep::Element(element(sub, index, span)?));
        }
        at = sub_instance(&at, sub, modules).ok_or(None)?;
    }
    Ok(SubjectPlace {
        steps,
        instance: at,
    })
}

/// The place `steps` reach from the applying instance, as a subject naming
/// it is written: `self`, then each sub and element.
pub(crate) fn written(steps: &[PathStep]) -> String {
    let mut written = String::from("self");
    for step in steps {
        match step {
            PathStep::Member(name) => {
                written.push('.');
                written.push_str(name.as_str());
            }
            PathStep::Element(PathElement::Index(index)) => {
                written.push_str(&format!("[{index}]"));
            }
            PathStep::Element(PathElement::Key(key)) => {
                written.push_str(&format!("[\"{}\"]", key.as_str()));
            }
            other => panic!("a subject's place steps only to subs and elements, not {other:?}"),
        }
    }
    written
}

/// Adds to `into` the steps `argument` writes from the applying instance;
/// whether it is written as a place at all.
fn steps_written<'e>(argument: &'e Expr, into: &mut Vec<Written<'e>>) -> bool {
    match &argument.kind {
        ExprKind::Ident(name) if name == "self" => true,
        ExprKind::Ident(name) => {
            into.push(Written::Member(name));
            true
        }
        ExprKind::MemberAccess { object, member } => {
            let written = steps_written(object, into);
            into.push(Written::Member(member));
            written
        }
        ExprKind::IndexAccess { object, index } => {
            let written = steps_written(object, into);
            into.push(Written::Element(index));
            written
        }
        _ => false,
    }
}

/// The element of the collection `sub` that `index` names: a list's by a
/// literal `Int`, a keyed one's by a literal key it writes.
fn element(
    sub: &SubComponentDecl,
    index: &Expr,
    span: SourceSpan,
) -> Result<PathElement, Option<Diagnostic>> {
    match (&index.kind, sub.keyed_members.is_empty()) {
        (ExprKind::NumberLiteral { value, is_real }, true)
            if !*is_real && *value >= 0.0 && value.fract() == 0.0 =>
        {
            Ok(PathElement::Index(*value as u64))
        }
        (ExprKind::StringLiteral(key), false) => {
            if sub.keyed_members.iter().any(|written| written.0 == *key) {
                Ok(PathElement::Key(PathKey::new(key.as_str())))
            } else {
                Err(Some(key_not_found(sub, key, span)))
            }
        }
        _ => Err(Some(not_a_literal(sub, span))),
    }
}

/// The instance of `sub`'s definition, or its element's, a sub of `at`'s;
/// `None` when its written definition does not resolve.
fn sub_instance<'t, 'p, 'm>(
    at: &InstanceOf<'t, 'p, 'm>,
    sub: &SubComponentDecl,
    modules: &ModuleSet<'p, 'm>,
) -> Option<InstanceOf<'t, 'p, 'm>>
where
    'm: 't,
{
    let target = at.module.sub_target(sub.element_structure_name())?;
    let module = modules.module(target.name.module())?;
    Some(InstanceOf {
        definition: target.name,
        template: target.template,
        module,
    })
}

const MUST_NAME: &str =
    "a purpose's subject must name an instance (`self`, or a sub or element below it)";

fn subject_error(message: String, span: SourceSpan) -> Diagnostic {
    Diagnostic::error(message)
        .with_code(DiagnosticCode::PurposeSubjectNotAnInstance)
        .with_label(DiagnosticLabel::new(span, "this subject"))
}

fn not_an_instance(span: SourceSpan) -> Diagnostic {
    subject_error(MUST_NAME.to_string(), span)
}

fn held_in_a_cell(name: &str, held: Option<&Type>, span: SourceSpan) -> Diagnostic {
    let instead = match held {
        Some(Type::StructureRef(definition)) => format!("; write `sub {name} : {definition}`"),
        _ => String::new(),
    };
    subject_error(
        format!("{MUST_NAME}, not a value held in a cell{instead}"),
        span,
    )
}

fn whole_collection(sub: &SubComponentDecl, span: SourceSpan) -> Diagnostic {
    let one = match sub.keyed_members.first() {
        Some(key) => format!("\"{}\"", key.0),
        None => "0".to_string(),
    };
    subject_error(
        format!(
            "{MUST_NAME}, not the whole collection `{name}`; name one element, as \
             `self.{name}[{one}]`",
            name = sub.name
        ),
        span,
    )
}

fn not_a_literal(sub: &SubComponentDecl, span: SourceSpan) -> Diagnostic {
    subject_error(
        format!(
            "a purpose's subject names an element of `{}` by an index that is not a literal; \
             write a literal index or key",
            sub.name
        ),
        span,
    )
}

fn key_not_found(sub: &SubComponentDecl, key: &str, span: SourceSpan) -> Diagnostic {
    Diagnostic::error(format!(
        "the keyed sub `{}` has no entry \"{key}\"",
        sub.name
    ))
    .with_code(DiagnosticCode::StructureMemberNotFound)
    .with_label(DiagnosticLabel::new(span, "this subject"))
}

fn member_not_found(definition: &DefinitionName, name: &str, span: SourceSpan) -> Diagnostic {
    Diagnostic::error(format!(
        "`{}` has no member `{name}`",
        definition.name().as_str()
    ))
    .with_code(DiagnosticCode::StructureMemberNotFound)
    .with_label(DiagnosticLabel::new(span, "this subject"))
}
