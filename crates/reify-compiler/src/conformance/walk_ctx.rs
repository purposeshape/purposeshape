//! A conformance walk's state, plus the severity knob and diagnostic builder its emit sites share.

use std::collections::HashMap;

use reify_core::{Diagnostic, Severity, SourceSpan};

use crate::types::{CompiledTrait, TopologyTemplate};

/// Severity of struct-constructor field-conformance diagnostics: **`Error`**.
///
/// Task 5302 (α) generalized the 4584 struct-ctor conformance chokepoint from
/// its original 4-family allowlist (`List<TraitObject>` / `StructureRef` /
/// `Vector` / `Selector`) to ALL concrete field types; task 5303 (ε) added the
/// two structural codes. Both landed at `Severity::Warning` behind this const —
/// a landing convenience under PRD decision D4, so a large diagnostic surface
/// could reach the corpus before it could reject. **Task 5306 (δ) closed that
/// warn window.** A non-conforming ctor argument is now an Error, so
/// `reify check` exits 1 on it (`crates/reify-cli/src/main.rs`,
/// `.any(|d| d.severity == Severity::Error)`).
///
/// The surface still reads its severity from HERE (threaded through
/// `WalkCtx.severity`) rather than hard-coding `Severity::Error` at each emit
/// site, because that is what made δ a one-const flip and what keeps every
/// knob-governed site provably uniform. **There is no config flag and no
/// environment variable behind this const, and none may be added**: a
/// per-invocation severity would make `reify check`'s exit code depend on
/// something other than the source, which is the failure mode the whole staged
/// promotion existed to avoid.
///
/// **Two emit sites are deliberately outside this knob** and did NOT move with
/// δ, because they were already Error: (1) the fn-call conformance entry
/// (`check_fn_arg_conformance`) hard-codes `Severity::Error` (out of scope; see
/// the `WalkCtx.severity` field doc); (2) the geometry-trait leaf (`Bounded` /
/// `Connected` / `Convex`, reached via `emit_geometry_unbounded` /
/// `emit_geometry_trait_violation`) hard-codes `Severity::Error` because those
/// codes (`GeometryUnbounded` and the geometry `TypeNotConformingToTrait`) belong
/// to the geometry-primitive-constructors PRD, not to this ctor-field knob (see
/// the `WalkCtx.severity` doc's carve-out note). Both carve-outs remain live: a
/// future re-scoping of this const must not silently absorb them.
///
/// **ε (task 5303) additionally reads this knob from outside `conformance/`.** The
/// two structural emit sites in the `StructureInstanceCtor` by-name binder
/// (`crates/reify-compiler/src/expr.rs`) — unknown named argument
/// (`DiagnosticCode::CtorUnknownField`) and over-arity positional argument
/// (`DiagnosticCode::CtorArity`) — build their diagnostics with
/// [`diag_at`]`(CTOR_FIELD_CONFORMANCE_SEVERITY, …)` rather than a literal
/// severity, which is why both this const and [`diag_at`] are `pub(crate)`. That
/// is what made δ a literal one-const flip; a duplicated `Severity::Warning`
/// literal in expr.rs would have silently survived it (the C2(iv)
/// severity-invariance failure mode). The same reasoning applies to any emit site
/// added in `conformance/` later: read the const, never a literal.
///
/// # Language contract and deferred variants
///
/// The user-facing statement of what this knob governs is
/// `docs/reify-language-spec.md` §4.9. Around it:
///
/// * **No eval-time check, by ruling.** The eval-time ctor inserts args
///   verbatim; this compile-time surface is the single enforcement point
///   (`docs/prds/struct-ctor-field-type-conformance.md` D7).
/// * **Empty-collection args are skipped, not rejected.** They compile with no
///   expected type; typed enforcement belongs to
///   `docs/prds/expected-type-pushdown-return-field.md` (stub).
/// * **Bare `TraitObject` fields are exempt** on the expression-position path.
///   The exemption, its scope and its revisit condition live at
///   `check_expr_struct_ctor_args` in `compile_builder/entities_phase.rs` (PRD D6).
/// * **Construction-site gaps this knob does not yet reach** are listed under
///   spec §4.9 "Known limitations", each with its owner.
pub(crate) const CTOR_FIELD_CONFORMANCE_SEVERITY: Severity = Severity::Error;

/// Build a `Diagnostic` at an explicit `severity`.
///
/// The `Diagnostic` builder exposes `error`/`warning`/`info` constructors but no
/// severity-parameterized one; the ctor-conformance walker needs the severity to
/// be read from `WalkCtx.severity` at every emit site so the single knob above
/// governs the whole surface. `Diagnostic.severity` is a public field, so this
/// sets it directly after building — keeping the change confined to this crate
/// (no reify-core change, per task 5302).
///
/// `pub(crate)` since task 5303 (ε): the two structural ctor emit sites in
/// `crates/reify-compiler/src/expr.rs` need the same severity-parameterized
/// builder so they read [`CTOR_FIELD_CONFORMANCE_SEVERITY`] instead of
/// hard-coding a severity.
pub(crate) fn diag_at(severity: Severity, message: impl Into<String>) -> Diagnostic {
    let mut d = Diagnostic::error(message);
    d.severity = severity;
    d
}

