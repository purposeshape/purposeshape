//! What a sub's written type arguments give its target: the specialisation of
//! a generic definition they name, or the argument that names none.

use std::collections::HashMap;

use reify_ast::{MemberDecl, SubDecl, TypeExpr, TypeExprKind};
use reify_compiler::TopologyTemplate;
use reify_core::{DefinitionName, InstancePath, SourceSpan, Type};
use reify_ir::TypeParam;

use crate::group::held_branches;
use crate::inherited_members::{InheritedMember, inherited_members};
use crate::module_context::{ModuleContext, ModuleSet, SubTarget};
use crate::specialisation::Substitution;
use crate::table_collections::element_written;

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

/// What each sub of one definition's body resolves to, and the specialised
/// templates of the specialisations they name, which it owns; and the type
/// arguments a scope over the body registers, those of the owner's
/// substitution and of each specialisation a sub names, each once.
pub(crate) struct ResolvedSubs<'m> {
    specialised: Vec<(DefinitionName, TopologyTemplate)>,
    by_sub: HashMap<(SourceSpan, String), Resolution<'m>>,
    arguments: Vec<SubTarget<'m>>,
}

enum Resolution<'m> {
    /// A definition with no type parameters, or a generic one written over
    /// the owner's own type parameters.
    Target(SubTarget<'m>),
    /// The specialisation at this position of `specialised`.
    Specialised(usize),
    Unresolved(UnresolvedTypeArgument),
}

