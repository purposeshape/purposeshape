//! A module's environment: the one value whose methods build every
//! module-level table (PRD cross-module-lexical-scoping C-E1, C-E2).
//!
//! [`ModuleEnv::of`] is its only constructor. It takes a borrowed view of the
//! module's own definitions ([`OwnDefinitions`]) and its tier, the modules it
//! was compiled against in precedence order. Each table is built on first
//! read, by the very [`name_env`] call the module's compile makes, and never
//! changes after: the API is immutable and installs no thread-local.
//! `name_env` stays the one binding policy point; this file is the one place
//! a module's tables are built from it.
//!
//! A module under compile gets the same struct from its compile state: its
//! own definitions grow phase by phase, so a phase builds an env over the
//! kinds it has so far through [`OwnDefinitions`]' per-kind builders, which
//! keep the disjoint borrows of the compile state the phases rely on. An env
//! over [`OwnDefinitions::none`] is the tier env: the tier's tables, onto which
//! [`ModuleEnv::ctor_view_over`] overlays a growing local slice.
//!
//! Dependency rule (INV-ARCH-1, `scripts/module-scc-baseline.json`): this
//! file imports `name_env`, `types`, `units` and `trait_contracts`, never
//! `stdlib_loader`, whose import of `prelude_context` would merge the two
//! compiler SCCs.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use reify_core::{DefRef, ModulePath};
use reify_ir::{CompiledFunction, EnumDef};

use crate::name_env::{self, Bindings};
use crate::trait_contracts::TraitContracts;
use crate::types::{
    CompiledConstraintDef, CompiledField, CompiledModule, CompiledTrait, CompiledTypeAlias,
    CompiledUnit, TopologyTemplate,
};
use crate::units::{UnitEntry, UnitRegistry};

/// A borrowed view of one module's own definitions, kind by kind.
///
/// [`Self::compiled`] takes every kind of a compiled module;
/// [`Self::none`] takes none. A compile in progress starts from `none` and
/// sets each kind it has from its own field with the `with_*` builders, so a
/// caller can still borrow its other fields mutably.
#[derive(Debug, Clone, Copy)]
pub struct OwnDefinitions<'a> {
    path: &'a ModulePath,
    templates: &'a [TopologyTemplate],
    /// The names the module's own templates define, when the templates are
    /// not compiled yet; `None` reads them off [`Self::templates`].
    template_names: Option<&'a HashSet<&'a str>>,
    enum_defs: &'a [EnumDef],
    functions: &'a [CompiledFunction],
    trait_defs: &'a [CompiledTrait],
    units: &'a [CompiledUnit],
    type_aliases: &'a [CompiledTypeAlias],
    constraint_defs: &'a [CompiledConstraintDef],
    fields: &'a [CompiledField],
}

impl<'a> OwnDefinitions<'a> {
    /// Every kind `module` defines.
    pub fn compiled(module: &'a CompiledModule) -> Self {
        Self {
            path: &module.path,
            templates: &module.templates,
            template_names: None,
            enum_defs: &module.enum_defs,
            functions: &module.functions,
            trait_defs: &module.trait_defs,
            units: &module.units,
            type_aliases: &module.type_aliases,
            constraint_defs: &module.constraint_defs,
            fields: &module.fields,
        }
    }

    /// No definition of the module at `path`: an env over it binds only its
    /// tier.
    pub fn none(path: &'a ModulePath) -> Self {
        Self {
            path,
            templates: &[],
            template_names: None,
            enum_defs: &[],
            functions: &[],
            trait_defs: &[],
            units: &[],
            type_aliases: &[],
            constraint_defs: &[],
            fields: &[],
        }
    }

    /// The module's own templates.
    pub fn with_templates(self, templates: &'a [TopologyTemplate]) -> Self {
        Self { templates, ..self }
    }

    /// The names the module's own templates define, for a compile whose
    /// templates are not compiled yet: the enum shadow set and the structure
    /// names read these instead of [`Self::with_templates`]' names.
    pub fn with_template_names(self, names: &'a HashSet<&'a str>) -> Self {
        Self {
            template_names: Some(names),
            ..self
        }
    }

    /// The module's own enums.
    pub fn with_enums(self, enum_defs: &'a [EnumDef]) -> Self {
        Self { enum_defs, ..self }
    }

    /// The module's own functions.
    pub fn with_functions(self, functions: &'a [CompiledFunction]) -> Self {
        Self { functions, ..self }
    }

    /// The module's own traits.
    pub fn with_traits(self, trait_defs: &'a [CompiledTrait]) -> Self {
        Self { trait_defs, ..self }
    }

    /// The module's own units.
    pub fn with_units(self, units: &'a [CompiledUnit]) -> Self {
        Self { units, ..self }
    }

