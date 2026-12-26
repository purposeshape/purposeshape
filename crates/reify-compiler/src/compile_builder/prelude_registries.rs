//! The prelude-derived lookup tables the entity-compile recursion
//! (`entity::compile_entity`) threads through, and the one sub-target
//! resolver that reads them.
//!
//! They live here, not in `entity.rs`, to keep that file from growing
//! (heuristic 14). This module imports downward only (`module_env`,
//! `conformance`, `types`), and `entity` and `entities_phase` import it, so
//! the INV-ARCH-1 SCCs (`scripts/module-scc-baseline.json`) are unchanged.

use std::collections::{HashMap, HashSet};

use crate::compile_builder::module_env::ModuleEnv;
use crate::conformance::ObligationProvenance;
use crate::scope::module_env_view::ModuleProvider;
use crate::types::{TopologyTemplate, find_template};

/// The prelude-derived lookup tables `compile_entity` threads through the
/// entity-compile recursion, bundled into one named-field value.
///
/// The constructor view and the sub-target view both map names to prelude
/// templates, with different meanings, so as adjacent positional parameters in
/// an already 20+-argument signature a future call site could transpose them
/// and the compiler could not catch it — and the resulting bug (the
/// Structure-filtered view used for sub targets) is exactly the one task #5867
/// fixed. Both are now read by name off envs over [`Self::tier_env`]'s tier
/// (an entity env's [`ModuleEnv::ctor_view`], [`ModuleEnv::sub_target_view`]),
/// so that transposition stays unspellable.
///
/// `'r` is the borrow of the phase-local tables. `'e` is the tier env's, and
/// the obligation provenance's, which reads the env's tables: an env builds
/// its tables on first read, so it is invariant over its lifetime and must not
/// pin `'r`.
pub(crate) struct PreludeRegistries<'r, 'e> {
    /// The compile's tier env, the env over no own definition. CONSTRUCTOR
    /// lowering reads the ctor view of an env over its tier and the templates
    /// compiled so far (`compile_entity`'s entity env, [`ModuleEnv::ctor_view`]):
    /// the `EntityKind::Structure`-FILTERED view of the prelude, because only `structure def`s are constructible via
    /// `Foo()` (task 3540 / esc-3540-177 RULING 1). SUB-TARGET resolution
    /// reads its sub-target view ([`ModuleEnv::sub_target_view`]), each name
    /// bound by [`crate::name_env`] (NS-P1) and UNFILTERED by `EntityKind`,
    /// because a sub target may be an occurrence (`sub o = STLOutput(…)`),
    /// only via [`resolve_sub_target_template`].
    pub(crate) tier_env: &'e ModuleEnv<'e>,
    /// The compile's module-environment provider, which each entity scope
    /// carries (`CompilationScope::provider`).
    pub(crate) provider: &'r dyn ModuleProvider,
    /// Entity names THIS module declares itself (local only — never seeded
    /// from the prelude). Suppresses the prelude fallback for a name the
    /// module owns; see property 1 of [`resolve_sub_target_template`].
    pub(crate) local_entity_names: &'r HashSet<String>,
    /// Each imported trait's defining-module enum names, by trait name, which
    /// that trait's default code may spell.
    pub(crate) trait_home_enums: &'r HashMap<String, HashSet<String>>,
    /// Where a shadowed trait-obligation name comes from, for conformance's error.
    pub(crate) obligation_provenance: &'e ObligationProvenance<'e>,
}

/// Resolve a **sub-target** template by name: module-local first, stdlib
/// prelude second.
///
/// This is the compile-side single source of truth for the question "which
/// template does `sub x = Foo(…)` / `sub x : Foo` point at?", mirroring
/// `reify_eval::DefEnv::resolve_template` on the eval side. Every
/// sub-target lookup in `entity.rs` routes through here so no resolver on the
/// path is left module-only — the asymmetry that caused esc-5360-9, where one
/// resolver gained the prelude fallback and its sibling did not.
///
/// Three properties the callers depend on:
///
/// 1. **Module-local definitions shadow the prelude — in BOTH declaration
///    orders.** `find_template` is consulted first, so a user module that
///    defines its own `DisplayStyle` wins over the stdlib one. That arm alone
///    is not enough, though: `templates` holds only the templates compiled
///    EARLIER in the module, so a local definition appearing AFTER its first
///    use would miss it and bind to the prelude instead. The
///    `local_entity_names` guard closes that hole by suppressing the prelude
///    arm for any name the module declares, restoring the pre-existing
///    forward-declared/optimistic path for that case. MEASURED without the
///    guard: `structure def User { sub c = Color(alpha: 0.5mm) … }` followed by
///    a local `structure def Color` bound to stdlib `Color` (the
///    `structure def Color` of `stdlib/materials_appearance.ri`) and
///    hard-errored `unknown member 'alpha' on sub 'c'` — a new build failure
///    on source that compiled clean before.
///    Guard reach: `local_entity_names` comes from `ctx.seen_entity_names`,
///    which `pre_pass::collect_decl_refs` fills via
///    `CompilationCtx::record_or_report_duplicate` from EVERY entity
///    declaration in the module — top-level `Declaration::Structure` /
///    `Declaration::Occurrence` AND the structures nested inside a
///    `Declaration::Purpose` body (task 4639), all recorded under a
///    "structure"/"occurrence" kind. So a purpose-nested definition shadows a
///    prelude name exactly as a top-level one does. What the guard does NOT
///    see is a template that was never a source declaration — a synthesized
///    monomorph — whose name is mangled and so cannot collide with a prelude
///    entity name in the first place.
/// 2. **The prelude fallback is load-bearing, not belt-and-braces.** Stdlib
///    templates live in the prelude and are deliberately NOT merged into
///    `CompiledModule::templates` (io-export δ / esc-4287-15), so a bare
///    `find_template` never sees them. Task #5867: that miss recorded the sub
///    with its structure name but no member facts — precisely the
///    "forward-declared" shape (`SubFacts::is_forward_declared`) that makes a
///    relaying `let` lower to a `RealizationDecl` instead of a value cell,
///    silently.
/// 3. **The registry consulted must be UNFILTERED by `EntityKind`.** This
///    reads the tier env's sub-target view, never its ctor view:
///    that view is `EntityKind::Structure`-filtered on purpose, because it drives
///    constructor lowering where occurrences are correctly excluded. Sub
///    targets may be occurrences — `sub o = STLOutput(…)` is a shipped shape —
///    and a Structure-filtered registry leaves exactly that case broken
///    (MEASURED, task #5867).
pub(crate) fn resolve_sub_target_template<'a, 'e: 'a>(
    templates: &'a [TopologyTemplate],
    prelude: &PreludeRegistries<'_, 'e>,
    name: &str,
) -> Option<&'a TopologyTemplate> {
    find_template(templates, name).or_else(|| {
        // Property 1, forward-reference half: a name the module declares is
        // the module's, whether or not it has been compiled yet.
        if prelude.local_entity_names.contains(name) {
            None
        } else {
            prelude.tier_env.sub_target_view().get(name).copied()
        }
    })
}
