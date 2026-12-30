//! What one module's definitions and expressions resolve against: its own
//! compile and the modules that compile bound its names over, read through
//! the existing name binding (`reify_compiler::name_env`).

use std::collections::HashMap;
use std::sync::OnceLock;

use reify_ast::{Declaration, MemberDecl, ParsedModule, PurposeDef, TraitBoundRef, TraitDecl};
use reify_compiler::name_env::{self, Origin, Tier};
use reify_compiler::{
    CompiledAssocFn, CompiledConstraintDef, CompiledField, CompiledModule, CompiledPurpose,
    CompiledTrait, EntityKind, ModuleEnvs, PreludeContext, TopologyTemplate, TraitContracts,
    UnitEntry, UnitRegistry, WrittenTypes, assoc_fn_symbol, is_known_builtin,
    module_trait_contracts, seed_prelude_units,
};
use reify_core::{
    DefinitionName, Diagnostic, ModuleName, ModulePath, PathName, Severity, SourceSpan,
};
use reify_ir::{CompiledFunction, EnumDef};

use crate::precision::{self, PrecisionLength};

/// One module as the second output lowers it: its source text, its parse,
/// its compile, and the modules its compile bound names against.
pub(crate) struct ModuleContext<'m> {
    name: Option<ModuleName>,
    /// The text `parsed` was parsed from: what a span of it is a slice of.
    source: &'m str,
    parsed: &'m ParsedModule,
    compiled: &'m CompiledModule,
    /// What a sub's written target can bind to, any kind: the module's own
    /// templates, each import's `pub` ones, then every stdlib one.
    sub_targets: HashMap<&'m str, (&'m TopologyTemplate, Origin<'m>)>,
    /// The trait each name binds to, and where it is declared.
    traits: HashMap<&'m str, (&'m CompiledTrait, Origin<'m>)>,
    /// Where the purpose each name binds to is declared: the module's own,
    /// then its prelude's.
    purposes: HashMap<&'m str, Origin<'m>>,
    /// The templates an expression's constructor call can name, each with
    /// where it is declared: the module's own, and every prelude structure
    /// that wins its name.
    templates: HashMap<String, (&'m TopologyTemplate, Origin<'m>)>,
    enums: Vec<EnumDef>,
    /// The functions an expression of the module can call, in binding
    /// precedence order, each with where it is declared.
    bound_functions: Vec<(&'m CompiledFunction, Origin<'m>)>,
    /// The same functions, as the existing expression compiler takes them.
    functions: Vec<CompiledFunction>,
    /// The constraint definition each name binds to, bound as the existing
    /// compile binds its registry of them (`build_constraint_def_registry`):
    /// the module's own, then each prelude module's `pub` ones.
    constraint_defs: HashMap<&'m str, &'m CompiledConstraintDef>,
    /// The top-level fields the module's names bind to, bound as the existing
    /// compile binds its field registry (`build_field_registry`): the
    /// module's own, then each prelude module's `pub` ones.
    fields: Vec<&'m CompiledField>,
    /// The units a quantity written in the module can name: each prelude
    /// unit that wins its name, then the module's own.
    units: UnitRegistry,
    /// What the trait contracts in the module's scope give its expressions,
    /// as the existing compile gives them to its entities.
    trait_contracts: TraitContracts,
    /// The prelude the existing compile compiled the module against.
    compiled_against: Vec<&'m CompiledModule>,
    /// How a type written in the module resolves, built when first asked.
    written_types: OnceLock<WrittenTypes>,
}