impl<'m> ResolvedSubs<'m> {
    /// What each sub of a definition's body resolves to: each sub its
    /// `inherited` members write, in the module of the trait that declares
    /// it, then each its own `members` write, in `declaring`, the module
    /// that declares the definition. The rest is as [`Self::of`] gives.
    pub(crate) fn of_body<'s>(
        inherited: &'s [InheritedMember<'_, 'm>],
        members: &'s [MemberDecl],
        declaring: &'s ModuleContext<'m>,
        owner: &TopologyTemplate,
        substitution: &Substitution,
        reader: &ModuleContext<'_>,
        modules: &ModuleSet<'_, 'm>,
    ) -> Self
    where
        'm: 's,
    {
        let inherited_subs = inherited
            .iter()
            .flat_map(|member| subs_written(member.decl).map(|sub| (sub, member.declared_in)));
        let own_subs = members
            .iter()
            .flat_map(subs_written)
            .map(|sub| (sub, declaring));
        Self::of(
            inherited_subs.chain(own_subs),
            owner,
            substitution,
            reader,
            modules,
        )
    }

    /// What each sub of `target`'s own body resolves to, over the type
    /// arguments its name gives, with type arguments spelled for `reader`;
    /// `None` when the program declares no body for it. What its inherited
    /// members report is reported where `target` itself is lowered.
    pub(crate) fn of_target<'p>(
        target: &SubTarget<'_>,
        reader: &ModuleContext<'_>,
        modules: &ModuleSet<'p, 'm>,
    ) -> Option<Self> {
        let declaring = modules.module(target.name.module())?;
        let written = target.name.name().as_str();
        let (bounds, members) = declaring.own_body(written)?;
        let generic = declaring.own_template(written)?;
        let substitution = Substitution::of(&target.name, generic, reader);
        let reported_where_lowered = &mut Vec::new();
        let inherited = inherited_members(
            &target.name,
            bounds,
            declaring,
            modules,
            reported_where_lowered,
        );
        Some(Self::of_body(
            &inherited,
            members,
            declaring,
            target.template,
            &substitution,
            reader,
            modules,
        ))
    }

    /// What each of `subs`, each written in its module in a body of the
    /// definition whose existing-compile template is `owner` and whose type
    /// parameters `substitution` gives, resolves to. A sub whose written
    /// target binds to no definition is absent. Each specialisation's
    /// template spells its type arguments for `reader`, the module whose
    /// bindings fill the registry of the scope over the body, which is not
    /// each sub's own module: a sub inherited from a trait is written in the
    /// trait's.
    pub(crate) fn of<'s>(
        subs: impl IntoIterator<Item = (&'s SubDecl, &'s ModuleContext<'m>)>,
        owner: &TopologyTemplate,
        substitution: &Substitution,
        reader: &ModuleContext<'_>,
        modules: &ModuleSet<'_, 'm>,
    ) -> Self
    where
        'm: 's,
    {
        let mut resolved = Self {
            specialised: Vec::new(),
            by_sub: HashMap::new(),
            arguments: Vec::new(),
        };
        for argument in substitution.arguments() {
            resolved.record_argument(argument, modules);
        }
        for (sub, module) in subs {
            let Some(target) = module.sub_target(element_written(sub)) else {
                continue;
            };
            let resolution = if target.template.type_params.is_empty() {
                Resolution::Target(target)
            } else {
                let written = Written {
                    arguments: written_arguments(sub),
                    span: sub.span,
                    owner,
                    substitution,
                    module,
                };
                match resolve(&written, &target, modules) {
                    Err(unresolved) => Resolution::Unresolved(unresolved),
                    Ok(name) if name.type_arguments().is_empty() => Resolution::Target(target),
                    Ok(name) => Resolution::Specialised(
                        resolved.specialised_at(name, &target, reader, modules),
                    ),
                }
            };
            resolved
                .by_sub
                .insert((sub.span, sub.name.clone()), resolution);
        }
        resolved
    }

    /// The position in `specialised` of `name`, which specialises `generic`,
    /// building its template the first time it is named, with its type
    /// arguments spelled for `reader`.
    fn specialised_at(
        &mut self,
        name: DefinitionName,
        generic: &SubTarget<'m>,
        reader: &ModuleContext<'_>,
        modules: &ModuleSet<'_, 'm>,
    ) -> usize {
        if let Some(at) = self
            .specialised
            .iter()
            .position(|(built, _)| *built == name)
        {
            return at;
        }
        let template = Substitution::of(&name, generic.template, reader).template(generic.template);
        for argument in name.type_arguments() {
            self.record_argument(argument, modules);
        }
        self.specialised.push((name, template));
        self.specialised.len() - 1
    }

    /// Record the type argument `argument`, with its template, the first
    /// time it is met. A type argument was resolved as a sub's target, so its
    /// declaring module has its template.
    fn record_argument(&mut self, argument: &DefinitionName, modules: &ModuleSet<'_, 'm>) {
        if self
            .arguments
            .iter()
            .any(|recorded| recorded.name == *argument)
        {
            return;
        }
        let template = modules
            .module(argument.module())
            .and_then(|module| module.own_template(argument.name().as_str()))
            .unwrap_or_else(|| {
                panic!(
                    "the type argument `{}` has a template in its declaring module",
                    InstancePath::new(argument.clone())
                )
            });
        self.arguments.push(SubTarget {
            name: argument.clone(),
            template,
        });
    }

    /// The type arguments a scope over the body registers, each with its
    /// template, in the order first met.
    pub(crate) fn arguments(&self) -> impl Iterator<Item = SubTarget<'_>> {
        self.arguments.iter().map(|argument| SubTarget {
            name: argument.name.clone(),
            template: argument.template,
        })
    }

    /// What the sub `name` written at `span` resolves to: the definition it
    /// instantiates with its template, or the type argument that gives
    /// none; `None` when its written target binds to no definition.
    pub(crate) fn target(
        &self,
        span: SourceSpan,
        name: &str,
    ) -> Option<Result<SubTarget<'_>, &UnresolvedTypeArgument>> {
        Some(match self.by_sub.get(&(span, name.to_string()))? {
            Resolution::Target(target) => Ok(SubTarget {
                name: target.name.clone(),
                template: target.template,
            }),
            Resolution::Specialised(at) => {
                let (name, template) = &self.specialised[*at];
                Ok(SubTarget {
                    name: name.clone(),
                    template,
                })
            }
            Resolution::Unresolved(unresolved) => Err(unresolved),
        })
    }
}

/// The subs `decl` writes: itself, or those its branches hold, at any depth.
/// A sub's braces hold none (PRD 5.7).
fn subs_written(decl: &MemberDecl) -> Box<dyn Iterator<Item = &SubDecl> + '_> {
    match decl {
        MemberDecl::Sub(sub) => Box::new(std::iter::once(sub)),
        _ => Box::new(
            held_branches(decl)
                .into_iter()
                .flatten()
                .flat_map(subs_written),
        ),
    }
}

