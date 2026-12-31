//! The scope a unit of source compiles in, built from the existing compile's
//! template of the definition whose instance it reads, or from a purpose's
//! own cells, and the templates the modules its names bind in see.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use reify_compiler::{
    CompilationScope, CompiledField, CompiledFunction, CompiledModule, CompiledPort, EnumTable,
    GuardedDeclGroup, ModuleEnvView, ModuleEnvs, ModuleProvider, SubComponentDecl,
    TopologyTemplate, TraitContracts, UnitRegistry, ValueCellDecl, source_unit_cell_type,
};
use reify_core::{DefinitionName, ModulePath, SourceSpan, Type};

use crate::module_context::{ModuleContext, SubTarget};
use crate::structure_names;
use crate::type_arguments::ResolvedSubs;

/// What one unit's expressions resolve names against: the existing compile's
/// template of the definition whose instance its own names read, the
/// definition each bare name binds to, the units its quantities name and the
/// trait contracts its calls and type parameters read, held together so that
/// a scope is never built over another registry.
pub(crate) struct DefinitionNames<'t, 'm> {
    own: Own<'t>,
    units: &'t UnitRegistry,
    /// The contracts of the module whose text the unit is: a trait-qualified
    /// call names a trait there. For a member inherited from a trait, the
    /// conformer's module's instead (see [`Self::own`]).
    calls: &'t TraitContracts,
    /// The path of the module whose contracts `calls` are: the path of the
    /// env these names are to the scope ([`ModuleEnvView::path`]), which
    /// keys a trait instance call whose conformer the registry does not hold
    /// (PRD cross-module-lexical-scoping C-I7). The scope's env is these
    /// names themselves, not that module's `ModuleEnv`: the module's context
    /// binds over the whole stdlib tier, where the env binds the existing
    /// compile's effective prelude, so the context keeps its own bindings
    /// until #11206. That includes the enums and functions a unit resolves
    /// against: they are its text module's, which
    /// `reify_compiler::compile_source_unit` installs over these names, so
    /// these names' own enum and function tables are empty
    /// ([`ModuleEnvView::enum_table`], [`ModuleEnvView::function_table`]).
    path: &'m ModulePath,
    /// The module-environment provider of that module, which the scope
    /// carries (`CompilationScope::provider`, C-E4): a [`TextProvider`],
    /// which builds nothing until a lookup, boxed as the seam's trait object,
    /// which keeps these names covariant where the provider, which memoises,
    /// is not.
    provider: Box<dyn ModuleProvider + 't>,
    /// The contracts of the module that declares `own`, where its type
    /// parameters' bounds are written.
    bounds: &'t TraitContracts,
    /// The top-level fields a bare name binds to in the module whose scope
    /// the unit compiles in, as `calls` is chosen: a definition's own unit
    /// names its module's fields, an inherited member the conformer's, not
    /// the trait's, and a sub's braces the writer's.
    fields: &'t [&'m CompiledField],
    /// The meta block a `meta.key` read resolves against: the existing
    /// compile's record of `own`'s block (`TopologyTemplate::meta`) for a
    /// unit of `own`'s own text or a member it inherits, as the existing
    /// compile reads the conformer's block; `None` in a sub's braces, where
    /// the existing compile reads the writer's block but the read would name
    /// the sub's definition, and in a purpose's body, which has no block.
    meta: Option<&'t HashMap<String, String>>,
    /// The definition each bare name binds to: as a constructor call's
    /// definition, or as the target a read through a sub walks into.
    bound: HashMap<String, SubTarget<'m>>,
    /// The templates of `bound`, as the compile scope takes them. A read
    /// through a sub walks this registry, so it holds the sub's own target, of
    /// any kind. It is also the scope's constructor view
    /// (`CompilationScope::module`, C-E5); a call is lowered as a constructor
    /// only for a structure entry.
    registry: HashMap<String, &'m TopologyTemplate>,
    /// The name each sub of `own` whose target resolves is registered under,
    /// by its span and name.
    sub_keys: HashMap<(SourceSpan, String), String>,
}

