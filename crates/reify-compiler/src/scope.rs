use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use reify_core::{DefRef, DimensionVector, Type, ValueCellId};
use reify_ir::{CompiledFunction, EnumDef, Value};

use crate::source_unit::{ExprMode, SourceUnitRecorder};
use crate::source_unit_tables::LOCAL_REFERENCE_ENTITY;
use crate::type_resolution::EnumTable;
use crate::types::{CompiledAssocFnSig, EntityKind, GuardedDeclGroup, TopologyTemplate};
use crate::units::UnitRegistry;

pub(crate) mod module_env_view;
pub(crate) mod sub_facts;

use module_env_view::{EnvWithTables, ModuleEnvView, ModuleProvider};
use sub_facts::{ArmMemberMap, MatchArmSub, ResolvedSub, StructureFacts, SubFacts, SubPorts};

// --- Compilation context ---

/// One `obj.(Trait::fn)(…)` dispatch candidate: a trait instance assoc fn's signature
/// plus whether it is generic.
#[derive(Debug, Clone)]
pub struct AssocFnDispatchCandidate {
    sig: CompiledAssocFnSig,
    /// The sig was resolved against a non-empty type-param scope (fn-level ∪
    /// trait-level), even if the sig itself mentions none of those params.
    is_generic: bool,
}

impl AssocFnDispatchCandidate {
    /// `resolution_type_params` is the type-param scope `sig`'s types were resolved against.
    pub fn new(sig: CompiledAssocFnSig, resolution_type_params: &HashSet<String>) -> Self {
        let is_generic = !resolution_type_params.is_empty();
        let carries_param = |t: &Type| {
            reify_core::overload::type_carries_type_param(t)
                || reify_core::overload::type_carries_dim_param(t)
        };
        debug_assert!(
            is_generic
                || !sig
                    .params
                    .iter()
                    .chain([&sig.return_type])
                    .any(carries_param),
            "AssocFnDispatchCandidate invariant: a sig resolved with no type params in scope \
             carries no type/dim-param leaf; got {sig:?}"
        );
        Self { sig, is_generic }
    }

    pub fn sig(&self) -> &CompiledAssocFnSig {
        &self.sig
    }

    pub fn is_generic(&self) -> bool {
        self.is_generic
    }
}

