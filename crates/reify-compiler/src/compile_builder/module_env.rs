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
//! over [`OwnDefinitions::none`] is the tier env: the tier's tables. An entity
//! or fn body compiles in an env over the templates compiled before it
//! ([`OwnDefinitions::with_templates`]) and the tier env's tier, whose
//! [`ModuleEnv::ctor_view`] is the scope's constructor role. That env reads
//! the tier env's tier constructor view ([`ModuleEnv::reusing_tier_ctor_view`])
//! rather than building its own, so a phase builds the tier's view once.
//!
//! Dependency rule (INV-ARCH-1, `scripts/module-scc-baseline.json`): this
//! file imports `name_env`, `types`, `units` and `trait_contracts`, never
//! `stdlib_loader`, whose import of `prelude_context` would merge the two
//! compiler SCCs.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use reify_core::{DefRef, Diagnostic, DiagnosticCode, DiagnosticLabel, ModulePath, SourceSpan};
use reify_ir::{CompiledFunction, EnumDef};

use crate::name_env::{self, Bindings, Origin, Tier};
use crate::scope::module_env_view::{ModuleEnvView, ModuleProvider};
use crate::trait_contracts::TraitContracts;
use crate::type_resolution::EnumTable;
use crate::types::{
    CompiledConstraintDef, CompiledField, CompiledModule, CompiledTrait, CompiledTypeAlias,
    CompiledUnit, ForeignEnvs, TopologyTemplate,
};
use crate::units::{UnitEntry, UnitRegistry};