/// What a unit's own names are the members of.
#[derive(Clone, Copy)]
enum Own<'t> {
    /// A structure or occurrence definition, by its existing-compile template.
    Definition(&'t TopologyTemplate),
    /// A purpose, which has no template: its own cells are its value
    /// parameters and `let`s, each with its type; `traits` are the member
    /// types of each trait a subject of it is typed by.
    Purpose {
        name: &'t str,
        cells: &'t [(String, Type)],
        traits: &'t [(String, HashMap<String, Type>)],
    },
}

impl<'t, 'm> DefinitionNames<'t, 'm> {
    /// The names of a unit written in the text of the definition `own`,
    /// declared in `module`: the module's constructor view, with the target
    /// each of `own`'s subs and match arms binds to in `module` in place of
    /// its name's entry. Its quantities name `module`'s units, and its calls
    /// and type parameters read `module`'s trait contracts.
    ///
    /// A member `own` inherits from a trait compiles on these names too, so
    /// its unit binds its constructor names and quantities, and reads its
    /// trait calls, in `module`, the conformer's module. The functions and
    /// enums it names bind in its text's module, the trait's.
    ///
    /// Each of `own`'s subs binds to its target as `subs` resolves it, and
    /// every type argument `own` or its subs' targets are substituted with
    /// binds under its registered name. A type argument spelled plainly
    /// (`structure_names::spelling`) is a name `module` already binds to it.
    pub(crate) fn own(
        own: &'t TopologyTemplate,
        module: &'t ModuleContext<'m>,
        subs: &'m ResolvedSubs<'m>,
    ) -> Self {
        let (bound, sub_keys) = own_bindings(own, module, subs);
        Self {
            meta: Some(&own.meta),
            ..Self::over(Own::Definition(own), module, module, bound, sub_keys)
        }
    }

    /// The names of a unit written in the body of the purpose `name`,
    /// declared in `module`: the module's constructor view. Its own names are
    /// `cells`, the purpose's value parameters and `let`s; a member of a
    /// subject typed by one of `traits` is typed as the trait declares it.
    pub(crate) fn purpose(
        name: &'t str,
        cells: &'t [(String, Type)],
        traits: &'t [(String, HashMap<String, Type>)],
        module: &'t ModuleContext<'m>,
    ) -> Self {
        let bound = module
            .constructors()
            .map(|(written, definition)| (written.to_string(), definition))
            .collect();
        let own = Own::Purpose {
            name,
            cells,
            traits,
        };
        Self::over(own, module, module, bound, HashMap::new())
    }

    /// The names of a unit written in a sub's braces: in the text of
    /// `writer`, in the module `text`, about an instance of the sub's
    /// `target`, declared in `target_module`. Its own names are the target's
    /// members. A bare name binds as the writer's own text binds it: `text`'s
    /// constructor view, with the target each of `writer`'s subs and match
    /// arms binds to in `text`, which a read through `self` reaches. Over
    /// that, a name the target's subs and match arms write binds as
    /// `target_module` binds it, which a read through the target's own
    /// members reaches. Its quantities name `text`'s units, its calls read
    /// `text`'s trait contracts, and the target's type parameters read
    /// `target_module`'s.
    ///
    /// `None` when the target's module binds a name to another definition
    /// than the writer's text does: the compile scope holds one registry for
    /// both.
    ///
    /// The writer's subs bind as `writer_subs` resolves them, and the
    /// target's as `target_subs` does. Every type argument the writer, the
    /// target or their subs' targets are substituted with binds under its
    /// registered name. A type argument spelled plainly
    /// (`structure_names::spelling`) is a name the scope already binds to it.
    pub(crate) fn braces(
        target: &SubTarget<'m>,
        target_module: &'t ModuleContext<'m>,
        writer: (&TopologyTemplate, &'m ResolvedSubs<'m>),
        text: &'t ModuleContext<'m>,
        target_subs: &'m ResolvedSubs<'m>,
    ) -> Option<Self> {
        let (mut bound, _) = own_bindings(writer.0, text, writer.1);
        let (target_bound, sub_keys) = sub_bindings(target.template, target_module, target_subs);
        for (written, definition) in target_bound {
            if bound
                .get(&written)
                .is_some_and(|writers| writers.name != definition.name)
            {
                return None;
            }
            bound.insert(written, definition);
        }
        bound.extend(type_argument_bindings(target_subs));
        Some(Self::over(
            Own::Definition(target.template),
            text,
            target_module,
            bound,
            sub_keys,
        ))
    }