/// Name scope: maps identifier names to (ValueCellId, Type, Option<guard_cell_id>)
/// within a structure. The guard cell ID tracks which guard (if any) protects this name.
#[doc(hidden)]
#[derive(Clone)]
pub struct CompilationScope<'u> {
    pub entity_name: String,
    pub names: HashMap<String, (ValueCellId, Type, Option<ValueCellId>)>,
    /// Names of ports declared in this structure, for member access disambiguation.
    pub port_names: HashSet<String>,
    /// Names of collection sub-components (sub name : List<T>), for count expression handling.
    pub collection_sub_names: HashSet<String>,
    /// Keyed sub-components (`sub name : Keyed<T> { "k" => {…} }`) → set of
    /// author-assigned keys (task 3931 γ).
    ///
    /// Keyed subs have `is_collection == false`, so they are ABSENT from
    /// `collection_sub_names`; this dedicated map is the gate for keyed
    /// `coll["key"]` access resolution (expr.rs) and supplies the compile-time
    /// key-membership check needed for the missing-key diagnostic. Populated in
    /// the entity.rs Sub pre-pass next to `collection_sub_names.insert`, gated on
    /// `!sub.keyed_members.is_empty()`. Mirrors the `collection_sub_names`
    /// precedent (a dedicated typed set rather than overloading `names`).
    pub keyed_sub_keys: HashMap<String, HashSet<String>>,
    /// Names of this structure's own geometry lets / Solid-params that lower to
    /// `RealizationDecl`s (and therefore have a `named_steps[name]` entry at eval
    /// time).
    ///
    /// Only top-level geometry lets and top-level Solid params are included —
    /// guarded-group lets and guarded Solid params are conservatively excluded.
    ///
    /// The exclusion is about `named_steps` REACHABILITY, not about emission.
    /// Guarded Solid params ARE emitted: `emit_guarded_geometry_realizations`
    /// (entity.rs) recurses into groups at any depth and pushes a
    /// `RealizationDecl` for each (measured — a two-level `where`/`else`
    /// fixture emits all four). What they do not get is a dependable
    /// `named_steps[name]` entry, because whether the realization runs depends
    /// on a guard that is only known at eval time; emitting `GeomRef::Sub(name)`
    /// for such a name would produce an unresolvable sub-ref whenever the arm is
    /// inactive. Guarded geometry LETS emit no realization at all — that is a
    /// separate, unimplemented feature.
    ///
    /// The arm-routing contract for those guarded realizations' synthesized
    /// constraints — and the two pre-existing properties of the guarded-
    /// constraint mechanism it matches — are documented on
    /// `emit_guarded_geometry_realizations` (entity.rs).
    ///
    /// Populated once in `compile_entity` before the geometry pass (while `scope`
    /// is still `let mut`); queried by the generic geometry-arg resolution loop in
    /// `geometry.rs` for the sibling-let pre-check. Mirrors the precedent set by
    /// `collection_sub_names` / `purpose_param_names` — a dedicated typed set for a
    /// category-specific lookup rather than overloading `names`.
    pub geometry_realization_names: HashSet<String>,
    /// Geometry-LIST let name → its statically-unrolled element expressions
    /// (task #5385), owned so no AST lifetime is threaded through the ~40
    /// `compile_geometry_call` call sites.
    ///
    /// A `let holes = generate(3, |i| cylinder(…))` lowers to N sibling
    /// `RealizationDecl`s rather than a value the ordinary expression compiler
    /// can see, so `holes.count` is constant-folded from `self[name].len()`
    /// instead of compiling to a `MethodCall` — see the fold in `expr.rs`'s
    /// `MemberAccess` name-directed pre-pass for why.
    ///
    /// Expanded exactly ONCE, in entity.rs pass 1's Let arm, so all three
    /// consumers — the realization-emission loop, that `.count` fold, and the
    /// `union_all`/`intersection_all` list expansion — read the same elements.
    /// Exactly the top-level lets classified `LetKind::GeometryList`, whose
    /// shape has already passed the element cap (let_kind.rs).
    ///
    /// THE COUNT LIVES HERE AND NOWHERE ELSE (review esc-5385-7). A sibling
    /// name→count map was removed: it duplicated `self[name].len()` for the
    /// sole benefit of the `.count` fold, and entity.rs's own registration
    /// comment argues at length against exactly such a second count.
    ///
    /// `Rc` because `CompilationScope` is DEEP-CLONED per lambda body, per
    /// quantifier predicate and per match arm with payload binders (expr.rs),
    /// and a list may hold up to [`crate::geometry_list::GEOMETRY_LIST_MAX_ELEMENTS`]
    /// fully-owned geometry subtrees. Sharing makes every one of those clones —
    /// and both consumers' `.cloned()` — a refcount bump instead of a 256-subtree
    /// AST copy. The elements are never mutated after pass 1, so nothing needs
    /// `Rc::make_mut`.
    pub geometry_list_elements: HashMap<String, Rc<Vec<reify_ast::Expr>>>,
    /// Geometry-LIST let names that were REJECTED at classification time and
    /// already carry their own Error (task #5385).
    ///
    /// Exactly the lets classified `LetKind::RejectedGeometryList`, inserted by
    /// entity.rs pass 1's Let arm: an over-cap list, a non-literal `generate`
    /// count, or a mixed-kind list literal (`GeometryListRejection`). Each
    /// leaves a name that names no elements, so a
    /// later `union_all(<name>)` would otherwise emit a SECOND, unrelated Error
    /// pointing at the fold rather than at the real defect — the very cascade
    /// entity.rs's registration comment claims to avoid (review esc-5385-3).
    ///
    /// Disjoint from `geometry_list_elements` by construction: a let is either
    /// expanded into that map or rejected into this set, never both.
    pub geometry_list_rejected: HashSet<String>,
    /// THE canonical statement of the #5371 forward-reference rationale. Every
    /// other site that needs it points here rather than restating it.
    ///
    /// Names the enclosing MODULE declares that may appear as a call callee:
    /// its `fn` declarations (local + prelude) AND its structure names, whose
    /// constructors are called with the same syntax. Read by exactly one site —
    /// the terminal first-arg fallback in `expr.rs` — to tell "this name exists
    /// nowhere" from "this name is declared right here but is not resolvable
    /// from this body yet".
    ///
    /// # Why the fallback needs it
    ///
    /// The unified source-order pass in `phase_entities` compiles each `fn` body
    /// against the user fns so far plus the prelude (σ #8393), a table grown in
    /// source order, so a call to a
    /// later-declared sibling — or either half of a mutually-referential pair,
    /// which no reordering can fix — reaches the fallback with a name the module
    /// plainly declares. Entity bodies do not have that problem: their table
    /// holds every module fn from the start, as a signature stub until the
    /// unified pass reaches the fn (PRD stdlib-namespace D-8). Constructors are
    /// the mirror case — wherever the scope's env binds no constructor (`phase_traits`'s
    /// static fn bodies, `compile_assoc_function`'s bodies), `Widget(w: 2mm)` is never
    /// claimed as a `StructureInstanceCtor` and falls through carrying a
    /// declared name (esc-5371-12).
    ///
    /// # What it does NOT do
    ///
    /// It binds NO values — an entry here does not put the name in `names` and
    /// cannot make a forward reference resolve. It only withholds a diagnostic.
    /// Forward references still do not resolve; that is the source-order pass's
    /// documented contract and #6014's business.
    ///
    /// # Shape
    ///
    /// ONE set rather than a fn set and a structure set, because the one reading
    /// site asks one question and never consults either half alone. The two
    /// INPUTS stay separate on `CompilationCtx`, where fn-ness and
    /// structure-ness genuinely differ; [`crate::functions::declared_callable_names`]
    /// merges them at that single consumer.
    ///
    /// `Option<&'u _>` rather than an owned set, mirroring `unit_registry` and
    /// `template_registry` below: the vocabulary is a module-level invariant
    /// built once per phase, and a scope only borrows it. `None` is the honest
    /// default for the entity and test scopes that need no such vocabulary, and
    /// keeps the per-function cost at zero.
    pub declared_callable_names: Option<&'u HashSet<String>>,
    /// Trait member index for qualified access validation: trait_name → set of member names.
    /// Populated from trait_registry in compile_entity.
    pub trait_members: HashMap<String, HashSet<String>>,
    /// Type-param → bound trait names for the entity being compiled.
    ///
    /// Populated in `compile_entity` from `structure.type_params`
    /// (`TypeParamDecl { name, bounds }`). Empty for entities that declare
    /// no type parameters.
    ///
    /// Used by the `Type::TypeParam` member-access branch in `member_access.rs`
    /// (task 4596) to look up the bound trait(s) for a type-param receiver
    /// so the accessed member's static type can be resolved from the trait
    /// contract (not the candidate — the candidate is unknown at L2).
    pub type_param_bounds: HashMap<String, Vec<String>>,
    /// Trait → member name → declared type, for all traits in scope.
    ///
    /// Populated in `compile_entity` from the `trait_registry`, alongside the
    /// existing `trait_members` name-set. Carries only `RequirementKind::Param`
    /// and `RequirementKind::Let` entries (the value-bearing requirements);
    /// `Sub`, `Fn`, and `AssocType` requirements are excluded because they do
    /// not produce a scalar/dimensional value that constraint expressions can
    /// reference.
    ///
    /// Used by the `Type::TypeParam` member-access branch in `member_access.rs`
    /// (task 4596) to resolve the member type from the bound trait's contract
    /// (the only statically-available type source when the receiver is still
    /// an un-resolved TypeParam).
    pub trait_member_types: HashMap<String, HashMap<String, Type>>,
    /// Trait → instance-assoc-fn name → its overloads' dispatch candidates
    /// (sig + genericity).
    ///
    /// Populated in `compile_entity` from the `trait_registry`, alongside
    /// `trait_members`. Carries only **instance** associated functions (those
    /// with a `self` receiver) — the dispatch targets of `obj.(Trait::fn)(…)`.
    /// Static (no-`self`) assoc fns are excluded (they dispatch via the
    /// `TraitStaticCall` path, whose fns are pre-registered in `phase_traits`).
    ///
    /// Used by the `ExprKind::TraitMethodCall` dispatch arm in `expr.rs` to
    /// resolve the correct overload and type the lowered `UserFunctionCall` from
    /// the RESOLVED candidate. The per-conformer `CompiledFunction` is not yet in
    /// `ctx.functions` at entity-body-compile time (it is injected by the
    /// post-entity registration pass), so the call site resolves via the trait
    /// contract threaded here. (Replaced `trait_assoc_fn_return_types:
    /// HashMap<String, HashMap<String, Type>>` in task ε #3943 to support
    /// intra-trait overloads and two-trait same-name disambiguation.)
    pub trait_assoc_fn_overloads:
        HashMap<String, HashMap<String, Vec<AssocFnDispatchCandidate>>>,
    /// Meta block entries for the current entity: key → value.
    pub meta_entries: HashMap<String, String>,
    /// Whether the entity declared a `meta { }` block (even if empty).
    pub has_meta_block: bool,
    /// The unit registry this scope's unit literals resolve against, before
    /// reify-core's builtin unit table (see [`Self::lookup_unit_in_registry`]).
    ///
    /// A compound literal (`300mm/s`) resolves only through it; a bare literal
    /// falls back to the builtin table without it. Every writer in this crate
    /// passes the module's registry (`CompilationCtx::unit_registry`: the
    /// prelude's `pub` units plus the module's own `unit` declarations):
    ///
    /// * entity scopes (`compile_entity`) and purpose scopes
    ///   (`compile_purpose`);
    /// * the ambient-default `<file>` scope (`collect_ambient_defaults`);
    /// * free-fn scopes, through `functions::FnCompileEnv::scope`: free-fn
    ///   param defaults, free-fn bodies and a local trait's static fn bodies
    ///   (task #8173).
    ///
    /// Outside this crate, reify-eval-source's definition scopes
    /// (`definition_scope::{scope_over, purpose_scope_over}`) set the registry
    /// their `DefinitionNames` carries from the existing compile.
    ///
    /// `None` in every scope no writer configures, such as assoc-fn bodies and
    /// defaults, field sources, joint scopes and annotation-materialize scopes
    /// (`annotations::materialize`). A compound literal there draws
    /// `compound unit expression requires a unit registry in scope`. This list
    /// is the home for which positions carry a registry; reify-ir's
    /// `ri_literal` qualification 3 defers to it.
    pub unit_registry: Option<&'u UnitRegistry>,
    /// The name → `TopologyTemplate` view this scope's MEMBER WALK reads:
    /// which members a `StructureRef` receiver has (the "has no member"
    /// check, member-type resolution, `member_path`, the `priv` port-member
    /// gate, connect-param lookup) and the conformer an instance call is keyed
    /// on. It is not the constructor role, which reads [`Self::module`]
    /// through [`Self::constructor`]. #11485 replaces it with the template a
    /// type's `DefRef` names (C-E5).
    ///
    /// [`Self::new`] fills it from the env it hands the scope
    /// ([`ModuleEnvView::template_registry`]), so a scope's member walk and
    /// constructor role read one env: in the existing compile that is the
    /// env's ctor view, and in reify-eval-source's definition scopes their
    /// `DefinitionNames`' registry, which also holds sub targets of any kind
    /// and specialisations under their registered names. `None` in the scopes
    /// whose env binds no constructor (trait-static fn, assoc-fn, field, joint
    /// and annotation-materialize scopes): member accesses on a `StructureRef`
    /// receiver go unchecked there.
    pub template_registry: Option<&'u HashMap<String, &'u TopologyTemplate>>,
    /// The environment of the module whose text this scope compiles (PRD
    /// cross-module-lexical-scoping C-E5), through the scope-side seam
    /// [`ModuleEnvView`]. Its constructor view is the scope's constructor
    /// role ([`Self::constructor`]), its path keys a trait-instance call
    /// whose conformer the template registry does not hold (C-I7), and its
    /// enum and function tables ([`ModuleEnvView::enum_table`],
    /// [`ModuleEnvView::function_table`]) are what the scope's expressions
    /// resolve enum names, variants, matches and calls against.
    ///
    /// In the existing compile those tables are the compile's own, not a
    /// function of the env (C-E2): every position below reads the compile's
    /// resolution enums and its in-progress call table (signature stubs, the
    /// table grown in source order, pending defaults) through an
    /// [`EnvWithTables`] over the env listed. Three positions install other
    /// tables with [`Self::with_tables`]. An imported trait's default code
    /// (`conformance::checker`) and an imported constraint definition's
    /// predicates (`entity::expand_constraint_inst`) read the enum table of
    /// the text's own module, laid over the scope's ([`EnumTable::with_home`]);
    /// a source unit reads its text module's tables
    /// (`source_unit::compile_source_unit`). An annotation-materialize scope
    /// reads the enums it is given and the first function per signature.
    ///
    /// Each writer hands the env whose constructor view is the one its
    /// position binds:
    ///
    /// * entity scopes (`compile_entity`) and free-fn bodies
    ///   (`SourceOrderFnEnv::compile_function_decl`) get an in-progress env:
    ///   the module's templates compiled before them, of every kind,
    ///   occurrences included, over the tier, whose ctor view overlays them on
    ///   the tier's structures (`name_env::overlay_local_templates`). The
    ///   unified pass's compile order (`compile_builder/pass_schedule.rs`)
    ///   decides which those are. A fn body sees the templates declared above
    ///   it plus any declared below that the schedule emits before its slot.
    ///   An entity sees at least every local template it reads outside its own
    ///   read cycle, and the members of that cycle declared above it;
    /// * the free-fn param-default probe (`phase_fn_param_defaults`) and the
    ///   ambient-default `<file>` scope (`collect_ambient_defaults`) get the
    ///   tier env alone;
    /// * purpose scopes (`compile_purpose`) get an env over every template of
    ///   the module and no tier, so they see no prelude template;
    /// * trait-static fn bodies (`register_trait_static_fns`), assoc-fn
    ///   bodies and defaults (`compile_assoc_function`), field sources
    ///   (`compile_field`), joint scopes and annotation-materialize scopes
    ///   (`annotations::materialize`) get
    ///   [`EmptyModuleEnv`](module_env_view::EmptyModuleEnv), which binds no
    ///   constructor: `Foo(..)` is not lowered as one there (esc-5371-12);
    /// * reify-eval-source's definition scopes get their unit's
    ///   `DefinitionNames`, until #11206: its path is the text module's, and
    ///   its constructor view is the unit's own bindings, the same map as
    ///   their template registry.
    pub module: &'u dyn ModuleEnvView,
    /// The module-environment provider (C-E4): the compiled module a
    /// `DefRef`'s `module` names, where a type-directed lookup finds the
    /// definition it names (C-I11). The module under compile is not in its own
    /// provider (a compile's graph holds only finished modules), so a lookup
    /// of one of its own definitions reads this scope's tables instead.
    /// [`NoModules`](module_env_view::NoModules) for a scope compiled outside a
    /// program.
    ///
    /// [`Self::enum_definition`] reads it for enums; #11485 adds the lookups of
    /// structures and traits.
    pub provider: &'u dyn ModuleProvider,
    /// Module-local ctor-view names whose template this scope cannot use
    /// (task #5494, PRD stdlib-namespace D-8).
    ///
    /// Using one — by constructor or by member access — draws
    /// `StructureDeclaredAfterFunction` through `expr.rs`'s
    /// `later_declared_structure_error` rather than silently degrading (a
    /// generic call, the permissive member fallback, or a same-named prelude
    /// template). Its two writers fill it differently:
    ///
    /// * the unified source-order pass
    ///   (`SourceOrderFnEnv::compile_function_decl`) sets the module's
    ///   `structure def`s with no template compiled before the fn's slot —
    ///   occurrences deliberately excluded. Those are the ones declared below
    ///   the fn, except any the schedule emits earlier (the residual in
    ///   `compile_builder/pass_schedule.rs`'s module doc). This is where the
    ///   error reaches the user;
    /// * the early-default probe (`phase_fn_param_defaults`) sets EVERY local
    ///   ctor-view name ([`crate::compile_builder::ctx::CompilationCtx::local_entity_names`]),
    ///   because its ctor view holds no local template. It discards those
    ///   diagnostics and reads the code only as "these defaults need a local
    ///   template".
    ///
    /// Only free-fn scopes set this. Entity scopes leave it `None`
    /// (`compile_entity` reports forward entity references its own way), and so
    /// do trait-static and assoc-fn scopes (#5371's documented ruling).
    pub unavailable_local_template_names: Option<&'u HashSet<String>>,
    /// The same-module fn overloads whose param defaults are not yet compiled,
    /// because a default uses a same-module structure (task #5494, PRD
    /// stdlib-namespace D-8; `functions::FnParamDefaults::NeedLocalTemplates`),
    /// among the stubs of the table this scope resolves calls against.
    ///
    /// A call that omits such a default, resolved against a table holding the
    /// overload's signature stub, cannot pad. `expr.rs`'s `pending_default_error`
    /// reports it as `FnDefaultNotYetAvailable` rather than a bare
    /// `NoMatchingOverload`. `None` where the table never holds such a stub.
    pub(crate) fns_with_pending_defaults: Option<&'u crate::call_table::PendingDefaults>,
    /// Whether this scope is an entity (structure or occurrence) scope where `self` is valid.
    /// False for function and purpose scopes, where `self` must produce an "unresolved name" error.
    pub is_entity_scope: bool,
    /// Whether the current structure has at least one geometry-producing let binding
    /// (e.g., `let shape = box(...)`). Used to gate @face/@edge selectors at compile time.
    pub has_geometry: bool,
    /// Names of purpose params registered in this scope (task-2181 β, contract C1).
    ///
    /// Isolated from `names` so that future let-bindings in purpose bodies (task δ)
    /// cannot masquerade as purpose params in the `purpose_param_root` lookup.
    /// Mirrors the precedent of `port_names`/`collection_sub_names` (dedicated typed
    /// sets for category-specific lookups rather than overloading `names`).
    ///
    /// Only populated by `compile_purpose` via `register_purpose_param`; queried
    /// by `purpose_param_root` from the purpose-subject member-ref arm in `expr.rs`.
    pub purpose_param_names: HashSet<String>,
    /// Match-arm clusters keyed by their shared logical name (task 2372).
    ///
    /// Deliberately separate from `names` so that outside-match collision
    /// diagnostics (task 2375) cannot misfire on cluster members registered
    /// here — collisions are detected at pre-pass time and suppress the cluster
    /// before it ever reaches this map.
    /// Populated by `register_match_arm_group`; queried by `resolve_match_arm_group`.
    ///
    /// `BTreeMap` (not `HashMap`) so that iteration over the collected
    /// `TopologyTemplate::match_arm_groups` is deterministic across compiles —
    /// snapshot tests, JSON serialization, and downstream union typing (task
    /// 2373) all depend on a stable order. Mirrors the precedent set by
    /// `meta_entries` hashing (entity.rs ~line 1656) which sorts keys for the
    /// same reason.
    pub match_arm_groups: BTreeMap<String, GuardedDeclGroup>,
    /// Per-arm member-type maps for match-arm clusters (task 2373).
    ///
    /// Keyed by group logical name; the inner Vec is in arm-order (matches
    /// `match_arm_groups[name].arms`). Each entry is `(structure_name,
    /// member_types)` where `member_types[m] = T` for the arm's child
    /// template.
    ///
    /// Used by `expr.rs` to type-check nested `self.<cluster>.<inner>`
    /// access on a per-arm basis: the cluster's sub record
    /// ([`Self::sub_facts`]) only retains the last resolved arm's members, so
    /// per-arm differentiation requires this parallel map.
    ///
    /// Populated in `compile_match_arm_decl_group` (entity.rs) on the success
    /// path, atomically with `register_match_arm_group` — the producer-side
    /// invariant `match_arm_groups.keys() == match_arm_group_arm_member_types.keys()`
    /// is enforced by an unconditional `assert!` in `compile_entity` (task 2872).
    pub match_arm_group_arm_member_types: HashMap<String, Vec<ArmMemberMap>>,
    /// Which compile expressions get in this scope. `Existing` from [`Self::new`];
    /// only `source_unit::compile_source_unit` sets the source-unit mode, and
    /// every scope derived from it by a clone inherits it.
    pub(crate) expr_mode: ExprMode<'u>,
    /// What this scope knows about each of its subs, by sub name: filled by
    /// [`Self::record_sub`], [`Self::record_match_arm_cluster`] and
    /// [`Self::record_sub_members`], read through [`Self::sub_facts`].
    subs: HashMap<String, SubFacts>,
    /// What this scope knows about each structure one of its subs is declared
    /// as, by structure name: read through [`Self::structure_trait_bounds`]
    /// and [`Self::structure_assoc_fn_keys`].
    structures: HashMap<String, StructureFacts>,
}

