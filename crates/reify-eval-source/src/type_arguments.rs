//! What a sub's written type arguments give its target: the specialisation of
//! a generic definition they name, or the argument that names none.

use reify_ast::{SubDecl, TypeExpr, TypeExprKind};
use reify_compiler::TopologyTemplate;
use reify_core::{DefinitionName, SourceSpan, Type};
use reify_ir::TypeParam;

use crate::module_context::{ModuleContext, ModuleSet, SubTarget};

/// A type argument of a sub whose target is generic that gives no
/// definition: the sub instantiates nothing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnresolvedTypeArgument {
    /// The generic target.
    pub definition: DefinitionName,
    /// Which of the target's type arguments, counted from 0.
    pub position: u32,
    pub problem: TypeArgumentProblem,
}

/// Why a type argument gives no definition.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeArgumentProblem {
    /// An `auto` the existing compile could not choose.
    NotChosen,
    /// A written or defaulted argument that names no definition the second
    /// output specialises over: a trait, a quantity, a generic or a generic
    /// applied to arguments, an unknown name, no argument and no default, or
    /// an argument with no parameter.
    NotADefinition,
}

/// The type arguments written for `sub`'s target. A keyed sub's target is its
/// element, written as its first type argument, so they are the element's
/// own; a list sub's element is written as its target, so it has none.
pub(crate) fn written_arguments(sub: &SubDecl) -> &[TypeExpr] {
    if sub.keyed_members.is_empty() {
        return &sub.type_args;
    }
    match sub.type_args.first().map(|element| &element.kind) {
        Some(TypeExprKind::Named { type_args, .. }) => type_args,
        _ => &[],
    }
}

/// What the type arguments `written` for the sub at `span`, written in
/// `module` in a body of the definition whose existing-compile template is
/// `owner`, give its generic `target`: the target specialised by one
/// definition per type parameter, in order, or the first argument that gives
/// none. A sub written over the owner's own type parameters is the target
/// itself, as the generic's own entry names it.
pub(crate) fn resolve(
    written: &[TypeExpr],
    span: SourceSpan,
    target: &SubTarget<'_>,
    owner: &TopologyTemplate,
    module: &ModuleContext<'_>,
    modules: &ModuleSet<'_, '_>,
) -> Result<DefinitionName, UnresolvedTypeArgument> {
    if written
        .iter()
        .any(|argument| names_a_parameter_of(argument, owner))
    {
        return Ok(target.name.clone());
    }
    let parameters = &target.template.type_params;
    let arguments = (0..parameters.len().max(written.len()))
        .map(|position| {
            let argument =
                match (parameters.get(position), written.get(position)) {
                    (None, _) => Err(TypeArgumentProblem::NotADefinition),
                    (Some(_), Some(argument)) => match &argument.kind {
                        TypeExprKind::Auto { .. } => chosen(owner, span, position, module)
                            .ok_or(TypeArgumentProblem::NotChosen),
                        _ => written_definition(argument, module)
                            .ok_or(TypeArgumentProblem::NotADefinition),
                    },
                    (Some(parameter), None) => defaulted(parameter, target, modules)
                        .ok_or(TypeArgumentProblem::NotADefinition),
                };
            argument.map_err(|problem| UnresolvedTypeArgument {
                definition: target.name.clone(),
                position: u32::try_from(position).expect("a sub writes few type arguments"),
                problem,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(target.name.clone().with_type_arguments(arguments))
}

/// Whether `argument` is a bare name of one of `owner`'s own type
/// parameters.
fn names_a_parameter_of(argument: &TypeExpr, owner: &TopologyTemplate) -> bool {
    match &argument.kind {
        TypeExprKind::Named { name, type_args } if type_args.is_empty() => {
            owner.type_params.iter().any(|param| param.name == *name)
        }
        _ => false,
    }
}

/// The existing compile's choice for the `auto` at `position` of the sub at
/// `span`: the definition it rewrote the placeholder to, when it chose one.
fn chosen(
    owner: &TopologyTemplate,
    span: SourceSpan,
    position: usize,
    module: &ModuleContext<'_>,
) -> Option<DefinitionName> {
    let sub = owner.sub_components.iter().find(|sub| sub.span == span)?;
    match sub.type_args.get(position)? {
        Type::StructureRef(name) => definition_without_parameters(name, module),
        _ => None,
    }
}

/// The definition a written argument names, when it is a bare name.
fn written_definition(argument: &TypeExpr, module: &ModuleContext<'_>) -> Option<DefinitionName> {
    match &argument.kind {
        TypeExprKind::Named { name, type_args } if type_args.is_empty() => {
            definition_without_parameters(name, module)
        }
        _ => None,
    }
}

/// The definition `parameter`'s declared default names, resolved where
/// `target` is declared.
fn defaulted(
    parameter: &TypeParam,
    target: &SubTarget<'_>,
    modules: &ModuleSet<'_, '_>,
) -> Option<DefinitionName> {
    let Some(Type::StructureRef(name)) = &parameter.default else {
        return None;
    };
    definition_without_parameters(name, modules.module(target.name.module())?)
}

/// The definition `name` binds to in `module` as a sub's target, when it has
/// no type parameters of its own.
fn definition_without_parameters(name: &str, module: &ModuleContext<'_>) -> Option<DefinitionName> {
    module
        .sub_target(name)
        .filter(|target| target.template.type_params.is_empty())
        .map(|target| target.name)
}