/// A borrowed view of one module's own definitions, kind by kind.
///
/// [`Self::compiled`] takes every kind of a compiled module;
/// [`Self::none`] takes none. A compile in progress starts from `none` and
/// sets each kind it has from its own field with the `with_*` builders, so a
/// caller can still borrow its other fields mutably. A kind has a builder
/// only once a compile phase reads it in progress; the others are read off a
/// compiled module.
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

    /// No definition and no module path: the tier env of a prelude shared by
    /// modules not named yet (`PreludeContext`). Its [`ModuleEnv::module`] is
    /// the empty path.
    pub fn unnamed() -> Self {
        static UNNAMED: ModulePath = ModulePath(Vec::new());
        Self::none(&UNNAMED)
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

    /// The module's own traits.
    pub fn with_traits(self, trait_defs: &'a [CompiledTrait]) -> Self {
        Self { trait_defs, ..self }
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
}

/// The enum bindings of a module: every enum name it binds, the ones it may
/// name, and the bound names it may not. Each table is built on its own first
/// read, so a caller that reads only [`Self::visible`] makes only the
/// [`name_env::bind_visible`] call.
#[derive(Clone, Copy)]
pub struct EnumBindings<'e, 'a> {
    env: &'e ModuleEnv<'a>,
}

impl<'e, 'a> EnumBindings<'e, 'a> {
    /// Every enum name bound, by [`name_env::bind`]: own enums, then every
    /// tier module's enums.
    pub fn bound(self) -> &'e Bindings<'a, EnumDef> {
        let env = self.env;
        env.bound_enums
            .get_or_init(|| name_env::bind(env.own.enum_defs, env.tier.iter().copied()))
    }

    /// The enums the module may name, by [`name_env::bind_visible`]: an
    /// import offers only its `pub` enums.
    pub fn visible(self) -> &'e Bindings<'a, EnumDef> {
        let env = self.env;
        env.visible_enums
            .get_or_init(|| name_env::bind_visible(env.own.enum_defs, &env.tier))
    }

    /// The bound names [`Self::visible`] does not offer (a direct import's
    /// non-pub enums): the hide set of the module's enum table.
    pub fn hidden(self) -> &'e HashSet<String> {
        self.env.hidden_enums.get_or_init(|| {
            let visible = self.visible();
            self.bound()
                .winners()
                .filter(|e| visible.get(e.name.as_str()).is_none())
                .map(|e| e.name.clone())
                .collect()
        })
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

/// Seed each unit `bindings` binds into `registry` as a prelude unit, under
/// the path of the module that defines it. A local winner, which has no
/// origin module, is entered under `local_path`; with `None`, a bind over no
/// own unit is asserted to have none. The one tier-unit seeding rule, shared
/// by `units_phase::seed_prelude_units` and [`ModuleEnv::units`].
pub(crate) fn seed_unit_winners(
    registry: &mut UnitRegistry,
    bindings: &Bindings<'_, CompiledUnit>,
    local_path: Option<&ModulePath>,
) {
    for winner in bindings.winning_candidates() {
        let module = winner
            .origin
            .module()
            .or(local_path)
            .expect("a bind over no own unit has no local candidates");
        registry.seed_prelude_unit(UnitEntry::from_compiled_for_prelude(
            winner.definition,
            module.clone(),
        ));
    }
}

/// The tier tail of a function table: each function `bindings` binds that
/// wins its `(name, param types)` key and is not one of the module's own.
/// A tier function sharing an own function's key is shadowed, so it is not a
/// winner. The one rule the compile's call table
/// (`functions_phase::ResolutionTable`) and [`ModuleEnv`]'s
/// [`ModuleEnvView::function_table`] append their tier functions by.
pub(crate) fn unshadowed_tier_winners(
    bindings: &Bindings<'_, CompiledFunction>,
) -> Vec<CompiledFunction> {
    bindings
        .winning_candidates()
        .iter()
        .filter(|candidate| candidate.origin != Origin::Local)
        .map(|candidate| candidate.definition.clone())
        .collect()
}

/// One module's environment; see the module docs.
pub struct ModuleEnv<'a> {
    own: OwnDefinitions<'a>,
    tier: Vec<&'a CompiledModule>,
    bound_enums: OnceCell<Bindings<'a, EnumDef>>,
    visible_enums: OnceCell<Bindings<'a, EnumDef>>,
    hidden_enums: OnceCell<HashSet<String>>,
    enum_table: OnceCell<EnumTable<'static>>,
    functions: OnceCell<Bindings<'a, CompiledFunction>>,
    function_table: OnceCell<Vec<CompiledFunction>>,
    traits: OnceCell<Bindings<'a, CompiledTrait>>,
    trait_registry: OnceCell<HashMap<String, &'a CompiledTrait>>,
    trait_contracts: OnceCell<TraitContracts>,
    constraint_defs: OnceCell<Bindings<'a, CompiledConstraintDef>>,
    field_defs: OnceCell<Bindings<'a, CompiledField>>,
    alias_bindings: OnceCell<Bindings<'a, CompiledTypeAlias>>,
    unit_bindings: OnceCell<Bindings<'a, CompiledUnit>>,
    units: OnceCell<UnitRegistry>,
    tier_templates: OnceCell<Bindings<'a, TopologyTemplate>>,
    tier_ctor_view: OnceCell<HashMap<String, &'a TopologyTemplate>>,
    /// Another env's tier constructor view over the same tier, read in place
    /// of [`Self::tier_ctor_view`]'s own memo
    /// ([`Self::reusing_tier_ctor_view`]).
    reused_tier_ctor_view: Option<&'a HashMap<String, &'a TopologyTemplate>>,
    ctor_view: OnceCell<HashMap<String, &'a TopologyTemplate>>,
    sub_target_view: OnceCell<HashMap<String, &'a TopologyTemplate>>,
    shadowing_enums: OnceCell<Vec<&'a EnumDef>>,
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
            bound_enums: OnceCell::new(),
            visible_enums: OnceCell::new(),
            hidden_enums: OnceCell::new(),
            enum_table: OnceCell::new(),
            functions: OnceCell::new(),
            function_table: OnceCell::new(),
            traits: OnceCell::new(),
            trait_registry: OnceCell::new(),
            trait_contracts: OnceCell::new(),
            constraint_defs: OnceCell::new(),
            field_defs: OnceCell::new(),
            alias_bindings: OnceCell::new(),
            unit_bindings: OnceCell::new(),
            units: OnceCell::new(),
            tier_templates: OnceCell::new(),
            tier_ctor_view: OnceCell::new(),
            reused_tier_ctor_view: None,
            ctor_view: OnceCell::new(),
            sub_target_view: OnceCell::new(),
            shadowing_enums: OnceCell::new(),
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
    pub fn enums(&self) -> EnumBindings<'_, 'a> {
        EnumBindings { env: self }
    }

    /// The module's function bindings, by [`name_env::bind`].
    pub fn functions(&self) -> &Bindings<'a, CompiledFunction> {
        self.functions
            .get_or_init(|| name_env::bind(self.own.functions, self.tier.iter().copied()))
    }

    /// [`name_env::bind`] of `local`, a growing slice of the module's own
    /// functions, over the tier: the in-progress function table's binding.
    /// Not memoised: `local` changes between calls.
    ///
    /// For a tier env ([`OwnDefinitions::none`]) only: `local` stands in for
    /// the module's own functions, so an env that has its own would lose
    /// them, which debug builds assert against.
    pub fn tier_functions_over<'b>(
        &'b self,
        local: &'b [CompiledFunction],
    ) -> Bindings<'b, CompiledFunction> {
        debug_assert!(
            self.own.functions.is_empty(),
            "tier_functions_over on an env with its own functions would drop them"
        );
        name_env::bind(local, self.tier.iter().copied())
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

    /// The module's unit registry: each unit [`Self::unit_bindings`] binds,
    /// seeded by [`seed_unit_winners`], the rule
    /// `units_phase::seed_prelude_units` seeds by. An own unit is entered the
    /// same way under the module's own path, the form a compile that is not
    /// the module's own sees it in.
    pub fn units(&self) -> &UnitRegistry {
        self.units.get_or_init(|| {
            let mut registry = UnitRegistry::new();
            seed_unit_winners(&mut registry, self.unit_bindings(), Some(self.own.path));
            registry
        })
    }

    /// Every template the tier binds by name, of any kind, by
    /// [`name_env::bind`] over the tier alone, with each winner's origin.
    pub fn tier_templates(&self) -> &Bindings<'a, TopologyTemplate> {
        self.tier_templates
            .get_or_init(|| name_env::bind::<TopologyTemplate, _>(&[], self.tier.iter().copied()))
    }

    /// This env, reading `tier_env`'s tier constructor view instead of
    /// building its own. That view is a function of the tier alone, so an
    /// env over the same tier binds the same constructor view either way;
    /// what changes is the cost: the per-entity and per-fn-body envs of a
    /// phase (`entity::compile_entity`,
    /// `SourceOrderFnEnv::compile_function_decl`) each overlay their own
    /// templates on the one view the phase's tier env builds, rather than
    /// each binding every tier template again.
    ///
    /// `tier_env` must be over this env's tier, module for module, which
    /// debug builds assert.
    pub fn reusing_tier_ctor_view<'t: 'a>(self, tier_env: &'a ModuleEnv<'t>) -> Self {
        debug_assert!(
            self.tier.len() == tier_env.tier.len()
                && self
                    .tier
                    .iter()
                    .zip(&tier_env.tier)
                    .all(|(mine, theirs)| std::ptr::eq(*mine, *theirs)),
            "reusing_tier_ctor_view from an env over another tier would bind another view"
        );
        Self {
            reused_tier_ctor_view: Some(tier_env.tier_ctor_view()),
            ..self
        }
    }

    /// The tier's constructor view, by [`name_env::prelude_ctor_view`], or
    /// the one this env reuses ([`Self::reusing_tier_ctor_view`]).
    fn tier_ctor_view(&self) -> &HashMap<String, &'a TopologyTemplate> {
        match self.reused_tier_ctor_view {
            Some(view) => view,
            None => self
                .tier_ctor_view
                .get_or_init(|| name_env::prelude_ctor_view(&self.tier)),
        }
    }

    /// The module's constructor view: its own templates of every kind, then
    /// the tier STRUCTURES that win their name. That is
    /// [`name_env::overlay_local_templates`] of the module's own templates on
    /// the memoised tier view.
    pub fn ctor_view(&self) -> &HashMap<String, &'a TopologyTemplate> {
        self.ctor_view.get_or_init(|| {
            name_env::overlay_local_templates(self.tier_ctor_view(), self.own.templates)
        })
    }

    /// The module's sub-target view: every template the tier binds by name,
    /// of any kind (a sub target may be an occurrence), with the module's own
    /// templates in place of each entry of their name.
    pub fn sub_target_view(&self) -> &HashMap<String, &'a TopologyTemplate> {
        self.sub_target_view.get_or_init(|| {
            let tier: HashMap<String, &'a TopologyTemplate> = self
                .tier_templates()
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

    /// The enums a bare type name means over a same-named template, by
    /// [`name_env::enums_shadowing_templates`] over the module's own template
    /// names, in its winner order.
    pub fn shadowing_enums(&self) -> &[&'a EnumDef] {
        self.shadowing_enums.get_or_init(|| {
            let own = &self.own;
            match own.template_names {
                Some(names) => {
                    name_env::enums_shadowing_templates(own.enum_defs, names, &self.tier)
                }
                None => {
                    let names: HashSet<&str> =
                        own.templates.iter().map(|t| t.name.as_str()).collect();
                    name_env::enums_shadowing_templates(own.enum_defs, &names, &self.tier)
                }
            }
        })
    }

    /// Build every table of the env now, for a measurement of what they cost
    /// (PRD §10 Q5).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    // G-allow: a test-support measurement hook, called only by the Q5 test module_env_cost_of_one_recompile_is_reported
    pub fn build_every_table(&self) {
        self.enums();
        self.functions();
        self.traits();
        self.trait_registry();
        self.trait_contracts();
        self.constraint_defs();
        self.field_defs();
        self.alias_bindings();
        self.unit_bindings();
        self.units();
        self.tier_templates();
        self.tier_ctor_view();
        self.ctor_view();
        self.sub_target_view();
        self.shadowing_enums();
        self.type_names();
        self.enum_table();
        self.function_table();
    }

    /// The module's enum table: every enum [`Self::enums`] binds, with the
    /// bound names the module may not name hidden. It is the table
    /// `enums_phase::bind_resolution_enums` installs for the module's compile,
    /// and the scope seam's [`ModuleEnvView::enum_table`]; it owns its enums,
    /// so a compile can keep it past this env ([`Self::into_resolution_enums`]).
    pub(crate) fn resolution_enums(&self) -> &EnumTable<'static> {
        self.enum_table
            .get_or_init(|| self.build_resolution_enums())
    }

    /// [`Self::resolution_enums`], moved out of the env rather than copied,
    /// for a compile that keeps the table past the env
    /// (`enums_phase::bind_resolution_enums`).
    pub(crate) fn into_resolution_enums(mut self) -> EnumTable<'static> {
        match self.enum_table.take() {
            Some(table) => table,
            None => self.build_resolution_enums(),
        }
    }

    /// The table [`Self::resolution_enums`] memoises.
    fn build_resolution_enums(&self) -> EnumTable<'static> {
        let enums = self.enums();
        EnumTable::new(
            enums.bound().winners().cloned().collect(),
            enums.hidden().clone(),
        )
    }

    /// What each type name of the module binds.
    // G-allow: the consumers are alias-body resolution under the alias's module's type names (#11492) and the new core's ModuleContext (#11206); type_names_match_the_compiles_resolution_names pins it to the compile's own name sets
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

        names.shadowing_enums = self
            .shadowing_enums()
            .iter()
            .map(|e| e.name.clone())
            .collect();
        names
    }
}