impl<'m> ModuleContext<'m> {
    /// `tier` is the modules the module's compile binds against when it does
    /// not opt out with `#no_prelude`; `compiled_against` is the prelude the
    /// existing compile compiled it against, in that order; `name` is `None`
    /// for the entry file; `source` is the text `parsed` was parsed from.
    pub(crate) fn new(
        name: Option<ModuleName>,
        source: &'m str,
        parsed: &'m ParsedModule,
        compiled: &'m CompiledModule,
        tier: Vec<&'m CompiledModule>,
        compiled_against: &[&'m CompiledModule],
    ) -> Self {
        let trait_contracts =
            module_trait_contracts(parsed, &PreludeContext::new(compiled_against), compiled);
        let prelude = if has_no_prelude(parsed) {
            Vec::new()
        } else {
            tier
        };
        let (imports, stdlib): (Vec<&CompiledModule>, Vec<&CompiledModule>) = prelude
            .iter()
            .copied()
            .partition(|module| Origin::Module(&module.path).tier() == Tier::Import);
        let sub_targets = name_env::bind_scopes::<TopologyTemplate, _, _, _>(
            &compiled.templates,
            imports.iter().copied(),
            stdlib.iter().copied(),
        )
        .winning_candidates()
        .iter()
        .filter(|candidate| is_source_definition(candidate.definition))
        .map(|candidate| {
            let target = candidate.definition;
            (target.name.as_str(), (target, candidate.origin))
        })
        .collect();
        let bound =
            name_env::bind::<TopologyTemplate, _>(&compiled.templates, prelude.iter().copied());
        let templates = bound
            .winning_candidates()
            .iter()
            .filter(|candidate| is_source_definition(candidate.definition))
            .filter(|candidate| {
                candidate.origin == Origin::Local
                    || candidate.definition.entity_kind == EntityKind::Structure
            })
            .map(|candidate| {
                let template = candidate.definition;
                (template.name.clone(), (template, candidate.origin))
            })
            .collect();
        let traits =
            name_env::bind::<CompiledTrait, _>(&compiled.trait_defs, prelude.iter().copied())
                .winning_candidates()
                .iter()
                .map(|candidate| {
                    let declared = candidate.definition;
                    (declared.name.as_str(), (declared, candidate.origin))
                })
                .collect();
        let own_purposes = compiled
            .compiled_purposes
            .iter()
            .filter(|purpose| !purpose.declaration_span.is_prelude());
        let purposes = name_env::bind_scopes::<CompiledPurpose, _, _, _>(
            own_purposes,
            std::iter::empty(),
            prelude.iter().copied(),
        )
        .winning_candidates()
        .iter()
        .map(|candidate| (candidate.definition.name.as_str(), candidate.origin))
        .collect();
        let enums = name_env::bind::<EnumDef, _>(&compiled.enum_defs, prelude.iter().copied())
            .winners()
            .cloned()
            .collect();
        let bound_functions: Vec<(&CompiledFunction, Origin<'_>)> =
            name_env::bind::<CompiledFunction, _>(&compiled.functions, prelude.iter().copied())
                .winning_candidates()
                .iter()
                .map(|candidate| (candidate.definition, candidate.origin))
                .collect();
        let functions = bound_functions
            .iter()
            .map(|(function, _)| (*function).clone())
            .collect();
        let constraint_defs = name_env::bind::<CompiledConstraintDef, _>(
            &compiled.constraint_defs,
            prelude.iter().copied(),
        )
        .winners()
        .map(|def| (def.name.as_str(), def))
        .collect();
        let fields = name_env::bind::<CompiledField, _>(&compiled.fields, prelude.iter().copied())
            .winners()
            .collect();
        let units = unit_registry(compiled, &prelude);
        Self {
            name,
            source,
            parsed,
            compiled,
            sub_targets,
            traits,
            purposes,
            templates,
            enums,
            bound_functions,
            functions,
            constraint_defs,
            fields,
            units,
            trait_contracts,
            compiled_against: compiled_against.to_vec(),
            written_types: OnceLock::new(),
        }
    }

    /// The module-environment provider of the modules the module's compile
    /// was handed, whatever `#no_prelude` says, with the stdlib as its std
    /// fallback (C-E4), which a compile scope of its text carries. A new
    /// provider each call: a context is shared across threads (the stdlib's
    /// are cached in a static, `stdlib_modules::contexts`) and a provider,
    /// which builds its envs on first read, is not `Sync`, so the caller
    /// holds it.
    pub(crate) fn provider(&self) -> ModuleEnvs<'m> {
        ModuleEnvs::of_slice(
            &self.compiled_against,
            Some(reify_compiler::stdlib_loader::load_stdlib),
        )
    }

    /// Each name the module's constructor calls can name, with the
    /// definition it binds to, for a definition's compile scope.
    pub(crate) fn constructors(&self) -> impl Iterator<Item = (&str, SubTarget<'m>)> {
        self.templates.iter().map(|(written, (template, origin))| {
            let definition = SubTarget {
                name: self.qualified(*origin, written),
                template,
            };
            (written.as_str(), definition)
        })
    }

    /// The definition a constructor call of `written` names in the module,
    /// as [`Self::constructors`] binds it.
    pub(crate) fn constructor(&self, written: &str) -> Option<SubTarget<'m>> {
        let (template, origin) = *self.templates.get(written)?;
        Some(SubTarget {
            name: self.qualified(origin, written),
            template,
        })
    }