/// An overlay of a scope's own env with other enum and function tables,
/// made by [`CompilationScope::tables_overlay`] and taken by
/// [`CompilationScope::with_tables`]. Its field is private to this module, so
/// no other position can wrap an overlay of some other env in one.
pub(crate) struct TablesOverlay<'v>(EnvWithTables<'v>);

impl<'u> CompilationScope<'u> {
    /// A scope for the text of `entity_name`, compiled in the module `module`
    /// is the environment of, with `provider` the modules it can look a
    /// definition up in. It binds no value; its member-walk registry is the
    /// env's ([`Self::template_registry`]).
    pub fn new(
        entity_name: &str,
        module: &'u dyn ModuleEnvView,
        provider: &'u dyn ModuleProvider,
    ) -> Self {
        CompilationScope {
            entity_name: entity_name.to_string(),
            names: HashMap::new(),
            port_names: HashSet::new(),
            collection_sub_names: HashSet::new(),
            keyed_sub_keys: HashMap::new(),
            geometry_realization_names: HashSet::new(),
            geometry_list_elements: HashMap::new(),
            geometry_list_rejected: HashSet::new(),
            declared_callable_names: None,
            trait_members: HashMap::new(),
            type_param_bounds: HashMap::new(),
            trait_member_types: HashMap::new(),
            trait_assoc_fn_overloads: HashMap::new(),
            meta_entries: HashMap::new(),
            has_meta_block: false,
            unit_registry: None,
            template_registry: module.template_registry(),
            module,
            provider,
            unavailable_local_template_names: None,
            fns_with_pending_defaults: None,
            is_entity_scope: false,
            has_geometry: false,
            match_arm_groups: BTreeMap::new(),
            match_arm_group_arm_member_types: HashMap::new(),
            purpose_param_names: HashSet::new(),
            expr_mode: ExprMode::Existing,
            subs: HashMap::new(),
            structures: HashMap::new(),
        }
    }