/// The scope's view of the env (C-E5): its path; its constructor view, which
/// is also the scope's member-walk registry; and its enum and function
/// tables, by the rules the module's own compile builds them by, so a scope
/// over this env resolves in this module.
impl ModuleEnvView for ModuleEnv<'_> {
    fn path(&self) -> &ModulePath {
        self.module()
    }

    fn constructor(&self, name: &str) -> Option<&TopologyTemplate> {
        self.ctor_view().get(name).copied()
    }

    fn template_registry(&self) -> Option<&HashMap<String, &TopologyTemplate>> {
        Some(self.ctor_view())
    }

    /// [`ModuleEnv::resolution_enums`].
    fn enum_table(&self) -> &EnumTable<'_> {
        self.resolution_enums()
    }

    /// The module's own functions, then [`unshadowed_tier_winners`] of
    /// [`Self::functions`]: the call table
    /// `functions_phase::build_resolution_functions` builds over the module's
    /// functions.
    fn function_table(&self) -> &[CompiledFunction] {
        self.function_table.get_or_init(|| {
            let mut table = self.own.functions.to_vec();
            table.extend(unshadowed_tier_winners(self.functions()));
            table
        })
    }
}

/// Why a module has no environment: `missing` is not among the modules the
/// provider holds (C-E4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unavailable {
    /// The module whose environment needs `missing`, which is one of its tier
    /// modules; `None` when `missing` is the requested module itself, whose
    /// needer the caller names.
    pub needed_by: Option<ModulePath>,
    /// The module the provider does not hold.
    pub missing: ModulePath,
}