    pub(crate) fn enums(&self) -> &[EnumDef] {
        &self.enums
    }

    pub(crate) fn functions(&self) -> &[CompiledFunction] {
        &self.functions
    }

    /// The constraint definition `written` names in the module's text.
    pub(crate) fn constraint_def(&self, written: &str) -> Option<&'m CompiledConstraintDef> {
        self.constraint_defs.get(written).copied()
    }

    /// The top-level fields a name in the module's text binds to, bound as
    /// the existing compile's field registry is.
    pub(crate) fn fields(&self) -> &[&'m CompiledField] {
        &self.fields
    }

    /// Whether a call of `written` in the module's text calls a function: a
    /// built-in, or one written in source the module binds.
    pub(crate) fn calls_a_function(&self, written: &str) -> bool {
        is_known_builtin(written)
            || self
                .bound_functions
                .iter()
                .any(|(function, _)| function.name == written)
    }

    /// The units the module's quantities can name.
    pub(crate) fn unit_registry(&self) -> &UnitRegistry {
        &self.units
    }

    /// The trait contracts in the module's scope.
    pub(crate) fn trait_contracts(&self) -> &TraitContracts {
        &self.trait_contracts
    }

    /// How a type written in the module resolves, as the existing compile
    /// resolves a `let`'s annotation there.
    pub(crate) fn written_types(&self) -> &WrittenTypes {
        self.written_types.get_or_init(|| {
            WrittenTypes::of_module(self.parsed, &PreludeContext::new(&self.compiled_against))
        })
    }

    /// The module's name; `None` for the entry file.
    pub(crate) fn name(&self) -> Option<&ModuleName> {
        self.name.as_ref()
    }

    pub(crate) fn parsed(&self) -> &'m ParsedModule {
        self.parsed
    }

    /// The source text of `span`, a span of this module's parse.
    pub(crate) fn source(&self, span: SourceSpan) -> &'m str {
        let source = self.source;
        source
            .get(span.start as usize..span.end as usize)
            .unwrap_or_else(|| {
                panic!(
                    "a span of module `{}`'s parse, {}..{}, lies in its {}-byte source",
                    self.parsed.path,
                    span.start,
                    span.end,
                    source.len()
                )
            })
    }

    pub(crate) fn path(&self) -> &'m ModulePath {
        &self.parsed.path
    }

    /// The errors the existing compile raised compiling this module itself,
    /// each with the place its first label marks; one with no label is left
    /// out. A copy of an import's error carries the prelude span and is left
    /// out too: the import's own lowering reports the original.
    pub(crate) fn own_errors(&self) -> impl Iterator<Item = (SourceSpan, &'m Diagnostic)> {
        self.compiled
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .filter_map(|error| Some((error.labels.first()?.span, error)))
            .filter(|(at, _)| !at.is_prelude())
    }

    /// The qualified name of a definition this module declares.
    pub(crate) fn own_definition(&self, name: &str) -> DefinitionName {
        DefinitionName::new(self.name.clone(), identifier(name))
    }

    /// The existing compile's template of a definition this module declares.
    pub(crate) fn own_template(&self, name: &str) -> Option<&'m TopologyTemplate> {
        self.compiled.templates.iter().find(|t| t.name == name)
    }

    /// `function` as an instance associated function of a definition this
    /// module declares. This module registers each of its conformers'
    /// instance associated functions, its own `fn` or a trait default given
    /// to it, under the conformer's symbol for it.
    pub(crate) fn instance_function(
        &self,
        function: &CompiledFunction,
    ) -> Option<InstanceFunction<'m>> {
        self.assoc_fns()
            .find(|(template, assoc_fn)| assoc_fn_symbol(&template.name, assoc_fn) == function.name)
            .map(|(template, assoc_fn)| self.instance_function_of(template, assoc_fn))
    }

    /// Each associated function the existing compile gave a definition this
    /// module declares, with its compile for that definition. One with no
    /// `self` is among them, though no call runs that compile of it.
    pub(crate) fn instance_functions(
        &self,
    ) -> impl Iterator<Item = (InstanceFunction<'m>, &'m CompiledFunction)> {
        self.assoc_fns().map(|(template, assoc_fn)| {
            let instance = self.instance_function_of(template, assoc_fn);
            (instance, &assoc_fn.function)
        })
    }

    /// The compiles of this module's top-level functions named `name`, one
    /// for each overload.
    pub(crate) fn own_functions(&self, name: &str) -> impl Iterator<Item = &'m CompiledFunction> {
        let functions = self.compiled.functions.iter();
        functions.filter(move |function| function.name == name)
    }

    /// Each structure or occurrence definition this module's source writes,
    /// one nested in a purpose's body included, with the traits it is
    /// written to conform to.
    pub(crate) fn conformers(&self) -> impl Iterator<Item = (DefinitionName, &'m [String])> {
        self.source_definitions().map(|template| {
            let bounds = template.trait_bounds.as_slice();
            (self.own_definition(&template.name), bounds)
        })
    }

    /// Each associated function the existing compile gave a definition this
    /// module's source writes, with the definition.
    fn assoc_fns(&self) -> impl Iterator<Item = (&'m TopologyTemplate, &'m CompiledAssocFn)> {
        self.source_definitions().flat_map(|template| {
            let assoc_fns = template.assoc_fns.iter();
            assoc_fns.map(move |assoc_fn| (template, assoc_fn))
        })
    }

    /// The existing compile's template of each definition this module's
    /// source writes, one nested in a purpose's body included.
    fn source_definitions(&self) -> impl Iterator<Item = &'m TopologyTemplate> {
        let templates = self.compiled.templates.iter();
        templates.filter(|template| is_source_definition(template))
    }

    fn instance_function_of(
        &self,
        template: &'m TopologyTemplate,
        assoc_fn: &'m CompiledAssocFn,
    ) -> InstanceFunction<'m> {
        InstanceFunction {
            owner: self.own_definition(&template.name),
            bounds: &template.trait_bounds,
            name: &assoc_fn.fn_name,
            trait_default: (!assoc_fn.is_override).then_some(assoc_fn.trait_name.as_str()),
        }
    }

    /// The module's tolerance class: its first well-formed module-level
    /// `#precision`, as the existing compile stores it.
    pub(crate) fn precision(&self) -> Option<PrecisionLength> {
        precision::of_module(self.compiled)
    }

    /// The own tolerance class of the structure or occurrence definition or
    /// the purpose `name` this module declares, the first of that name: the
    /// first well-formed `#precision` its body writes.
    pub(crate) fn own_precision(&self, name: &str) -> Option<PrecisionLength> {
        let pragmas = self
            .parsed
            .declarations
            .iter()
            .find_map(|decl| match decl {
                Declaration::Structure(def) if def.name == name => Some(&def.pragmas),
                Declaration::Occurrence(def) if def.name == name => Some(&def.pragmas),
                Declaration::Purpose(def) if def.name == name => Some(&def.pragmas),
                _ => None,
            })?;
        precision::of_block(pragmas)
    }

    /// The trait bounds and the members of the structure or occurrence
    /// definition `name` this module declares.
    pub(crate) fn own_body(&self, name: &str) -> Option<(&'m [TraitBoundRef], &'m [MemberDecl])> {
        self.parsed.declarations.iter().find_map(|decl| match decl {
            Declaration::Structure(def) if def.name == name => {
                Some((def.trait_bounds.as_slice(), def.members.as_slice()))
            }
            Declaration::Occurrence(def) if def.name == name => {
                Some((def.trait_bounds.as_slice(), def.members.as_slice()))
            }
            _ => None,
        })
    }

    /// Where this module's source writes the structure or occurrence
    /// definition `name`, one nested in a purpose's body included.
    pub(crate) fn own_definition_span(&self, name: &str) -> Option<SourceSpan> {
        self.parsed.declarations.iter().find_map(|decl| match decl {
            Declaration::Structure(def) => (def.name == name).then_some(def.span),
            Declaration::Occurrence(def) => (def.name == name).then_some(def.span),
            Declaration::Purpose(def) => {
                let nested = def.structures.iter().find(|nested| nested.name == name)?;
                Some(nested.span)
            }
            _ => None,
        })
    }

    /// The definition a sub's written target binds to, as the existing
    /// compile checks it: this module's own, then each import's `pub` ones,
    /// then the standard library's.
    pub(crate) fn sub_target(&self, written: &str) -> Option<SubTarget<'m>> {
        let (template, origin) = *self.sub_targets.get(written)?;
        Some(SubTarget {
            name: self.qualified(origin, written),
            template,
        })
    }

    /// The qualified name of the definition `name` declared at `origin`, as
    /// this module's bindings report it.
    fn qualified(&self, origin: Origin<'_>, name: &str) -> DefinitionName {
        let module = match origin.module() {
            None => self.name.clone(),
            Some(path) => Some(module_name(path)),
        };
        DefinitionName::new(module, identifier(name))
    }

    /// The declaration of the purpose `name` this module declares.
    fn own_purpose_decl(&self, name: &str) -> Option<&'m PurposeDef> {
        self.parsed.declarations.iter().find_map(|decl| match decl {
            Declaration::Purpose(declared) if declared.name == name => Some(declared),
            _ => None,
        })
    }

    /// The existing compile's trait `name` this module declares.
    pub(crate) fn own_trait(&self, name: &str) -> Option<&'m CompiledTrait> {
        self.compiled.trait_defs.iter().find(|t| t.name == name)
    }

    /// The declaration of the trait `name` this module declares.
    fn own_trait_decl(&self, name: &str) -> Option<&'m TraitDecl> {
        self.parsed.declarations.iter().find_map(|decl| match decl {
            Declaration::Trait(declared) if declared.name == name => Some(declared),
            _ => None,
        })
    }
}