    /// The names of a unit about an instance of `own`, declared in
    /// `declaring`, written in the text of `text`, with `bound` its bindings.
    fn over(
        own: Own<'t>,
        text: &'t ModuleContext<'m>,
        declaring: &'t ModuleContext<'m>,
        bound: HashMap<String, SubTarget<'m>>,
        sub_keys: HashMap<(SourceSpan, String), String>,
    ) -> Self {
        let registry = bound
            .iter()
            .map(|(written, definition)| (written.clone(), definition.template))
            .collect();
        Self {
            own,
            units: text.unit_registry(),
            calls: text.trait_contracts(),
            path: text.path(),
            provider: Box::new(TextProvider::of(text)),
            bounds: declaring.trait_contracts(),
            fields: text.fields(),
            meta: None,
            bound,
            registry,
            sub_keys,
        }
    }

    /// The scope the unit's expressions compile in.
    ///
    /// A definition's scope binds the fields of [`Self::fields`] as the
    /// existing compile binds them in an entity's scope, under each member it
    /// registers: the existing compile registers its fields first and lets a
    /// member of the same name replace one, so a field is registered here
    /// last, where no member holds its name. A purpose's body binds none, as
    /// the existing compile's purpose compile binds none.
    ///
    /// Where [`Self::meta`] is a block, the scope has it, so a `meta.key`
    /// read of a key it holds compiles as the existing compile compiles it;
    /// an empty block reads as none, since the template does not tell an
    /// empty `meta {}` from no block.
    pub(crate) fn scope(&self) -> CompilationScope<'_> {
        let mut scope = match self.own {
            Own::Definition(own) => {
                let mut scope = scope_over(own, self);
                register_fields(&mut scope, self.fields);
                if let Some(meta) = self.meta {
                    scope.meta_entries = meta.clone();
                    scope.has_meta_block = !meta.is_empty();
                }
                self.bounds.apply_bounds(&mut scope, type_param_bounds(own));
                scope
            }
            Own::Purpose {
                name,
                cells,
                traits,
            } => purpose_scope_over(name, cells, traits, self),
        };
        self.calls.apply_calls(&mut scope);
        scope
    }

    /// The template of the definition the unit's own names are the members
    /// of; `None` for a purpose's.
    pub(crate) fn template(&self) -> Option<&'t TopologyTemplate> {
        match self.own {
            Own::Definition(own) => Some(own),
            Own::Purpose { .. } => None,
        }
    }

    /// The type of the own cell `name`, as the scope registers it.
    pub(crate) fn cell_type(&self, name: &str) -> Option<&'t Type> {
        match self.own {
            Own::Definition(own) => template_cell_type(own, name),
            Own::Purpose { cells, .. } => cells
                .iter()
                .find(|(cell, _)| cell == name)
                .map(|(_, ty)| ty),
        }
    }

    /// The definition a constructor call of `written`, compiled in
    /// [`Self::scope`], makes an instance of: it reads the same bindings as
    /// the scope's constructor view.
    pub(crate) fn constructed(&self, written: &str) -> Option<DefinitionName> {
        self.bound
            .get(written)
            .map(|definition| definition.name.clone())
    }
}