    /// The module's own type aliases.
    pub fn with_type_aliases(self, type_aliases: &'a [CompiledTypeAlias]) -> Self {
        Self {
            type_aliases,
            ..self
        }
    }

    /// The module's own constraint defs.
    pub fn with_constraint_defs(self, constraint_defs: &'a [CompiledConstraintDef]) -> Self {
        Self {
            constraint_defs,
            ..self
        }
    }

    /// The module's own field defs.
    pub fn with_fields(self, fields: &'a [CompiledField]) -> Self {
        Self { fields, ..self }
    }

    /// The module's path.
    pub fn path(&self) -> &'a ModulePath {
        self.path
    }

    /// The names the module's own templates define, first definition first.
    fn template_name_set(&self) -> HashSet<&'a str> {
        match self.template_names {
            Some(names) => names.clone(),
            None => self.templates.iter().map(|t| t.name.as_str()).collect(),
        }
    }
}

/// The enum bindings of a module: every enum name it binds, the ones it may
/// name, and the bound names it may not.
pub struct EnumBindings<'a> {
    bound: Bindings<'a, EnumDef>,
    visible: Bindings<'a, EnumDef>,
    hidden: HashSet<String>,
}

impl<'a> EnumBindings<'a> {
    /// Every enum name bound, by [`name_env::bind`]: own enums, then every
    /// tier module's enums.
    pub fn bound(&self) -> &Bindings<'a, EnumDef> {
        &self.bound
    }

    /// The enums the module may name, by [`name_env::bind_visible`]: an
    /// import offers only its `pub` enums.
    pub fn visible(&self) -> &Bindings<'a, EnumDef> {
        &self.visible
    }

    /// The bound names [`Self::visible`] does not offer (a direct import's
    /// non-pub enums): the hide set of the module's enum table.
    pub fn hidden(&self) -> &HashSet<String> {
        &self.hidden
    }
}

/// What each type name of a module binds, as the `DefRef` of the definition
/// it names (C-I5), by the rules the module's type resolution binds by:
///
/// - aliases: own, then the tier's pub-alias winners (the `PreludeContext`
///   rule);
/// - structures and traits: own, then every tier module's, in slice order,
///   first wins (the `names_phase` chain);
/// - enums: the [`name_env::bind_visible`] winners;
/// - the shadowing enums: [`name_env::enums_shadowing_templates`] over the
///   module's own template names.
#[derive(Debug, Clone, Default)]
pub struct TypeNames {
    aliases: HashMap<String, DefRef>,
    structures: HashMap<String, DefRef>,
    traits: HashMap<String, DefRef>,
    enums: HashMap<String, DefRef>,
    shadowing_enums: HashSet<String>,
}

impl TypeNames {
    /// The type alias `name` binds.
    pub fn alias(&self, name: &str) -> Option<&DefRef> {
        self.aliases.get(name)
    }

    /// The structure or occurrence `name` binds.
    pub fn structure(&self, name: &str) -> Option<&DefRef> {
        self.structures.get(name)
    }

    /// The trait `name` binds.
    pub fn trait_def(&self, name: &str) -> Option<&DefRef> {
        self.traits.get(name)
    }

    /// The enum `name` binds.
    pub fn enum_def(&self, name: &str) -> Option<&DefRef> {
        self.enums.get(name)
    }

    /// Every structure name bound.
    pub fn structure_names(&self) -> impl Iterator<Item = &str> {
        self.structures.keys().map(String::as_str)
    }

    /// Every trait name bound.
    pub fn trait_names(&self) -> impl Iterator<Item = &str> {
        self.traits.keys().map(String::as_str)
    }

    /// The names of the enums a bare type name means over a same-named
    /// template.
    pub fn shadowing_enums(&self) -> &HashSet<String> {
        &self.shadowing_enums
    }
}

/// `entries` into `map`, first entry per name.
fn first_per_name<'d>(
    map: &mut HashMap<String, DefRef>,
    entries: impl IntoIterator<Item = (&'d str, DefRef)>,
) {
    for (name, def_ref) in entries {
        map.entry(name.to_owned()).or_insert(def_ref);
    }
}

/// One module's environment; see the module docs.
pub struct ModuleEnv<'a> {
    own: OwnDefinitions<'a>,
    tier: Vec<&'a CompiledModule>,
    enums: OnceCell<EnumBindings<'a>>,
    functions: OnceCell<Bindings<'a, CompiledFunction>>,
    traits: OnceCell<Bindings<'a, CompiledTrait>>,
    trait_registry: OnceCell<HashMap<String, &'a CompiledTrait>>,
    trait_contracts: OnceCell<TraitContracts>,
    constraint_defs: OnceCell<Bindings<'a, CompiledConstraintDef>>,
    field_defs: OnceCell<Bindings<'a, CompiledField>>,
    alias_bindings: OnceCell<Bindings<'a, CompiledTypeAlias>>,
    unit_bindings: OnceCell<Bindings<'a, CompiledUnit>>,
    units: OnceCell<UnitRegistry>,
    tier_ctor_view: OnceCell<HashMap<String, &'a TopologyTemplate>>,
    ctor_view: OnceCell<HashMap<String, &'a TopologyTemplate>>,
    sub_target_view: OnceCell<HashMap<String, &'a TopologyTemplate>>,
    type_names: OnceCell<TypeNames>,
}