/// The definition a written name binds to, as a sub's target or a
/// constructor call's definition, and its existing-compile template.
pub(crate) struct SubTarget<'m> {
    pub(crate) name: DefinitionName,
    pub(crate) template: &'m TopologyTemplate,
}

/// An instance associated function, as the module declaring its structure
/// registers it.
pub(crate) struct InstanceFunction<'m> {
    /// The structure whose function it is.
    pub(crate) owner: DefinitionName,
    /// The traits the owner is written to conform to, in its module's text.
    pub(crate) bounds: &'m [String],
    /// The function's name in the trait that declares it.
    pub(crate) name: &'m str,
    /// The trait whose default body the function is, when the owner writes
    /// no `fn` of its own.
    pub(crate) trait_default: Option<&'m str>,
}

/// Every module a program's names can bind into: its user modules and the
/// standard library.
pub(crate) struct ModuleSet<'p, 'm> {
    modules: Vec<&'p ModuleContext<'m>>,
}

/// A purpose a written name binds to: its qualified name, its declaration,
/// and the module that declares it, against which its parameters' kinds
/// resolve.
pub(crate) struct ResolvedPurpose<'p, 'm> {
    pub(crate) name: DefinitionName,
    pub(crate) decl: &'m PurposeDef,
    pub(crate) module: &'p ModuleContext<'m>,
}