/// The env a unit's scope carries: its text module's path, and the unit's
/// own bindings as its constructor view and member-walk registry, so every
/// call the scope lowers as a constructor names a definition the unit binds.
/// It binds no enum and no function: a unit's enums and functions are its
/// text module's, which `reify_compiler::compile_source_unit` installs over
/// this env, until #11206.
impl ModuleEnvView for DefinitionNames<'_, '_> {
    fn path(&self) -> &ModulePath {
        self.path
    }

    fn constructor(&self, name: &str) -> Option<&TopologyTemplate> {
        self.registry.get(name).copied()
    }

    fn template_registry(&self) -> Option<&HashMap<String, &TopologyTemplate>> {
        Some(&self.registry)
    }

    fn enum_table(&self) -> &EnumTable<'_> {
        EnumTable::empty()
    }

    fn function_table(&self) -> &[CompiledFunction] {
        &[]
    }
}

/// The module-environment provider a unit's scope carries (C-E4): the
/// modules its text module's compile was handed
/// ([`ModuleContext::provider`]), built on the first lookup. A unit looks a
/// module up to find the enum a value's type names, where its text module's
/// own enum table does not hold it.
///
/// Those modules are the text module's imports and the stdlib, so an enum two
/// imports away is not found, and a match on one is not checked, until #11206
/// gives a unit its module's whole environment.
struct TextProvider<'t, 'm> {
    text: &'t ModuleContext<'m>,
    built: OnceCell<ModuleEnvs<'m>>,
}

impl<'t, 'm> TextProvider<'t, 'm> {
    /// The provider of `text`'s compile, not built yet.
    fn of(text: &'t ModuleContext<'m>) -> Self {
        Self {
            text,
            built: OnceCell::new(),
        }
    }
}

impl ModuleProvider for TextProvider<'_, '_> {
    fn compiled_module(&self, path: &ModulePath) -> Option<&CompiledModule> {
        self.built
            .get_or_init(|| self.text.provider())
            .compiled_module(path)
    }

    fn enum_table_of(&self, path: &ModulePath) -> Option<EnumTable<'static>> {
        self.built
            .get_or_init(|| self.text.provider())
            .enum_table_of(path)
    }
}

/// Each name bound in a scope, with the definition it binds to, and the name
/// each sub is registered under, by its span and name.
type Bindings<'m> = (
    HashMap<String, SubTarget<'m>>,
    HashMap<(SourceSpan, String), String>,
);

/// The names of `own`'s text in `module`: the module's constructor view,
/// with the target each of `own`'s subs, as `subs` resolves it, and match
/// arms binds to in place of its name's entry, and each type argument `subs`
/// records.
fn own_bindings<'m>(
    own: &TopologyTemplate,
    module: &ModuleContext<'m>,
    subs: &'m ResolvedSubs<'m>,
) -> Bindings<'m> {
    let mut bound: HashMap<String, SubTarget<'m>> = module
        .constructors()
        .map(|(written, definition)| (written.to_string(), definition))
        .collect();
    let (own_bound, sub_keys) = sub_bindings(own, module, subs);
    bound.extend(own_bound);
    bound.extend(type_argument_bindings(subs));
    (bound, sub_keys)
}

/// Each type argument `subs` records, under its registered name, which binds
/// it in every scope.
fn type_argument_bindings<'m>(
    subs: &'m ResolvedSubs<'m>,
) -> impl Iterator<Item = (String, SubTarget<'m>)> {
    subs.arguments()
        .map(|argument| (structure_names::registered_name(&argument.name), argument))
}