impl<'a> ModuleEnv<'a> {
    /// The environment of the module whose own definitions are `module`,
    /// compiled against `tier` (the modules it could see, in precedence
    /// order). No table is built until it is first read.
    pub fn of(module: OwnDefinitions<'a>, tier: &[&'a CompiledModule]) -> Self {
        Self {
            own: module,
            tier: tier.to_vec(),
            enums: OnceCell::new(),
            functions: OnceCell::new(),
            traits: OnceCell::new(),
            trait_registry: OnceCell::new(),
            trait_contracts: OnceCell::new(),
            constraint_defs: OnceCell::new(),
            field_defs: OnceCell::new(),
            alias_bindings: OnceCell::new(),
            unit_bindings: OnceCell::new(),
            units: OnceCell::new(),
            tier_ctor_view: OnceCell::new(),
            ctor_view: OnceCell::new(),
            sub_target_view: OnceCell::new(),
            type_names: OnceCell::new(),
        }
    }

    /// The module's path.
    pub fn module(&self) -> &'a ModulePath {
        self.own.path
    }

    /// The modules the module was compiled against, in precedence order.
    pub fn tier(&self) -> &[&'a CompiledModule] {
        &self.tier
    }

    /// The module's enum bindings.
    pub fn enums(&self) -> &EnumBindings<'a> {
        self.enums.get_or_init(|| {
            let bound = name_env::bind(self.own.enum_defs, self.tier.iter().copied());
            let visible = name_env::bind_visible(self.own.enum_defs, &self.tier);
            let hidden = bound
                .winners()
                .filter(|e| visible.get(e.name.as_str()).is_none())
                .map(|e| e.name.clone())
                .collect();
            EnumBindings {
                bound,
                visible,
                hidden,
            }
        })
    }

    /// The module's function bindings, by [`name_env::bind`].
    pub fn functions(&self) -> &Bindings<'a, CompiledFunction> {
        self.functions
            .get_or_init(|| name_env::bind(self.own.functions, self.tier.iter().copied()))
    }

    /// The module's trait bindings, by [`name_env::bind`].
    pub fn traits(&self) -> &Bindings<'a, CompiledTrait> {
        self.traits
            .get_or_init(|| name_env::bind(self.own.trait_defs, self.tier.iter().copied()))
    }

    /// [`Self::traits`]' winners keyed by name.
    pub fn trait_registry(&self) -> &HashMap<String, &'a CompiledTrait> {
        self.trait_registry.get_or_init(|| {
            self.traits()
                .winners()
                .map(|t| (t.name.clone(), t))
                .collect()
        })
    }

    /// The contracts of every trait the module binds.
    pub fn trait_contracts(&self) -> &TraitContracts {
        self.trait_contracts
            .get_or_init(|| TraitContracts::build(self.trait_registry(), |_| true))
    }

    /// The module's constraint-def bindings, by [`name_env::bind`], with the
    /// shadowings its collision warnings read.
    pub fn constraint_defs(&self) -> &Bindings<'a, CompiledConstraintDef> {
        self.constraint_defs
            .get_or_init(|| name_env::bind(self.own.constraint_defs, self.tier.iter().copied()))
    }

    /// The module's field-def bindings, by [`name_env::bind`].
    pub fn field_defs(&self) -> &Bindings<'a, CompiledField> {
        self.field_defs
            .get_or_init(|| name_env::bind(self.own.fields, self.tier.iter().copied()))
    }

    /// The module's type-alias bindings, by [`name_env::bind`]: own aliases,
    /// then the tier's pub aliases, with the shadowings its collision
    /// warnings read.
    pub fn alias_bindings(&self) -> &Bindings<'a, CompiledTypeAlias> {
        self.alias_bindings
            .get_or_init(|| name_env::bind(self.own.type_aliases, self.tier.iter().copied()))
    }

    /// The module's unit bindings, by [`name_env::bind`]: own units, then the
    /// tier's pub units, with the shadowings its collision warnings read.
    pub fn unit_bindings(&self) -> &Bindings<'a, CompiledUnit> {
        self.unit_bindings
            .get_or_init(|| name_env::bind(self.own.units, self.tier.iter().copied()))
    }

    /// The module's unit registry: each unit [`Self::unit_bindings`] binds.
    /// A tier unit is seeded as `units_phase::seed_prelude_units` seeds it;
    /// an own unit is entered the same way under the module's own path, the
    /// form a compile that is not the module's own sees it in.
    pub fn units(&self) -> &UnitRegistry {
        self.units.get_or_init(|| {
            let mut registry = UnitRegistry::new();
            for winner in self.unit_bindings().winning_candidates() {
                let module = winner.origin.module().unwrap_or(self.own.path);
                registry.seed_prelude_unit(UnitEntry::from_compiled_for_prelude(
                    winner.definition,
                    module.to_string(),
                ));
            }
            registry
        })
    }

    /// The tier's constructor view, by [`name_env::prelude_ctor_view`].
    fn tier_ctor_view(&self) -> &HashMap<String, &'a TopologyTemplate> {
        self.tier_ctor_view
            .get_or_init(|| name_env::prelude_ctor_view(&self.tier))
    }

    /// The module's constructor view, by [`name_env::ctor_template_registry`]:
    /// its own templates of every kind, then the tier STRUCTURES that win
    /// their name.
    pub fn ctor_view(&self) -> &HashMap<String, &'a TopologyTemplate> {
        self.ctor_view.get_or_init(|| {
            name_env::overlay_local_templates(self.tier_ctor_view(), self.own.templates)
        })
    }

    /// The tier's constructor view with `local`, a growing slice of the
    /// module's own templates, in place of each entry of its name, by
    /// [`name_env::overlay_local_templates`]. Not memoised: `local` changes
    /// between calls.
    pub fn ctor_view_over<'b>(
        &'b self,
        local: &'b [TopologyTemplate],
    ) -> HashMap<String, &'b TopologyTemplate> {
        name_env::overlay_local_templates(self.tier_ctor_view(), local)
    }

    /// The module's sub-target view: every template the tier binds by name,
    /// of any kind (a sub target may be an occurrence), with the module's own
    /// templates in place of each entry of their name.
    pub fn sub_target_view(&self) -> &HashMap<String, &'a TopologyTemplate> {
        self.sub_target_view.get_or_init(|| {
            let tier: HashMap<String, &'a TopologyTemplate> =
                name_env::bind::<TopologyTemplate, _>(&[], self.tier.iter().copied())
                    .winners()
                    .map(|t| (t.name.clone(), t))
                    .collect();
            name_env::overlay_local_templates(&tier, self.own.templates)
        })
    }

    /// Whether `name` resolves among the templates the module can see, by
    /// [`name_env::resolve_visible`]: its own, each user import's `pub` ones,
    /// then every std module's.
    pub fn resolves_visible_template(&self, name: &str) -> bool {
        name_env::resolve_visible::<TopologyTemplate, str>(self.own.templates, &self.tier, name)
            .is_some()
    }

    /// What each type name of the module binds.
    pub fn type_names(&self) -> &TypeNames {
        self.type_names.get_or_init(|| self.build_type_names())
    }

    fn build_type_names(&self) -> TypeNames {
        let own = &self.own;
        let mut names = TypeNames::default();

        first_per_name(
            &mut names.aliases,
            own.type_aliases
                .iter()
                .map(|a| (a.name.as_str(), a.def_ref())),
        );
        first_per_name(
            &mut names.aliases,
            name_env::bind::<CompiledTypeAlias, _>(&[], self.tier.iter().copied())
                .winners()
                .map(|a| (a.name.as_str(), a.def_ref())),
        );

        match own.template_names {
            Some(declared) => first_per_name(
                &mut names.structures,
                declared
                    .iter()
                    .map(|&name| (name, DefRef::new(own.path.clone(), name))),
            ),
            None => first_per_name(
                &mut names.structures,
                own.templates.iter().map(|t| (t.name.as_str(), t.def_ref())),
            ),
        }
        first_per_name(
            &mut names.structures,
            self.tier
                .iter()
                .flat_map(|m| m.templates.iter())
                .map(|t| (t.name.as_str(), t.def_ref())),
        );

        first_per_name(
            &mut names.traits,
            own.trait_defs
                .iter()
                .chain(self.tier.iter().flat_map(|m| m.trait_defs.iter()))
                .map(|t| (t.name.as_str(), t.def_ref())),
        );

        first_per_name(
            &mut names.enums,
            self.enums()
                .visible()
                .winners()
                .map(|e| (e.name.as_str(), e.def_ref())),
        );

        let template_names = own.template_name_set();
        names.shadowing_enums =
            name_env::enums_shadowing_templates(own.enum_defs, &template_names, &self.tier)
                .into_iter()
                .map(|e| e.name.clone())
                .collect();
        names
    }
}

#[cfg(test)]
mod tests;