/// A trait a written name binds to: its qualified name, its declaration and
/// compile, and the module that declares it, against which its own
/// refinements resolve.
pub(crate) struct ResolvedTrait<'p, 'm> {
    pub(crate) name: DefinitionName,
    pub(crate) decl: &'m TraitDecl,
    pub(crate) compiled: &'m CompiledTrait,
    pub(crate) module: &'p ModuleContext<'m>,
}

impl<'p, 'm> ModuleSet<'p, 'm> {
    pub(crate) fn new(modules: Vec<&'p ModuleContext<'m>>) -> Self {
        Self { modules }
    }

    /// The module named `name`; `None` names the entry file.
    pub(crate) fn module(&self, name: Option<&ModuleName>) -> Option<&'p ModuleContext<'m>> {
        self.modules
            .iter()
            .copied()
            .find(|module| module.name.as_ref() == name)
    }

    /// The trait `written` names in `module`, bound as the existing compile
    /// binds it, with the declaration it was compiled from; `None` when the
    /// name binds to no trait.
    pub(crate) fn trait_named(
        &self,
        module: &'p ModuleContext<'m>,
        written: &str,
    ) -> Option<ResolvedTrait<'p, 'm>> {
        let (compiled, origin) = *module.traits.get(written)?;
        let declaring = self.declaring(module, origin, "trait", written);
        let decl = declaring.own_trait_decl(written).unwrap_or_else(|| {
            panic!(
                "the compiled trait `{written}` of `{}` has a declaration there",
                declaring.path()
            )
        });
        Some(ResolvedTrait {
            name: module.qualified(origin, written),
            decl,
            compiled,
            module: declaring,
        })
    }