/// The target each of `own`'s subs binds to, as `subs` resolves it, under
/// the name it is registered under, and each name `own`'s match arms write
/// that binds to a definition in `module`. A sub the source does not write
/// binds by the name the existing compile gives its target.
fn sub_bindings<'m>(
    own: &TopologyTemplate,
    module: &ModuleContext<'m>,
    subs: &'m ResolvedSubs<'m>,
) -> Bindings<'m> {
    let mut bound = HashMap::new();
    let mut sub_keys = HashMap::new();
    for sub in &own.sub_components {
        let target = match subs.target(sub.span, &sub.name) {
            Some(Ok(target)) => target,
            Some(Err(_)) => continue,
            None => match module.sub_target(sub.element_structure_name()) {
                Some(target) => target,
                None => continue,
            },
        };
        let key = registry_key(sub, &target);
        sub_keys.insert((sub.span, sub.name.clone()), key.clone());
        bound.insert(key, target);
    }
    let arms = own
        .match_arm_groups
        .iter()
        .flat_map(|group| &group.arms)
        .filter_map(|arm| match &arm.arm_type {
            Type::StructureRef(arm_def) => Some(arm_def.as_str()),
            _ => None,
        });
    for written in arms {
        if let Some(target) = module.sub_target(written) {
            bound.insert(written.to_string(), target);
        }
    }
    (bound, sub_keys)
}

/// The name `sub`'s `target` is registered under: a specialisation's
/// [`structure_names::registered_name`], else the name the sub writes.
fn registry_key(sub: &SubComponentDecl, target: &SubTarget<'_>) -> String {
    if target.name.type_arguments().is_empty() {
        sub.element_structure_name().to_string()
    } else {
        structure_names::registered_name(&target.name)
    }
}

/// Each of `own`'s type parameters, with the names of the traits bounding it.
fn type_param_bounds(own: &TopologyTemplate) -> impl Iterator<Item = (String, Vec<String>)> {
    own.type_params.iter().map(|param| {
        let bounds = param
            .bounds
            .iter()
            .map(|bound| bound.trait_ref.name.clone())
            .collect();
        (param.name.clone(), bounds)
    })
}

/// Whether `own` declares a member `name` that a bare name compiled in its
/// scope binds to, present or not: one [`scope_over`] registers, so a check
/// against it agrees with how such a name resolves.
pub(crate) fn declares(own: &TopologyTemplate, name: &str) -> bool {
    registered(own).any(|member| member.name() == name)
}