/// The type arguments written for `sub`'s target. A keyed sub's target is its
/// element, so they are the element's own; a list sub's element is written
/// as its target, so it has none.
fn written_arguments(sub: &SubDecl) -> &[TypeExpr] {
    if sub.keyed_members.is_empty() {
        return &sub.type_args;
    }
    match sub.type_args.first().map(|element| &element.kind) {
        Some(TypeExprKind::Named { type_args, .. }) => type_args,
        _ => &[],
    }
}

/// The type arguments written for one sub, and where: at `span`, in
/// `module`, in a body of the definition whose existing-compile template is
/// `owner` and whose type parameters `substitution` gives.
struct Written<'w, 'm> {
    arguments: &'w [TypeExpr],
    span: SourceSpan,
    owner: &'w TopologyTemplate,
    substitution: &'w Substitution,
    module: &'w ModuleContext<'m>,
}

/// What `written` gives its generic `target`: the target specialised by one
/// definition per type parameter, in order, or the first argument that gives
/// none. A sub written over the owner's own type parameters, which no
/// substitution gives, is the target itself, as the generic's own entry
/// names it.
fn resolve(
    written: &Written<'_, '_>,
    target: &SubTarget<'_>,
    modules: &ModuleSet<'_, '_>,
) -> Result<DefinitionName, UnresolvedTypeArgument> {
    if written
        .arguments
        .iter()
        .any(|argument| names_an_unsubstituted_parameter(argument, written))
    {
        return Ok(target.name.clone());
    }
    let parameters = &target.template.type_params;
    let arguments = (0..parameters.len().max(written.arguments.len()))
        .map(|position| {
            let argument = match (parameters.get(position), written.arguments.get(position)) {
                (None, _) => Err(TypeArgumentProblem::NotADefinition),
                (Some(_), Some(argument)) => match &argument.kind {
                    TypeExprKind::Auto { .. } => {
                        chosen(written, position).ok_or(TypeArgumentProblem::NotChosen)
                    }
                    _ => written_definition(argument, written)
                        .ok_or(TypeArgumentProblem::NotADefinition),
                },
                (Some(parameter), None) => {
                    defaulted(parameter, target, modules).ok_or(TypeArgumentProblem::NotADefinition)
                }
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

/// Whether `argument` names, bare or at any depth of its own type arguments,
/// one of the owner's own type parameters that the owner's substitution
/// gives no argument.
fn names_an_unsubstituted_parameter(argument: &TypeExpr, written: &Written<'_, '_>) -> bool {
    match &argument.kind {
        TypeExprKind::Named { name, type_args } if type_args.is_empty() => {
            written.substitution.argument(name).is_none()
                && written
                    .owner
                    .type_params
                    .iter()
                    .any(|param| param.name == *name)
        }
        TypeExprKind::Named { type_args, .. } => type_args
            .iter()
            .any(|nested| names_an_unsubstituted_parameter(nested, written)),
        _ => false,
    }
}

/// The existing compile's choice for the `auto` at `position`: the
/// definition it rewrote the placeholder of the owner's sub at the same span
/// to, when it chose one.
fn chosen(written: &Written<'_, '_>, position: usize) -> Option<DefinitionName> {
    let sub = written
        .owner
        .sub_components
        .iter()
        .find(|sub| sub.span == written.span)?;
    match sub.type_args.get(position)? {
        Type::StructureRef(name) => definition_without_parameters(name, written.module),
        _ => None,
    }
}

/// The definition a written argument names, when it is a bare name: the
/// argument the owner's substitution gives a type parameter of that name,
/// else the definition it binds to.
fn written_definition(argument: &TypeExpr, written: &Written<'_, '_>) -> Option<DefinitionName> {
    match &argument.kind {
        TypeExprKind::Named { name, type_args } if type_args.is_empty() => written
            .substitution
            .argument(name)
            .cloned()
            .or_else(|| definition_without_parameters(name, written.module)),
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