/// A caller-injected source of the embedded stdlib, `stdlib_loader::load_stdlib`.
pub type StdFallback = fn() -> &'static [CompiledModule];

/// The module-environment provider (C-E4): the environment of each module a
/// compile holds, built from the module and the modules it records it was
/// compiled against (C-E3), once per path.
///
/// It is backed by a module graph ([`Self::of_graph`], or `of_program`, which
/// lives in `program.rs` so this file does not import `program`:
/// INV-ARCH-1)
/// or by a prelude slice ([`Self::of_slice`]). A slice-backed provider may be
/// given a std fallback, consulted only on a miss of a std-rooted path and
/// loaded at most once, so the stdlib build, which runs inside
/// `load_stdlib`'s cache, takes a graph provider with none. A module whose
/// environment needs a module the provider does not hold is
/// [`Unavailable`]: never a partial environment, and never the caller's
/// tables (I4). Envs are handed to, not held by, a [`ModuleEnv`]; the memo is
/// per provider, so per compile.
///
/// Every table is keyed by the held modules' own paths, borrowed: a DAG or
/// stdlib build makes one provider per unit over the modules held so far
/// (the loop inserts into the storage the provider borrows, so one provider
/// cannot outlive a unit), and building one then copies no path.
pub struct ModuleEnvs<'a> {
    modules: HashMap<&'a ModulePath, &'a CompiledModule>,
    std_fallback: Option<StdFallback>,
    std_modules: OnceCell<HashMap<&'a ModulePath, &'a CompiledModule>>,
    memo: RefCell<HashMap<&'a ModulePath, Rc<ModuleEnv<'a>>>>,
    reported: RefCell<HashSet<(ModulePath, ModulePath)>>,
}