/// A member of a definition's template that [`scope_over`] registers: one a
/// bare name compiled in its scope binds to, present or not.
enum Registered<'t> {
    /// A value cell, other than one the existing compile makes for itself.
    Cell(&'t ValueCellDecl),
    /// A cell of a guarded group, present as the group's guard says. It is
    /// registered with no guard, and only where no cell of its name was
    /// registered before it: a source unit reads a name's id and type alone,
    /// and that type is the one [`template_cell_type`] gives, the first over
    /// the same order.
    GuardedCell(&'t ValueCellDecl),
    Sub(&'t SubComponentDecl),
    /// A realization, by its name.
    Realization(&'t str),
    Port(&'t CompiledPort),
    MatchGroup(&'t GuardedDeclGroup),
}

impl Registered<'_> {
    fn name(&self) -> &str {
        match self {
            Self::Cell(cell) | Self::GuardedCell(cell) => &cell.id.member,
            Self::Sub(sub) => &sub.name,
            Self::Realization(name) => name,
            Self::Port(port) => &port.name,
            Self::MatchGroup(group) => &group.name,
        }
    }
}

/// Each member of `own` that [`scope_over`] registers, in the order it
/// registers them.
fn registered(own: &TopologyTemplate) -> impl Iterator<Item = Registered<'_>> {
    let cells = own
        .value_cells
        .iter()
        .filter(|cell| !cell.id.member.starts_with("__"))
        .map(Registered::Cell);
    let guarded = own.guarded_member_decls().map(Registered::GuardedCell);
    let subs = own.sub_components.iter().map(Registered::Sub);
    let realizations = own
        .realizations
        .iter()
        .filter_map(|realization| realization.name.as_deref())
        .map(Registered::Realization);
    let ports = own.ports.iter().map(Registered::Port);
    let groups = own.match_arm_groups.iter().map(Registered::MatchGroup);
    cells
        .chain(guarded)
        .chain(subs)
        .chain(realizations)
        .chain(ports)
        .chain(groups)
}

/// The type a source unit reads for the cell `name` of `template`, as
/// [`source_unit_cell_type`] gives it, from its value cells, its guarded
/// groups' members, its ports' members, which it names `port.cell`, or its
/// match-arm groups.
pub(crate) fn template_cell_type<'t>(
    template: &'t TopologyTemplate,
    name: &str,
) -> Option<&'t Type> {
    let cells = template
        .all_value_cells()
        .chain(template.ports.iter().flat_map(|port| &port.members));
    cells
        .filter(|cell| cell.id.member == name)
        .map(source_unit_cell_type)
        .next()
        .or_else(|| {
            template
                .match_arm_groups
                .iter()
                .find(|group| group.name == name)
                .and_then(|group| group.arms.first())
                .map(|arm| &arm.arm_type)
        })
}

/// Register each of `fields` in `scope` as [`CompiledField::scope_binding`]
/// gives it, where `scope` holds no name of it.
fn register_fields(scope: &mut CompilationScope<'_>, fields: &[&CompiledField]) {
    for field in fields {
        if !scope.names.contains_key(&field.name) {
            let (id, ty) = field.scope_binding();
            scope.names.insert(field.name.clone(), (id, ty, None));
        }
    }
}

/// The scope the expressions of the purpose `name` compile in, over `names`
/// (its env, registry, units and provider), before its trait contracts are
/// applied: `cells` registered as its own, and `traits`' member types. A
/// purpose is no entity: nothing in it is `self` (PRD D10(e)).
fn purpose_scope_over<'u>(
    name: &str,
    cells: &[(String, Type)],
    traits: &[(String, HashMap<String, Type>)],
    names: &'u DefinitionNames<'_, '_>,
) -> CompilationScope<'u> {
    let mut scope = CompilationScope::new(name, names, &*names.provider);
    scope.set_unit_registry(names.units);
    for (cell, ty) in cells {
        scope.register(cell, ty.clone());
    }
    scope.trait_member_types.extend(traits.iter().cloned());
    scope
}

/// The scope the expressions of `own` compile in, over `names` (its env,
/// registry, units and provider), before its trait contracts are applied;
/// each sub's target is registered under its name in `names`' sub keys.
fn scope_over<'u>(
    own: &'u TopologyTemplate,
    names: &'u DefinitionNames<'_, '_>,
) -> CompilationScope<'u> {
    let registry: &'u HashMap<String, &'u TopologyTemplate> = &names.registry;
    let sub_keys = &names.sub_keys;
    let mut scope = CompilationScope::new(&own.name, names, &*names.provider);
    scope.is_entity_scope = true;
    scope.set_unit_registry(names.units);
    for member in registered(own) {
        match member {
            Registered::Cell(cell) => {
                scope.register(&cell.id.member, source_unit_cell_type(cell).clone());
            }
            Registered::GuardedCell(cell) => {
                scope.register_if_absent(&cell.id.member, source_unit_cell_type(cell).clone());
            }
            Registered::Sub(sub) => {
                let key = sub_keys.get(&(sub.span, sub.name.clone()));
                register_sub(&mut scope, sub, key, registry);
            }
            Registered::Realization(name) => {
                scope.geometry_realization_names.insert(name.to_string());
            }
            Registered::Port(port) => {
                scope.port_names.insert(port.name.clone());
            }
            Registered::MatchGroup(group) => {
                let arms = group
                    .arms
                    .iter()
                    .filter_map(|arm| match &arm.arm_type {
                        Type::StructureRef(arm_def) => registry
                            .get(arm_def)
                            .map(|child| (arm_def.clone(), member_types(child))),
                        _ => None,
                    })
                    .collect();
                scope.register_match_arm_group(&group.name, group.clone());
                scope
                    .match_arm_group_arm_member_types
                    .insert(group.name.clone(), arms);
            }
        }
    }
    scope
}