    /// The purpose `written` names in `module`, bound as the existing compile
    /// binds it, with the declaration it was compiled from; `None` when the
    /// name binds to no purpose.
    pub(crate) fn purpose_named(
        &self,
        module: &'p ModuleContext<'m>,
        written: &str,
    ) -> Option<ResolvedPurpose<'p, 'm>> {
        let origin = *module.purposes.get(written)?;
        let declaring = self.declaring(module, origin, "purpose", written);
        let decl = declaring.own_purpose_decl(written).unwrap_or_else(|| {
            panic!(
                "the compiled purpose `{written}` of `{}` has a declaration there",
                declaring.path()
            )
        });
        Some(ResolvedPurpose {
            name: module.qualified(origin, written),
            decl,
            module: declaring,
        })
    }

    /// The functions a call of `name` written in `module`'s text can run,
    /// in binding precedence order, each with the module that declares it,
    /// where its own calls bind.
    pub(crate) fn functions_called(
        &self,
        module: &'p ModuleContext<'m>,
        name: &str,
    ) -> Vec<(&'m CompiledFunction, &'p ModuleContext<'m>)> {
        module
            .bound_functions
            .iter()
            .filter(|(function, _)| function.name == name)
            .map(|&(function, origin)| (function, self.declaring(module, origin, "function", name)))
            .collect()
    }

    /// The module that declares the `kind` `name`, which `module` binds at
    /// `origin`.
    fn declaring(
        &self,
        module: &'p ModuleContext<'m>,
        origin: Origin<'_>,
        kind: &str,
        name: &str,
    ) -> &'p ModuleContext<'m> {
        let Some(path) = origin.module() else {
            return module;
        };
        self.modules
            .iter()
            .copied()
            .find(|m| m.path() == path)
            .unwrap_or_else(|| {
                panic!("the {kind} `{name}` binds into `{path}`, a module of the program")
            })
    }
}

/// The units `compiled` can name over `prelude`, registered as the existing
/// compile registers them (`compile_builder::units_phase::phase_units`): the
/// prelude's first, then the module's own. A collision warning or a duplicate
/// is the existing compile's to report, so neither is kept here.
fn unit_registry(compiled: &CompiledModule, prelude: &[&CompiledModule]) -> UnitRegistry {
    let mut registry = UnitRegistry::new();
    let _collision_warnings = seed_prelude_units(&mut registry, prelude);
    for unit in &compiled.units {
        let _duplicate = registry.register(UnitEntry::from_compiled_for_prelude(
            unit,
            compiled.path.clone(),
        ));
    }
    registry
}

/// Whether `template` is a definition the source writes. One whose name is
/// no identifier is the existing compile's own monomorph of a generic, which
/// the second output lowers as a specialisation instead.
fn is_source_definition(template: &TopologyTemplate) -> bool {
    PathName::new(template.name.as_str()).is_ok()
}

/// Whether a module opts out of every prelude, the test the existing compile
/// applies (`compile_builder::pre_pass::effective_prelude`).
pub(crate) fn has_no_prelude(parsed: &ParsedModule) -> bool {
    parsed.pragmas.iter().any(|p| p.name == "no_prelude")
}

/// A module's name as a definition name's module.
pub(crate) fn module_name(path: &ModulePath) -> ModuleName {
    ModuleName::new(path.0.iter().map(|s| identifier(s)).collect())
        .unwrap_or_else(|e| panic!("a compiled module's path `{path}` is a module name: {e:?}"))
}

/// A name the parser accepted as an identifier: a member's, a definition's,
/// or a module path's segment.
pub(crate) fn identifier(text: &str) -> PathName {
    PathName::new(text)
        .unwrap_or_else(|e| panic!("the parser accepts `{text}` only as an identifier: {e:?}"))
}