impl<'a> ModuleEnvs<'a> {
    /// A provider over `modules`, keyed by path; of two modules with one
    /// path, the later binds it. No std fallback.
    pub fn of_graph(modules: impl IntoIterator<Item = &'a CompiledModule>) -> Self {
        Self {
            modules: modules.into_iter().map(|m| (&m.path, m)).collect(),
            std_fallback: None,
            std_modules: OnceCell::new(),
            memo: RefCell::new(HashMap::new()),
            reported: RefCell::new(HashSet::new()),
        }
    }

    /// A provider over a prelude slice, with `std_fallback` for the std
    /// modules the slice does not hold.
    pub fn of_slice(prelude: &[&'a CompiledModule], std_fallback: Option<StdFallback>) -> Self {
        Self {
            std_fallback,
            ..Self::of_graph(prelude.iter().copied())
        }
    }

    /// The module at `path`, from the backing or, for a std path, the
    /// fallback.
    pub fn module(&self, path: &ModulePath) -> Option<&'a CompiledModule> {
        if let Some(module) = self.modules.get(path) {
            return Some(module);
        }
        if name_env::module_tier(path) != Tier::Stdlib {
            return None;
        }
        let fallback = self.std_fallback?;
        self.std_modules
            .get_or_init(|| {
                fallback()
                    .iter()
                    .map(|module| -> (&'a ModulePath, &'a CompiledModule) {
                        (&module.path, module)
                    })
                    .collect()
            })
            .get(path)
            .copied()
    }