    /// A scope for crate-internal tests, over an empty env at the empty
    /// module path and a provider that holds no module.
    #[cfg(test)]
    pub(crate) fn unbound(entity_name: &str) -> CompilationScope<'static> {
        static UNBOUND_PATH: reify_core::ModulePath = reify_core::ModulePath(Vec::new());
        static UNBOUND_ENV: module_env_view::EmptyModuleEnv<'static> =
            module_env_view::EmptyModuleEnv::at(&UNBOUND_PATH);
        CompilationScope::new(entity_name, &UNBOUND_ENV, &module_env_view::NoModules)
    }

    /// This scope's own env answering `enums` and `functions` for its
    /// tables, for [`Self::with_tables`]. The only way to build a
    /// [`TablesOverlay`] outside this module, so an overlay is over a scope's
    /// env by construction.
    pub(crate) fn tables_overlay<'v>(
        &self,
        enums: &'v EnumTable<'v>,
        functions: &'v [CompiledFunction],
    ) -> TablesOverlay<'v>
    where
        'u: 'v,
    {
        TablesOverlay(EnvWithTables::over(self.module, enums, functions))
    }

    /// This scope over `tables`, an overlay of its own env
    /// ([`Self::tables_overlay`]): every binding is kept, and its expressions
    /// resolve against `tables`' enum and function tables. How a position
    /// installs tables other than its scope's own: the enum table of an
    /// imported trait default (`conformance::checker`) and of an imported
    /// constraint definition's predicates (`entity::expand_constraint_inst`),
    /// both through [`in_origin_scope`], and a source unit's text-module
    /// tables (`source_unit::compile_source_unit`).
    ///
    /// `tables` must be over [`Self::module`], which debug builds assert: an
    /// overlay made by another scope, over another env, would change the
    /// derived scope's constructor role and path.
    pub(crate) fn with_tables<'v>(&self, tables: &'v TablesOverlay<'v>) -> CompilationScope<'v>
    where
        'u: 'v,
    {
        debug_assert!(
            std::ptr::addr_eq(
                tables.0.env() as *const dyn ModuleEnvView,
                self.module as *const dyn ModuleEnvView,
            ),
            "with_tables: the overlay must be over the scope's own env, or the derived scope \
             of `{}` would bind other names",
            self.entity_name,
        );
        let mut scope: CompilationScope<'v> = self.clone();
        scope.module = &tables.0;
        scope
    }

    /// The enum `def` names (C-I11), wherever its module sits in the program:
    /// this scope's own table holds the enums its module declares and imports,
    /// and the provider holds every other module. `None` when neither has it.
    pub(crate) fn enum_definition(&self, def: &DefRef) -> Option<&'u EnumDef> {
        let (module, provider) = (self.module, self.provider);
        module.enum_table().definition(def).or_else(|| {
            let declaring = provider.compiled_module(&def.module)?;
            declaring.enum_defs.iter().find(|e| e.name == def.name)
        })
    }

    /// The enum a `match` on a value of type `ty` dispatches on, with the name
    /// a diagnostic about it prints; `None` when `ty` is no enum's type or its
    /// enum is not found. A generic enum's type carries no module yet, so it is
    /// found by bare name.
    pub(crate) fn match_enum(&self, ty: &Type) -> Option<(&'u EnumDef, String)> {
        let module = self.module;
        let enums = module.enum_table();
        match ty {
            Type::Enum(def) => Some((self.enum_definition(def)?, enums.diagnostic_name(def))),
            Type::Applied { name, .. } => enums
                .all_including_hidden()
                .iter()
                .find(|e| e.name == *name)
                .map(|e| (e, name.clone())),
            _ => None,
        }
    }

    /// The unit being compiled, in the source-unit mode.
    pub(crate) fn source_unit(&self) -> Option<&'u SourceUnitRecorder<'u>> {
        match self.expr_mode {
            ExprMode::Existing => None,
            ExprMode::SourceUnit(recorder) => Some(recorder),
        }
    }

    /// The entity a lambda's, quantifier's or match arm's binder is minted
    /// under: the definition's name in the existing compile, and in the
    /// source-unit mode a stamp that names no definition, so equal text gives
    /// equal binders. Either way it differs from `entity_name` once prefixed,
    /// which is how a binder is told from a member.
    pub(crate) fn binder_stamp(&self) -> &str {
        match self.expr_mode {
            ExprMode::Existing => &self.entity_name,
            ExprMode::SourceUnit(_) => LOCAL_REFERENCE_ENTITY,
        }
    }

    /// Set the unit registry reference for this scope.
    pub fn set_unit_registry(&mut self, registry: &'u UnitRegistry) {
        self.unit_registry = Some(registry);
    }

    /// The structure `name` constructs in this scope: the template its
    /// module env's constructor view binds `name` to, when that is a
    /// `structure def`, since only those are constructible via `Foo()` (task
    /// 3540 / esc-3540-177 RULING 1). The one constructor-role question the
    /// `auto`-argument gate and the `StructureInstanceCtor` lowering both ask
    /// (task 3808).
    pub(crate) fn constructor(&self, name: &str) -> Option<&'u TopologyTemplate> {
        let module: &'u dyn ModuleEnvView = self.module;
        module
            .constructor(name)
            .filter(|template| template.entity_kind == EntityKind::Structure)
    }

    /// Set [`Self::template_registry`] to a map other than the env's: a
    /// test's hand-built member walk. [`Self::new`] fills it from the env,
    /// and no compile overrides that, so this is test-only.
    #[cfg(test)]
    pub(crate) fn set_template_registry(
        &mut self,
        registry: &'u HashMap<String, &'u TopologyTemplate>,
    ) {
        self.template_registry = Some(registry);
    }

    /// Set [`Self::unavailable_local_template_names`] (task #5494). Called
    /// from `functions::FnCompileEnv::scope` for the param-default and body
    /// scopes of a free fn.
    pub(crate) fn set_unavailable_local_template_names(&mut self, names: &'u HashSet<String>) {
        self.unavailable_local_template_names = Some(names);
    }

    /// Tell this scope which stubs of `calls`' table cannot pad yet
    /// ([`Self::fns_with_pending_defaults`]).
    pub(crate) fn mark_pending_stubs(&mut self, calls: crate::call_table::CallTable<'u>) {
        self.fns_with_pending_defaults = calls.fns_with_pending_defaults;
    }

    /// Register an identifier as a purpose param in this scope (task-2181 β, contract C1).
    ///
    /// Call once per param from `compile_purpose`'s param loop, right after
    /// `scope.register(&param.name, Type::StructureRef(...))`. This populates
    /// `purpose_param_names` so `purpose_param_root` can distinguish purpose params
    /// from future let-bindings (task δ) without changing the general `names` map.
    pub fn register_purpose_param(&mut self, name: &str) {
        self.purpose_param_names.insert(name.to_string());
    }

    /// Return the param name if `ident` is a registered purpose param, else `None` (task-2181 β).
    ///
    /// Used by `expr.rs`'s purpose-subject member-ref arm to obtain the `param_root` for the
    /// per-param entity stamp `format!("{}::{}", purpose_name, param_root)`. Returns `None`
    /// for any identifier that was not explicitly registered via `register_purpose_param`, which
    /// forward-guards against future let-bindings in purpose bodies (task δ) accidentally
    /// triggering the per-param stamp arm.
    pub fn purpose_param_root(&self, ident: &str) -> Option<&str> {
        self.purpose_param_names.get(ident).map(|s| s.as_str())
    }

    /// Look up a unit by name, applying factor and offset.
    /// Returns None if the unit is not in the registry.
    pub fn lookup_unit_in_registry(
        &self,
        value: f64,
        unit: &str,
    ) -> Option<(Value, DimensionVector)> {
        self.unit_registry?.lookup(unit).map(|entry| {
            let si_value = value * entry.factor + entry.offset.unwrap_or(0.0);
            (
                Value::Scalar {
                    si_value,
                    dimension: entry.dimension,
                },
                entry.dimension,
            )
        })
    }

    pub fn register(&mut self, name: &str, ty: Type) {
        let id = ValueCellId::new(&self.entity_name, name);
        self.names.insert(name.to_string(), (id, ty, None));
    }

    pub fn register_guarded(&mut self, name: &str, ty: Type, guard: ValueCellId) {
        let id = ValueCellId::new(&self.entity_name, name);
        self.names.insert(name.to_string(), (id, ty, Some(guard)));
    }

    /// Insert `name → (id, ty, None)` only if `name` is not already registered.
    ///
    /// Returns `None` if the entry was inserted (vacant), or `Some(ty)` handing
    /// back the rejected type if the name was already registered (occupied) —
    /// callers can log the ignored type on conflict without paying for a clone on
    /// the hot insertion path. Unlike `register`, this method is guaranteed never
    /// to overwrite an existing registration.
    pub fn register_if_absent(&mut self, name: &str, ty: Type) -> Option<Type> {
        use std::collections::hash_map::Entry;
        match self.names.entry(name.to_string()) {
            Entry::Vacant(e) => {
                let id = ValueCellId::new(&self.entity_name, name);
                e.insert((id, ty, None));
                None
            }
            Entry::Occupied(_) => Some(ty),
        }
    }

    pub fn resolve(&self, name: &str) -> Option<(&ValueCellId, &Type)> {
        self.names.get(name).map(|(id, ty, _)| (id, ty))
    }

    /// The guard cell a name was registered under, if it is a guarded member.
    ///
    /// Reads the THIRD slot of the `names` entry, which `resolve` above reads
    /// the first two of and discards. No new state: `register_guarded` records
    /// the guard cell there already, from `compile_block_guard`'s sweep over a
    /// group's `members` / `else_members` (guards.rs). For a NESTED group's
    /// member this yields that group's OWN inner guard cell, because each
    /// group registers only its own two member vecs.
    ///
    /// `None` for an unguarded name (registered via `register` /
    /// `register_if_absent`) and for a name that is not in scope at all.
    pub fn resolve_guard(&self, name: &str) -> Option<&ValueCellId> {
        self.names
            .get(name)
            .and_then(|(_, _, guard)| guard.as_ref())
    }

    /// True iff `name` still names THIS entity's geometry-LIST let — i.e. it has
    /// not been shadowed by a binder introduced in a derived scope (task #5385).
    ///
    /// `geometry_list_elements` is populated exactly once,
    /// in entity.rs pass 1, and is then inherited VERBATIM by every derived
    /// scope: `expr.rs` clones `scope` for a lambda body, for a quantifier
    /// predicate, and for a `match` arm carrying `VariantBind` payload binders.
    /// Each of those registers its binder in `names` ONLY, leaving the inherited
    /// geometry-list map intact — so a bare-name lookup in that map resolves a
    /// SHADOWING binder to the outer let's data, yielding a silently-wrong
    /// compile-time constant (`holes.count` folded to the outer length, or
    /// `union_all(holes)` expanded over the outer let's elements). Every
    /// geometry-list-keyed lookup must therefore be gated on this predicate.
    ///
    /// The entity comparison is the discriminator. The let itself is registered
    /// through [`Self::register`], which mints `ValueCellId::new(&self.entity_name,
    /// name)`; each derived binder is minted against a freshly generated entity
    /// (`$lambdaN.<entity>`, `$quantN.<entity>`, `$matcharmN.<entity>`), and
    /// `entity_name` is deliberately NOT rewritten when the scope is cloned. So
    /// `id.entity == self.entity_name` holds for the declaring let and fails for
    /// every shadowing binder.
    ///
    /// The `List<Geometry>` type check is a second, independent belt: entity.rs
    /// pass 1 registers a geometry-list let at exactly that type, so a name that
    /// resolves to anything else was never the let this map is keyed on.
    pub(crate) fn geometry_list_binding_is_live(&self, name: &str) -> bool {
        match self.resolve(name) {
            Some((id, Type::List(elem))) => {
                **elem == Type::Geometry && id.entity == self.entity_name
            }
            _ => false,
        }
    }

    /// True iff `name` is a geometry-LIST let this entity already rejected with
    /// its own Error, and has not since been shadowed (task #5385).
    ///
    /// Callers use this to stay SILENT rather than pile a second diagnostic on
    /// a let the user has already been told about.
    ///
    /// EVERY rejection registers the name as `List<Geometry>`, so a rejected
    /// name always resolves: `compile_entity`'s pass 1 Let arm does so for a
    /// `LetKind::RejectedGeometryList`, for the stated reason that downstream
    /// reads should type-check rather than cascade a second, unrelated
    /// diagnostic. "Routes the let out" therefore
    /// means out of LOWERING — no value cell, no realizations — never out of
    /// scope.
    ///
    /// Rejection alone is consequently not sufficient: a rejected name must
    /// ALSO still be live, i.e. pass the same entity-stamp check
    /// [`Self::geometry_list_binding_is_live`] applies, so a lambda param that
    /// happens to reuse a rejected name gets ordinary treatment.
    pub(crate) fn geometry_list_was_rejected(&self, name: &str) -> bool {
        self.geometry_list_rejected.contains(name) && self.geometry_list_binding_is_live(name)
    }

    /// Register a match-arm `GuardedDeclGroup` under its logical name.
    ///
    /// Stored in `match_arm_groups` — deliberately separate from `names` so that
    /// outside-match collision diagnostics (task 2375) cannot misfire on cluster
    /// members; the cluster-isolation invariant prevents collisions with
    /// outside-of-match decls from surfacing as cluster-internal duplicates.
    ///
    /// Callers must never register the same `name` twice. In practice,
    /// `compile_match_arm_decl_group` (entity.rs) emits a
    /// "duplicate match-arm cluster name" diagnostic and returns early before
    /// reaching this call for a second cluster with the same name. The
    /// `debug_assert!` below is a defensive backstop: it will fire loudly in
    /// debug builds if a future refactor bypasses that early return.
    pub fn register_match_arm_group(&mut self, name: &str, group: GuardedDeclGroup) {
        debug_assert!(
            !self.match_arm_groups.contains_key(name),
            "duplicate cluster registration for '{}'",
            name
        );
        self.match_arm_groups.insert(name.to_string(), group);
    }

    /// Look up a match-arm cluster by its logical name.
    ///
    /// Returns `None` if no cluster has been registered under `name`. This never
    /// consults `self.names`, preserving the separation-from-`names` invariant.
    pub fn resolve_match_arm_group(&self, name: &str) -> Option<&GuardedDeclGroup> {
        self.match_arm_groups.get(name)
    }

    /// Record a plain `sub` declared as `structure_name`, from its resolved
    /// child template (`None` when the child is not resolvable here).
    ///
    /// A resolved child replaces the sub's member and port facts wholesale
    /// and records the child structure's [`StructureFacts`]; `resolve_arm`
    /// resolves the child's own match-arm arms' structure names to templates.
    /// See [`SubFacts::redeclare`] for a sub name declared twice.
    pub(crate) fn record_sub<'t>(
        &mut self,
        sub_name: &str,
        structure_name: &str,
        child: Option<&'t TopologyTemplate>,
        resolve_arm: impl Fn(&str) -> Option<&'t TopologyTemplate>,
    ) {
        if let Some(child) = child {
            self.record_structure(structure_name, child);
        }
        self.upsert_sub(
            sub_name,
            structure_name,
            child.map(|c| ResolvedSub::of_child(c, resolve_arm)),
            child.map(SubPorts::of_child),
        );
    }

    /// Record a match-arm cluster: one `sub` per arm (`None` for an arm whose
    /// member is not a `sub`), all normally sharing the cluster's
    /// `logical_name`.
    ///
    /// Each sub arm is recorded in order like a plain sub without ports, so
    /// the structure name is the last arm's and the member facts the last
    /// RESOLVED arm's. The ports under `logical_name` are then the fold over
    /// every arm ([`SubPorts::of_match_arm_cluster`]): no single arm can
    /// answer for the cluster, so a contested port direction is dropped and
    /// any unresolvable or non-`sub` arm empties the directions and leaves
    /// the declared names unknown.
    pub(crate) fn record_match_arm_cluster(
        &mut self,
        logical_name: Option<&str>,
        arms: &[Option<MatchArmSub<'_>>],
    ) {
        for arm in arms.iter().flatten() {
            if let Some(child) = arm.child {
                self.record_structure(arm.structure_name, child);
            }
            self.upsert_sub(
                arm.sub_name,
                arm.structure_name,
                arm.child.map(ResolvedSub::of_arm_child),
                None,
            );
        }
        if let Some(facts) = logical_name.and_then(|name| self.subs.get_mut(name)) {
            let children: Vec<Option<&TopologyTemplate>> = arms
                .iter()
                .map(|arm| arm.as_ref().and_then(|a| a.child))
                .collect();
            facts.set_ports(SubPorts::of_match_arm_cluster(&children));
        }
    }

    /// Record a sub whose member facts the caller projected from the child
    /// itself (`None` = forward-declared). Records no ports, nested clusters
    /// or structure facts; pair it with [`Self::record_structure`].
    #[doc(hidden)]
    // G-allow: reify-eval-source's definition_scope::register_sub calls this, reached in production from the session layer (#10551); the corpus runner exercises it until then
    pub fn record_sub_members(
        &mut self,
        sub_name: &str,
        structure_name: &str,
        resolved: Option<ResolvedSub>,
    ) {
        self.upsert_sub(sub_name, structure_name, resolved, None);
    }

    /// Record `template`'s trait bounds and instance assoc-fn keys under
    /// `structure_name`, the name a sub is declared as.
    #[doc(hidden)]
    // G-allow: reify-eval-source's definition_scope::register_sub calls this, reached in production from the session layer (#10551); the corpus runner exercises it until then
    pub fn record_structure(&mut self, structure_name: &str, template: &TopologyTemplate) {
        self.structures.insert(
            structure_name.to_owned(),
            StructureFacts::of_template(template),
        );
    }

    /// The one upsert every sub writer goes through.
    fn upsert_sub(
        &mut self,
        sub_name: &str,
        structure_name: &str,
        resolved: Option<ResolvedSub>,
        ports: Option<SubPorts>,
    ) {
        match self.subs.get_mut(sub_name) {
            Some(facts) => facts.redeclare(structure_name, resolved, ports),
            None => {
                self.subs.insert(
                    sub_name.to_owned(),
                    SubFacts::declared(structure_name, resolved, ports),
                );
            }
        }
    }

    /// What this scope knows about its sub `sub_name`; `None` when the name
    /// is not a sub here.
    pub(crate) fn sub_facts(&self, sub_name: &str) -> Option<&SubFacts> {
        self.subs.get(sub_name)
    }

    /// The traits `structure_name` directly declares it conforms to, when a
    /// sub of this scope is declared as that structure and it resolved.
    pub(crate) fn structure_trait_bounds(&self, structure_name: &str) -> Option<&[String]> {
        self.structures
            .get(structure_name)
            .map(StructureFacts::trait_bounds)
    }

    /// The `(declaring_trait, fn_name)` instance assoc fns `structure_name`
    /// provides, when a sub of this scope is declared as that structure and
    /// it resolved. Keyed by the DECLARING trait, so a refinement-inherited
    /// fn validates under its parent trait, unlike
    /// [`Self::structure_trait_bounds`].
    pub(crate) fn structure_assoc_fn_keys(
        &self,
        structure_name: &str,
    ) -> Option<&HashSet<(String, String)>> {
        self.structures
            .get(structure_name)
            .map(StructureFacts::assoc_fn_keys)
    }

    /// Returns `true` when `self.<sub_name>.<member>` should lower to a
    /// cross-sub geometry handle on the compile side.
    ///
    /// The predicate holds when `sub_name` has a sub record and either
    /// [`SubFacts::has_realization`] holds for `member` or the record
    /// [`SubFacts::is_forward_declared`] (the child was not compiled before
    /// the parent: its target shares a read cycle with the parent and is
    /// declared after it, or is not a local structure, see
    /// `compile_builder/pass_schedule.rs`; see the forward-declared optimism
    /// rationale in `try_resolve_cross_sub_geometry_value_ref` and
    /// `try_resolve_cross_sub_geom_ref`).
    ///
    /// Its one caller is `geometry_operand.rs::try_resolve_cross_sub_geom_ref`,
    /// which lowers the access to `GeomRef::Sub` in geometry-arg position.
    /// The value-ref path for the same access in expression position,
    /// `member_access.rs::try_resolve_cross_sub_geometry_value_ref`, does not
    /// call it: it reads [`SubFacts::has_realization`] and
    /// [`SubFacts::is_forward_declared`] from one record lookup separately,
    /// because it emits a different expression depending on which one holds.
    /// Both paths read the same record, so they agree on WHETHER the access
    /// is cross-sub geometry; they are not one shared predicate.
    ///
    /// The eval-side handshake (`engine_build.rs` populating
    /// `named_steps["<sub>.<member>"]`) and the unresolvable-handle diagnostic
    /// (`geometry_ops.rs::resolve_geom_ref`) are outside this predicate.
    pub(crate) fn sub_member_is_cross_sub_geometry_or_forward_declared(
        &self,
        sub_name: &str,
        member: &str,
    ) -> bool {
        self.sub_facts(sub_name)
            .is_some_and(|f| f.has_realization(member) || f.is_forward_declared())
    }
}

/// `compile` run on the scope text of another module compiles in: `scope` itself, or, when
/// `origin` says what enum names mean in that text, `scope` reading `origin` for its enum
/// table. Only the enum table changes: the derived scope keeps `scope`'s bindings and its
/// function table.
pub(crate) fn in_origin_scope<R>(
    scope: &CompilationScope<'_>,
    origin: Option<&EnumTable<'_>>,
    compile: impl FnOnce(&CompilationScope<'_>) -> R,
) -> R {
    let Some(origin) = origin else {
        return compile(scope);
    };
    let tables = scope.tables_overlay(origin, scope.module.function_table());
    compile(&scope.with_tables(&tables))
}

#[cfg(test)]
mod tests;