/// The three immutable lookup tables every ctor/fn conformance entry point needs,
/// bundled into one borrow-struct.
///
/// `templates`, `traits` and `enum_defs` were threaded as three separate
/// trailing arguments through six functions in `conformance/` plus two phase
/// functions in `entities_phase.rs`, which is what forced the
/// `#[allow(clippy::too_many_arguments)]` suppressions on
/// `check_trait_arg_conformance`, `check_fn_arg_conformance` and
/// `check_expr_fn_calls`. [`WalkCtx`] already aggregated exactly this trio, so
/// the tuple was being unbundled at the entry points only to be re-bundled one
/// frame later.
///
/// Adding a fourth table is now a one-line change here rather than a ninth
/// parameter and a fourth suppression — which matters because the field types
/// `conformance_accepts` leaves unexamined (spec §4.9 Known limitation #7958)
/// may each need their own lookup.
///
/// `Copy` because it is three shared references; callers pass it by value and
/// [`WalkCtx`] stores it by value, so no reborrow ceremony is needed at the
/// recursive call sites.
#[derive(Clone, Copy)]
pub(crate) struct ConformanceRegistries<'a> {
    /// Structure templates visible at the call site, keyed by name.
    pub templates: &'a HashMap<String, &'a TopologyTemplate>,
    /// Compiled traits visible at the call site, keyed by name.
    pub traits: &'a HashMap<String, &'a CompiledTrait>,
    /// Declared enums visible at the call site, read by `conformance_accepts`'s enum arm.
    pub enum_defs: &'a [reify_ir::EnumDef],
}

/// Context bundle threaded through the four recursive walker helpers.
///
/// Collects the five fields that were previously repeated as trailing arguments
/// in every recursive call to `walk_param_against_arg`, `walk_param_against_arg_type`,
/// `emit_leaf_conformance_for_arg_type`, and `check_leaf_trait_conformance`.  Bundling
/// them reduces each helper from 7 arguments to 2-3, and means adding a new wrapper
/// kind (e.g. `Tuple<T,U>`) only requires a one-line match arm rather than a full
/// 7-arg call duplication.
///
/// Recursive calls simply pass `ctx` — Rust auto-reborrows `&mut` correctly.
pub(super) struct WalkCtx<'a> {
    pub(super) arg_name: &'a str,
    pub(super) span: SourceSpan,
    /// The immutable lookup tables (templates / traits / enums) this walk reads.
    pub(super) registries: ConformanceRegistries<'a>,
    pub(super) diagnostics: &'a mut Vec<Diagnostic>,
    /// Severity at which conformance diagnostics emitted through this walk are
    /// built (task 5302). The two ctor-conformance entries
    /// (`check_trait_arg_conformance`, `check_param_default_conformance`) set
    /// this to [`CTOR_FIELD_CONFORMANCE_SEVERITY`] (Warning at α, `Error` since
    /// δ / task #5306); the fn-call
    /// entry (`check_fn_arg_conformance`) sets it to `Severity::Error` so the
    /// out-of-scope fn-call trait-conformance semantics stay hard errors. Every
    /// *field-conformance* emit site (leaf-trait, StructureRef, Vector, selector,
    /// wrapper-shape, and the general concrete-leaf `ArgTypeMismatch`) builds its
    /// `Diagnostic` via [`diag_at`]`(ctx.severity, …)`, so severity is read from
    /// exactly one place per walk (C2(iv) severity-invariance), which is what let
    /// δ (task #5306) promote the whole family by flipping only the const.
    ///
    /// **Carve-out — geometry-trait conformance stays always-Error.** The
    /// `Bounded` / `Connected` / `Convex` geometry-trait leaf (reached inside
    /// `check_leaf_trait_conformance` via `emit_geometry_unbounded` /
    /// `emit_geometry_trait_violation`) intentionally does NOT read
    /// `ctx.severity` — those two helpers hard-code `Severity::Error`. Their codes
    /// (`GeometryUnbounded` and the geometry `TypeNotConformingToTrait`) belong to
    /// the geometry-primitive-constructors PRD, not to this knob's ctor-field
    /// surface, and are therefore excluded from α's Warning downgrade set
    /// (Vector / Selector / StructureRef / wrapped-trait / wrapper-shape /
    /// general-leaf). Consequence: the δ one-const flip will NOT promote the
    /// geometry-trait ctor diagnostics; a δ author who wants them under the knob
    /// must route those two emit sites through `ctx.severity` explicitly (and
    /// update the `emit_geometry_*_helper_produces_error_*` unit tests +
    /// `geometry_traits_inference_tests`, which currently pin Error).
    pub(super) severity: Severity,
}