    /// The environment of the module at `path`, over the modules it was
    /// compiled against. Memoised per path.
    pub fn env(&self, path: &ModulePath) -> Result<Rc<ModuleEnv<'a>>, Unavailable> {
        if let Some(env) = self.memo.borrow().get(path) {
            return Ok(Rc::clone(env));
        }
        let module = self.module(path).ok_or_else(|| Unavailable {
            needed_by: None,
            missing: path.clone(),
        })?;
        let tier = module
            .compiled_against
            .iter()
            .map(|tier_path| {
                self.module(tier_path).ok_or_else(|| Unavailable {
                    needed_by: Some(module.path.clone()),
                    missing: tier_path.clone(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let env = Rc::new(ModuleEnv::of(OwnDefinitions::compiled(module), &tier));
        self.memo.borrow_mut().insert(&module.path, Rc::clone(&env));
        Ok(env)
    }
}

/// The scope's view of the provider (C-E4): [`ModuleEnvs::module`].
impl ModuleProvider for ModuleEnvs<'_> {
    fn compiled_module(&self, path: &ModulePath) -> Option<&CompiledModule> {
        self.module(path)
    }

    /// The module's own [`ModuleEnv::resolution_enums`]; its own enums alone,
    /// and no report, when a module it was compiled against is not held. Only a
    /// slice provider ([`Self::of_slice`]) handed less than its modules were
    /// compiled against lacks one: the new core's is handed a module's direct
    /// imports, until #11206 gives it the whole environment.
    fn enum_table_of(&self, path: &ModulePath) -> Option<EnumTable<'static>> {
        match self.env(path) {
            Ok(env) => Some(env.resolution_enums().clone()),
            Err(_) => {
                let module = self.module(path)?;
                Some(EnumTable::all_nameable(module.enum_defs.clone()))
            }
        }
    }
}

impl<'a> ForeignEnvs for ModuleEnvs<'a> {
    type Env = Rc<ModuleEnv<'a>>;

    /// An absent environment is reported once per (needer, missing) pair for
    /// this provider. The needer is `needed_by`, the consumer, when the origin
    /// itself is absent, and the origin when one of its own tier modules is.
    fn foreign_env(
        &self,
        origin: &ModulePath,
        needed_by: &ModulePath,
        site: SourceSpan,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<Self::Env> {
        let unavailable = match self.env(origin) {
            Ok(env) => return Some(env),
            Err(unavailable) => unavailable,
        };
        let needer = unavailable.needed_by.as_ref().unwrap_or(needed_by);
        let first = self
            .reported
            .borrow_mut()
            .insert((needer.clone(), unavailable.missing.clone()));
        if first {
            diagnostics.push(
                Diagnostic::error(format!(
                    "module '{}' needs the definitions of module '{}', which this compile does \
                     not have",
                    needer.to_dotted(),
                    unavailable.missing.to_dotted(),
                ))
                .with_code(DiagnosticCode::ForeignModuleUnavailable)
                .with_label(DiagnosticLabel::new(
                    site,
                    format!("names here resolve in module '{}'", origin.to_dotted()),
                )),
            );
        }
        None
    }
}

#[cfg(test)]
mod tests;