/// Register the sub `sub` in `scope`: the name its target is registered
/// under (`key`, for one whose target resolves; else the name the existing
/// compile gives it), whether it is a collection or keyed, and, for a target
/// `registry` holds, its members, associated functions and traits.
fn register_sub<'u>(
    scope: &mut CompilationScope<'u>,
    sub: &SubComponentDecl,
    key: Option<&String>,
    registry: &'u HashMap<String, &'u TopologyTemplate>,
) {
    let element = key.map_or_else(|| sub.element_structure_name().to_string(), Clone::clone);
    let child = registry.get(&element).copied();
    scope.record_sub_members(
        &sub.name,
        &element,
        // Qualified: one sub's member facts, unrelated to this crate's
        // `ResolvedSubs` (a body's subs resolved to their targets).
        child.map(|c| reify_compiler::ResolvedSub::new(member_types(c), BTreeSet::new())),
    );
    if let Some(child) = child {
        scope.record_structure(&element, child);
    }
    if sub.is_collection {
        scope.collection_sub_names.insert(sub.name.clone());
    }
    if !sub.keyed_members.is_empty() {
        scope.keyed_sub_keys.insert(
            sub.name.clone(),
            sub.keyed_members.iter().map(|k| k.0.clone()).collect(),
        );
    }
}

/// A child template's member types, as the compiler records a sub's members.
fn member_types(child: &TopologyTemplate) -> BTreeMap<String, Type> {
    child
        .value_cells
        .iter()
        .filter(|c| !c.id.member.starts_with("__"))
        .map(|c| (c.id.member.clone(), source_unit_cell_type(c).clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use reify_core::ModulePath;

    use super::TextProvider;
    use crate::module_context::ModuleContext;
    use reify_compiler::ModuleProvider;

    /// A unit's provider is built on its first lookup, not with the unit,
    /// and then answers for the modules its text module's compile was handed.
    #[test]
    fn a_units_provider_is_built_on_its_first_lookup() {
        let lib_parsed = reify_syntax::parse("pub structure def L { }", ModulePath::single("lib"));
        let lib = reify_compiler::compile(&lib_parsed);
        let source = "structure def Main { }";
        let parsed = reify_syntax::parse(source, ModulePath::single("main"));
        let compiled = reify_compiler::compile_with_prelude(&parsed, std::slice::from_ref(&lib));
        let context = ModuleContext::new(None, source, &parsed, &compiled, vec![&lib], &[&lib]);

        let provider = TextProvider::of(&context);
        assert!(
            provider.built.get().is_none(),
            "a unit no lookup reaches builds no provider"
        );
        let held = provider
            .compiled_module(&lib.path)
            .expect("the provider holds the module the compile was handed");
        assert!(std::ptr::eq(held, &lib));
        assert!(provider.built.get().is_some(), "the first lookup builds it");
        assert!(
            provider
                .compiled_module(&ModulePath::single("absent"))
                .is_none()
        );
    }

    /// A sub's member facts give a `let` bound to `present(...)` the type a
    /// source unit reads for it, a `Bool`, not the existing compile's guess.
    #[test]
    fn a_subs_member_facts_read_a_let_bound_to_present_as_a_bool() {
        let parsed = reify_syntax::parse(
            "structure def Fan { param w : Length = 3mm }\n\
             structure def Case { param on : Bool = true  sub fan : Fan where on  \
             pub let pf = present(self.fan) }\n",
            ModulePath::single("main"),
        );
        let compiled = reify_compiler::compile(&parsed);
        let case = compiled
            .templates
            .iter()
            .find(|template| template.name == "Case")
            .expect("`Case` compiles to a template");
        assert_eq!(
            super::member_types(case).get("pf"),
            Some(&reify_core::Type::Bool)
        );
    }
}
