//! v0.2 persistent-naming-v2 attribute-based selector resolver.
//!
//! Resolves a selector query against a `TopologyAttributeTable`, returning
//! the unique matching handle or a diagnostic when the match is not exactly
//! one candidate.
//!
//! ## PRD references
//!
//! See `docs/prds/v0_2/persistent-naming-v2.md`:
//!
//! - **Queries are role/index.** A query names a `(role, local_index)` pair,
//!   optionally filtered by `feature_id`. String names select nothing on
//!   their own: the only strings the resolver's callers accept are the five
//!   role keywords of [`role_keyword`], which translate to a role/index pair
//!   before a query is built.
//!
//! - **Line 68 — imported-geometry fallback.** Native (constructed) geometry
//!   carries `TopologyAttribute` entries seeded by the per-op populators
//!   (`seed_primitive_attributes`, `populate_extrude_attributes`, etc.).
//!   Imported geometry (STEP/STL/...) skips that path, so its result handles
//!   are absent from the table. The resolver detects this by checking that
//!   NONE of the supplied candidates carry an entry; that absence is the
//!   imported-geometry signal and the resolver returns
//!   [`AttributeResolution::FallbackToComputed`] without emitting any
//!   diagnostic. Upstream callers route through computed selectors
//!   (`faces_by_normal`, `edges_by_length`, ...) on this signal.
//!
//! ## Purity
//!
//! The resolver is pure Rust: it does NOT take a `&mut dyn GeometryKernel`.
//! Callers pre-extract candidates via `kernel.extract_faces(...)` /
//! `kernel.extract_edges(...)` and pass a slice, which keeps the resolver
//! testable without an OCCT build.

use std::collections::HashSet;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};
use reify_ir::{
    CapKind, FeatureId, GeometryHandleId, KernelHandle, KernelId, Role, TopologyAttribute,
    TopologyAttributeTable,
};

/// Query used to pick a unique sub-shape out of a candidate slice.
///
/// A query is a role/index pair plus an optional feature filter:
/// - `role_and_index` — match against `(TopologyAttribute::role,
///   TopologyAttribute::local_index)`.
/// - `feature_id` — when `Some`, additionally constrains the match: a
///   candidate is considered only if its `TopologyAttribute::feature_id`
///   equals the query value.
///
/// ## Contract
///
/// `role_and_index` MUST be `Some`. A query with `feature_id=Some` but
/// `role_and_index = None` is contractually invalid.
///
/// `feature_id` is a **filter**, not a constraint: it narrows the role/index
/// match, but by itself it does not supply a query. The resolver
/// intentionally routes feature_id-only queries through the no-positional
/// branch (see [`resolve_unique_by_attribute`]), returning
/// [`AttributeResolution::Unresolved`] with a `TopologyAttributeStale`
/// "matched 0 sub-shapes" diagnostic. Callers that hit this in the wild have
/// a construction bug; the diagnostic shape is intentional and documented here
/// so it is not mistaken for a topology-change miss.
///
/// The regression test
/// `tests::feature_id_only_query_is_treated_as_all_none_positional_miss` pins
/// this contract as a behavior guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeQuery {
    pub role_and_index: Option<(Role, u32)>,
    pub feature_id: Option<FeatureId>,
}

/// Four-arm resolution outcome.
///
/// PRD line 68 mandates that "no construction history" (imported geometry)
/// is reported separately from "match failed", so callers can route through
/// computed selectors on the former and emit a diagnostic on the latter.
/// Folding both into `Option::None` would force every caller to re-derive
/// the difference.
///
/// PRD line 64 (modification-history postfix) further mandates that a
/// multi-match where ALL matched candidates share the parent-key
/// (`feature_id, role, local_index`) is reported as the SET of
/// split children rather than folded into a generic Unresolved miss — so
/// callers can surface the ambiguity for user disambiguation rather than
/// silently rebinding to one arbitrary child. Hence the
/// `AmbiguousAfterSplit` variant is distinct from `Unresolved`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeResolution {
    /// Exactly one candidate matched the query.
    Resolved(GeometryHandleId),
    /// None of the supplied candidates carry an attribute entry — the
    /// imported-geometry signal. Callers route through computed selectors.
    FallbackToComputed,
    /// At least one candidate has an entry, but the query produced zero or
    /// multiple matches with mixed parent-keys (genuine ambiguity, not a
    /// split). A `TopologyAttributeStale` diagnostic has been pushed to
    /// the supplied `diagnostics` vec.
    Unresolved,
    /// All matched candidates share the same parent-key
    /// (`feature_id, role, local_index`) and only differ in
    /// `mod_history` — the v0.2 split-children signature. Children list
    /// is in records-encounter order (which matches per-parent
    /// `split_index` ordering written by the propagator). Per PRD line 64,
    /// callers surface this for user disambiguation rather than silently
    /// rebinding. A `TopologyAttributeAmbiguousAfterSplit` diagnostic has
    /// been pushed to the supplied `diagnostics` vec.
    AmbiguousAfterSplit { children: Vec<GeometryHandleId> },
}

/// Resolve a `query` against a slice of candidate handles, consulting the
/// attribute `table` and emitting at most one diagnostic into `diagnostics`.
///
/// # Matching
///
/// A candidate matches when its attribute carries the query's
/// `(role, local_index)` and, if `query.feature_id` is `Some`, that feature.
/// A unique match is [`AttributeResolution::Resolved`]. Several matches that
/// share one parent and differ only in `mod_history` are
/// [`AttributeResolution::AmbiguousAfterSplit`]; any other count is
/// [`AttributeResolution::Unresolved`] with one `TopologyAttributeStale`
/// warning.
///
/// # Imported-geometry fallback (PRD line 68)
///
/// When NONE of `candidates` carry a `TopologyAttributeTable` entry the
/// resolver returns [`AttributeResolution::FallbackToComputed`] with no
/// diagnostic. That outcome is the imported-geometry signal; upstream
/// callers route through computed selectors on it.
///
/// # Source span
///
/// `selector_span` is the source text of the selector call, when the caller
/// has one. Each warning the resolver emits carries a "selector call" label
/// at that span when it is `Some`, and no label when it is `None` (a Named
/// selector leaf resolved after evaluation has no span to point at).
pub fn resolve_unique_by_attribute(
    table: &TopologyAttributeTable,
    candidates: &[GeometryHandleId],
    query: &AttributeQuery,
    selector_span: Option<SourceSpan>,
    scope_kernel: KernelId,
    diagnostics: &mut Vec<Diagnostic>,
) -> AttributeResolution {
    // (step-16a) Empty candidate slice: nothing to look up — by definition
    // no candidate carries an entry, so route through computed selectors.
    // This is the same outcome as the fallback pre-pass below, but the
    // explicit early-return skips the lookup loop entirely.
    if candidates.is_empty() {
        return AttributeResolution::FallbackToComputed;
    }

    // Imported-geometry fallback pre-pass (step-8). Per PRD line 68: if
    // NONE of the supplied candidates carry an attribute entry, the result
    // handles came from an op that didn't seed/propagate (the imported-
    // geometry case once import ops exist). Route through computed
    // selectors. A plain linear scan short-circuits on the first hit;
    // deduplication is unnecessary here because `table.lookup` is
    // idempotent — re-querying the table for the same id returns the same
    // answer, so duplicate candidate ids cannot change the outcome. The
    // dedup discipline is enforced where it matters, inside
    // `count_unique_matches` (which counts matches, not just any-match).
    // Scoped to `scope_kernel` (#4351 step-6): a candidate id is only ever
    // meaningful within the kernel scope that produced it, so cross-kernel
    // builds must look it up under that same scope.
    if !candidates.iter().any(|&id| {
        table
            .lookup(KernelHandle {
                kernel: scope_kernel,
                id,
            })
            .is_some()
    }) {
        return AttributeResolution::FallbackToComputed;
    }

    // (step-16b) No positional query: the resolver has no role/index
    // constraint to match against. This check inspects ONLY
    // `role_and_index`; `feature_id` is NOT consulted here. A query with
    // `feature_id=Some` but `role_and_index = None` is contract-illegal per
    // `AttributeQuery`'s docs and intentionally falls into this branch —
    // `feature_id` is a filter, not a constraint, and by itself it does not
    // supply a query. Treating the case as zero-match ensures the caller
    // surfaces the same diagnostic shape as a stale-attribute miss. Defends
    // against accidental "match-everything" semantics. Placed AFTER the
    // fallback pre-pass so imported-geometry routing still wins on
    // import-style candidate sets (consistent with the
    // FallbackToComputed-takes-priority decision in the resolver contract).
    let Some((role, idx)) = query.role_and_index else {
        emit_attribute_stale_diagnostic(selector_span, 0, diagnostics);
        return AttributeResolution::Unresolved;
    };

    // `query.feature_id`, when Some, additionally constrains the match: a
    // candidate is considered only if its `TopologyAttribute::feature_id`
    // equals the query value. The imported-geometry fallback pre-pass above
    // is intentionally unaffected — it counts candidates with ANY entry, so
    // a feature_id filter never spuriously flips a native-geometry
    // resolution attempt into the FallbackToComputed arm.
    let feature_id_filter = |attr: &TopologyAttribute| -> bool {
        match query.feature_id.as_ref() {
            None => true,
            Some(fid) => attr.feature_id == *fid,
        }
    };

    // role + local_index match. A single `collect_matches` call feeds both
    // the unique-match short-circuit and the multi-match clustering path.
    let matches = collect_matches(table, candidates, scope_kernel, |attr| {
        attr.role == role && attr.local_index == idx && feature_id_filter(attr)
    });
    let n = matches.len();
    if n == 1 {
        return AttributeResolution::Resolved(matches[0].0);
    }
    // Multi-match: try the parent-key clustering check (task #2653). If all
    // matched candidates share one parent and differ only in `mod_history`,
    // this is a split — surface the SET of children via AmbiguousAfterSplit
    // instead of Unresolved. Otherwise fall through to the Unresolved arm
    // with the generic count-aware diagnostic.
    if n > 1
        && let Some(resolution) = try_cluster_after_split(&matches, selector_span, diagnostics)
    {
        return resolution;
    }
    // Stale-attribute diagnostic emission (step-10/step-12). At least one
    // candidate carries an entry (the fallback pre-pass already eliminated
    // the imported-geometry case) but the query matched zero candidates, or
    // several that are not one parent's split children.
    emit_attribute_stale_diagnostic(selector_span, n, diagnostics);
    AttributeResolution::Unresolved
}

/// Push a `TopologyAttributeStale` Warning describing a `matched n
/// sub-shapes` outcome onto `diagnostics`.
///
/// Shared by the zero-match (step-10) and multi-match (step-12) emission
/// sites so the message form stays consistent. When `selector_span` is
/// `Some`, the primary label is attached there with the canonical
/// "selector call" text; when it is `None` the warning carries no label.
/// A secondary "feature originally produced here" label is intentionally omitted —
/// `TopologyAttribute` does not currently carry a `source_span`, so there
/// is no canonical originating-feature span to point at.
fn emit_attribute_stale_diagnostic(
    selector_span: Option<SourceSpan>,
    n: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let diag = Diagnostic::warning(format!(
        "topology-attribute selector matched {n} sub-shapes \
         (expected exactly 1; topology may have changed)"
    ))
    .with_code(DiagnosticCode::TopologyAttributeStale);
    diagnostics.push(label_selector_call(diag, selector_span));
}

/// Attach the canonical "selector call" label at `selector_span` when the
/// caller has a span; leave `diag` unlabelled otherwise.
fn label_selector_call(diag: Diagnostic, selector_span: Option<SourceSpan>) -> Diagnostic {
    match selector_span {
        Some(span) => diag.with_label(DiagnosticLabel::new(span, "selector call")),
        None => diag,
    }
}

/// Walk `candidates`, looking up each id in `table` and applying `predicate`
/// to the attribute. Returns the de-duplicated Vec of all matching
/// `(handle, attribute)` pairs in candidate-encounter order.
///
/// Implements a zero/one/many counting discipline: callers branch on
/// `matches.len()` (`0` / `1` / `>1`) to decide whether to resolve, fall
/// through, or emit a diagnostic. The returned slice also feeds
/// [`try_cluster_after_split`] without re-querying the table: each match
/// already carries a borrow of the matching attribute, so the cluster
/// predicate runs directly over the borrowed attrs rather than re-doing
/// `table.lookup` per matched id.
///
/// Deduplicates candidate ids via a HashSet so a misbehaving extractor
/// that returned the same handle multiple times does not inflate the
/// match count and spuriously trigger an ambiguity diagnostic.
fn collect_matches<'t, F>(
    table: &'t TopologyAttributeTable,
    candidates: &[GeometryHandleId],
    scope_kernel: KernelId,
    predicate: F,
) -> Vec<(GeometryHandleId, &'t TopologyAttribute)>
where
    F: Fn(&TopologyAttribute) -> bool,
{
    let mut seen: HashSet<GeometryHandleId> = HashSet::with_capacity(candidates.len());
    let mut out: Vec<(GeometryHandleId, &TopologyAttribute)> = Vec::new();
    for &id in candidates {
        if !seen.insert(id) {
            continue;
        }
        // Scoped to `scope_kernel` (#4351 step-6) — a candidate id is only
        // ever meaningful within the kernel scope that produced it.
        if let Some(attr) = table.lookup(KernelHandle {
            kernel: scope_kernel,
            id,
        }) && predicate(attr)
        {
            out.push((id, attr));
        }
    }
    out
}

/// If every attribute behind `matches` agrees on its parent-key fields
/// (`feature_id, role, local_index`), emit a `split children`
/// diagnostic and return `Some(AmbiguousAfterSplit { children })`.
/// Otherwise return `None` so the caller falls through to the generic
/// Unresolved arm with the existing "matched N sub-shapes" diagnostic.
///
/// Operates directly on the `(handle, attr)` pairs returned by
/// [`collect_matches`] — both the parent-key windows check and the
/// children-list construction use the borrowed attrs, so no
/// `table.lookup` is re-issued per matched id. Consequently this function
/// takes no `scope_kernel` parameter of its own (#4351 step-6): it never
/// looks the table up directly, so it has nothing to scope — the pairs it
/// receives were already resolved against the caller's scope.
///
/// Failure modes that yield `None` (caller proceeds to Unresolved):
///   - `matches.len() < 2` — no cluster to detect; a single-element
///     match is handled upstream by the unique-match short-circuit and
///     a zero-element match would be caught by the zero-match emission.
///   - Any pair of matched attributes disagrees on any parent-key field
///     (`feature_id`, `role`, or `local_index`). This is the
///     genuine-ambiguity path: e.g. two distinct features (`Boss` and
///     `Slot`) both carrying `(Side, 0)`, or two roles colliding on
///     `local_index` after a populator reassignment.
///     Distinct from a post-split cluster where every matched candidate
///     shares one parent and only `mod_history` differs.
///   - Any consecutive pair of matched attributes shares the same `mod_history`
///     (detected via `windows(2).all(distinct)`). The propagator records
///     children in ascending `split_index` order, so a consecutive equal pair
///     means a duplicate `split_index` — a populator bug. This catches both
///     fully-uniform clusters (`[A, A, A]`) and partially-duplicate ones
///     (`[A, A, B]`) where some elements are still indistinguishable to the
///     future task-10 `split_by(...)` selector. Routed to `Unresolved` via the
///     canonical "matched N sub-shapes" diagnostic so the populator bug surfaces
///     to the user, instead of producing a children list with ambiguous elements.
///
/// Children list inside the returned variant is the `matches` ids in
/// candidate-encounter order — which matches per-parent record-stream
/// position (i.e. ascending `split_index`), per the propagator's
/// iteration order documented in `count_children_per_parent`.
fn try_cluster_after_split(
    matches: &[(GeometryHandleId, &TopologyAttribute)],
    selector_span: Option<SourceSpan>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<AttributeResolution> {
    if matches.len() < 2 {
        return None;
    }
    if !matches.windows(2).all(|w| w[0].1.same_parent_as(w[1].1)) {
        return None;
    }
    // Require ALL consecutive pairs to have distinct mod_history. The propagator
    // records children in ascending split_index order, so a consecutive equal
    // pair means a duplicate split_index — a populator bug, not a genuine
    // post-split cluster. Using all(distinct) catches both fully-uniform
    // clusters (e.g. [A, A, A]) and partially-duplicate ones (e.g. [A, A, B])
    // where some elements remain indistinguishable to the future task-10
    // split_by(...) selector; fall through to Unresolved in those cases.
    if !matches
        .windows(2)
        .all(|w| w[0].1.mod_history != w[1].1.mod_history)
    {
        return None;
    }
    emit_split_children_diagnostic(selector_span, matches.len(), diagnostics);
    Some(AttributeResolution::AmbiguousAfterSplit {
        children: matches.iter().map(|(id, _)| *id).collect(),
    })
}

/// Push a `TopologyAttributeAmbiguousAfterSplit` Warning describing a
/// `matched n split children of the same parent` outcome onto `diagnostics`.
///
/// Sibling of [`emit_attribute_stale_diagnostic`], which emits
/// `TopologyAttributeStale` for the genuine-ambiguity / populator-bug path.
/// This function uses the typed `TopologyAttributeAmbiguousAfterSplit` code
/// so downstream consumers (LSP/MCP) can distinguish the two outcomes
/// without substring-parsing the message. The human-readable message wording
/// is preserved for user-visible output:
///   - "matched N sub-shapes" → genuine ambiguity (Unresolved,
///     `TopologyAttributeStale`).
///   - "matched N split children of the same parent" → split cluster
///     (`AmbiguousAfterSplit`, `TopologyAttributeAmbiguousAfterSplit`; user
///     can disambiguate via split_by(...) once vocabulary v2 lands per task 10).
fn emit_split_children_diagnostic(
    selector_span: Option<SourceSpan>,
    n: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let diag = Diagnostic::warning(format!(
        "topology-attribute selector matched {n} split children of the same parent \
         (disambiguate via split_by(...) selector once vocabulary v2 lands)"
    ))
    .with_code(DiagnosticCode::TopologyAttributeAmbiguousAfterSplit);
    diagnostics.push(label_selector_call(diag, selector_span));
}

/// The role keywords, each with the `(Role, local_index)` pair it translates
/// to. This table is their single home: [`role_keyword`] looks a label up
/// here, and [`role_keyword_list`] names its keys in the warning a
/// non-keyword Named leaf pushes. A new keyword is one new row.
///
/// They are read by `@face`/`@edge` and by Named face selector leaves
/// (`face(b, "top")`). They name the face roles the primitive, extrude and
/// revolve seeders record (`seed_primitive_attributes`), so a face is
/// selected by its construction role without any source annotation.
///
/// **`"side"` note:** `Role::Side` with `local_index = 0` is the entry
/// seeded for the single lateral face of a Cylinder. For primitives with
/// multiple side faces (future Boolean / Loft results) this row selects
/// index 0 only; if the resolver finds multiple `Role::Side` entries it will
/// return `AmbiguousAfterSplit` or `Unresolved` with a warning — the same
/// graceful-degradation path as all other non-unique outcomes.
const ROLE_KEYWORDS: &[(&str, (Role, u32))] = &[
    ("top", (Role::Cap(CapKind::Top), 0)),
    ("bottom", (Role::Cap(CapKind::Bottom), 0)),
    ("start", (Role::Cap(CapKind::Start), 0)),
    ("end", (Role::Cap(CapKind::End), 0)),
    ("side", (Role::Side, 0)),
];

/// Translate a role keyword into the `(Role, local_index)` pair of an
/// [`AttributeQuery`], by its row in [`ROLE_KEYWORDS`].
///
/// Any other string returns `None`: it is not a role keyword, and string
/// names select no region on their own.
pub(crate) fn role_keyword(label: &str) -> Option<(Role, u32)> {
    ROLE_KEYWORDS
        .iter()
        .find(|(keyword, _)| *keyword == label)
        .map(|&(_, role_and_index)| role_and_index)
}

/// The role keywords of [`ROLE_KEYWORDS`], comma-separated in table order,
/// for a diagnostic that tells the user which labels are role keywords.
pub(crate) fn role_keyword_list() -> String {
    ROLE_KEYWORDS
        .iter()
        .map(|(keyword, _)| *keyword)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::Severity;
    use reify_ir::{CapKind, FeatureId, ModEntry};

    fn span() -> Option<SourceSpan> {
        Some(SourceSpan::empty(0))
    }

    fn feat() -> FeatureId {
        FeatureId::realization("Feature", 0)
    }

    /// Build a `TopologyAttribute` with the provided fields, defaulting the
    /// rest. Keeps test setup terse.
    fn attr(role: Role, local_index: u32) -> TopologyAttribute {
        TopologyAttribute {
            feature_id: feat(),
            role,
            local_index,
            mod_history: Vec::new(),
        }
    }

    /// Variant of [`attr`] that takes an explicit `feature_id`. Used by
    /// step-13's feature_id-constraint test.
    fn attr_for(feature_id: FeatureId, role: Role, local_index: u32) -> TopologyAttribute {
        TopologyAttribute {
            feature_id,
            role,
            local_index,
            mod_history: Vec::new(),
        }
    }

    fn h(n: u64) -> GeometryHandleId {
        GeometryHandleId(n)
    }

    /// step-3 — role+local_index uniquely identifies the sub-shape; returns
    /// Resolved with no diagnostics.
    #[test]
    fn resolve_unique_by_attribute_role_and_index_match_returns_resolved() {
        let mut table = TopologyAttributeTable::default();
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(20) }, attr(Role::Cap(CapKind::Top), 0));
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(21) }, attr(Role::Side, 0));
        let candidates = [h(20), h(21)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Cap(CapKind::Top), 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(result, AttributeResolution::Resolved(h(20)));
        assert!(
            diagnostics.is_empty(),
            "no diagnostics expected on a unique role/idx match"
        );
    }

    /// Multi-match with MIXED parent-keys → Unresolved + count-aware
    /// diagnostic (genuine ambiguity, not a split).
    ///
    /// Multi-match where the matched candidates disagree on a parent-key
    /// field must route to `AttributeResolution::Unresolved` with the
    /// canonical "matched N sub-shapes" diagnostic — NOT the "split children"
    /// sub-form, which is reserved for parent-key-clustered matches per task
    /// #2653.
    ///
    /// Parameterized over the parent-key axes on which two candidates can
    /// both match one role/idx query. A role/idx query only matches
    /// candidates that agree on `role` and `local_index`, so those two axes
    /// never reach the cluster check; the parent-key comparison it uses,
    /// `TopologyAttribute::same_parent_as`, is pinned on every axis by
    /// reify-ir's geometry/naming tests.
    /// Pins PRD line 64 and the disambiguation between genuine ambiguity
    /// (`Unresolved`) and split detection (`AmbiguousAfterSplit`).
    #[test]
    fn unresolved_with_diagnostic_when_multi_match() {
        struct Case {
            axis: &'static str,
            attr_a: TopologyAttribute,
            attr_b: TopologyAttribute,
            query: AttributeQuery,
        }

        let cases = [
            // (1) feature_id axis: both match role/idx query; parent-keys
            //     disagree on feature_id → cluster check fails → Unresolved.
            Case {
                axis: "feature_id",
                attr_a: attr_for(FeatureId::realization("Boss", 0), Role::Side, 0),
                attr_b: attr_for(FeatureId::realization("Slot", 0), Role::Side, 0),
                query: AttributeQuery {
                    role_and_index: Some((Role::Side, 0)),
                    feature_id: None,
                },
            },
        ];

        for case in cases {
            let mut table = TopologyAttributeTable::default();
            table.record(KernelHandle { kernel: KernelId::Occt, id: h(60) }, case.attr_a);
            table.record(KernelHandle { kernel: KernelId::Occt, id: h(61) }, case.attr_b);
            let candidates = [h(60), h(61)];
            let mut diagnostics = Vec::new();
            let result = resolve_unique_by_attribute(
                &table,
                &candidates,
                &case.query,
                span(),
                KernelId::Occt,
                &mut diagnostics,
            );
            assert_eq!(
                result,
                AttributeResolution::Unresolved,
                "[{}] mixed parent-keys must resolve to Unresolved",
                case.axis
            );
            assert_eq!(
                diagnostics.len(),
                1,
                "[{}] expected exactly one diagnostic",
                case.axis
            );
            let diag = &diagnostics[0];
            assert_eq!(
                diag.code,
                Some(DiagnosticCode::TopologyAttributeStale),
                "[{}] expected TopologyAttributeStale diagnostic code",
                case.axis
            );
            assert!(
                diag.message.contains("matched 2 sub-shapes"),
                "[{}] message should contain 'matched 2 sub-shapes', got: {}",
                case.axis,
                diag.message
            );
            assert!(
                !diag.message.contains("split children"),
                "[{}] mixed-parent multi-match must NOT use the split-children sub-form, got: {}",
                case.axis,
                diag.message
            );
        }
    }

    /// Role/idx multi-match where ALL matched candidates share the same
    /// parent-key routes to AmbiguousAfterSplit.
    ///
    /// Two candidates h(60), h(61) carry identical
    /// `(feature_id, role, local_index)` but distinct
    /// `mod_history` (the split-children signature: same parent, different
    /// `ModEntry`s). The role/idx query matches both. Per PRD line 64, the
    /// resolver surfaces the SET of children (rather than silently
    /// rebinding) via `AmbiguousAfterSplit`, with a
    /// `TopologyAttributeAmbiguousAfterSplit` diagnostic.
    #[test]
    fn resolve_returns_ambiguous_after_split_when_role_idx_match_clusters_on_parent_key() {
        let mut table = TopologyAttributeTable::default();
        // Both entries share the parent-key (feat(), Side, 0, None) and
        // differ only in mod_history — the post-split signature.
        let mut a = attr(Role::Side, 0);
        a.mod_history = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index: 0,
        }];
        let mut b = attr(Role::Side, 0);
        b.mod_history = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index: 1,
        }];
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(60) }, a);
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(61) }, b);
        let candidates = [h(60), h(61)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result,
            AttributeResolution::AmbiguousAfterSplit {
                children: vec![h(60), h(61)],
            },
            "matched cluster shares parent-key → AmbiguousAfterSplit with both children in encounter order"
        );
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(
            diag.code,
            Some(DiagnosticCode::TopologyAttributeAmbiguousAfterSplit)
        );
    }

    /// Zero-match unresolved diagnostic emission.
    ///
    /// At least one candidate has an attribute entry (so we are NOT in the
    /// imported-geometry fallback case), but the query asks for a role/idx
    /// that no candidate matches. The resolver returns Unresolved and emits
    /// exactly one TopologyAttributeStale Warning with a primary label at
    /// `selector_span` reading "selector call" and a message containing
    /// "matched 0 sub-shapes".
    #[test]
    fn unresolved_with_diagnostic_when_zero_match_but_entries_exist() {
        let mut table = TopologyAttributeTable::default();
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(50) }, attr(Role::Side, 0));
        let candidates = [h(50)];
        let selector_span = SourceSpan::new(10, 20);
        let query = AttributeQuery {
            role_and_index: Some((Role::Cap(CapKind::Top), 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result = resolve_unique_by_attribute(
            &table,
            &candidates,
            &query,
            Some(selector_span),
            KernelId::Occt,
            &mut diagnostics,
        );
        assert_eq!(result, AttributeResolution::Unresolved);
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.severity, Severity::Warning);
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.message.contains("matched 0 sub-shapes"),
            "message should contain 'matched 0 sub-shapes', got: {}",
            diag.message
        );
        // Primary label at selector_span with the canonical "selector call"
        // text.
        assert!(!diag.labels.is_empty(), "expected at least one label");
        let primary = &diag.labels[0];
        assert_eq!(primary.span, selector_span);
        assert_eq!(primary.message, "selector call");
    }

    /// step-7 — imported-geometry fallback (PRD line 68).
    ///
    /// Sub-case (a): the table is fully empty. Any non-empty query returns
    /// `FallbackToComputed` (no candidate carries an entry).
    ///
    /// Sub-case (b): the table HAS entries but for handles NOT in
    /// `candidates`. Still `FallbackToComputed` because none of the SUPPLIED
    /// candidates carry an entry; entries for unrelated handles are
    /// irrelevant.
    #[test]
    fn fallback_to_computed_when_no_candidate_has_attribute_entry() {
        // (a) Empty table.
        let table = TopologyAttributeTable::default();
        let candidates = [h(40), h(41)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(result, AttributeResolution::FallbackToComputed);
        assert!(
            diagnostics.is_empty(),
            "fallback emits no diagnostic — it is an expected path for imported geometry"
        );

        // (b) Table populated for OTHER handles.
        let mut table_b = TopologyAttributeTable::default();
        table_b.record(KernelHandle { kernel: KernelId::Occt, id: h(99) }, attr(Role::Side, 0));
        // Candidates 40/41 still have no entries.
        let mut diagnostics = Vec::new();
        let result_b =
            resolve_unique_by_attribute(&table_b, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(result_b, AttributeResolution::FallbackToComputed);
        assert!(diagnostics.is_empty());
    }

    /// `feature_id` constrains the role/idx match.
    ///
    /// Two candidates share `(role, local_index) = (Role::Side, 0)` but
    /// originate from different features ("Boss" vs "Slot"). With no
    /// feature_id constraint the role/idx branch would multi-match and
    /// emit Unresolved; constraining by feature_id picks the unique
    /// candidate from the named feature.
    ///
    /// Sub-cases:
    /// - feature_id=Some("Slot") → Resolved(handle 71)
    /// - feature_id=Some("Boss") → Resolved(handle 70)
    /// - feature_id=Some("Other") → Unresolved with zero-match diagnostic
    ///   (entries exist on both candidates but neither matches "Other"
    ///   — distinguishes from FallbackToComputed which fires only when
    ///   NO candidate carries an entry).
    #[test]
    fn feature_id_constraint_filters_candidates() {
        let boss = FeatureId::realization("Boss", 0);
        let slot = FeatureId::realization("Slot", 0);
        let other = FeatureId::realization("Other", 0);
        let mut table = TopologyAttributeTable::default();
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(70) }, attr_for(boss.clone(), Role::Side, 0));
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(71) }, attr_for(slot.clone(), Role::Side, 0));
        let candidates = [h(70), h(71)];

        // (a) feature_id=Slot → handle 71.
        let query_slot = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: Some(slot.clone()),
        };
        let mut diagnostics = Vec::new();
        let result_slot =
            resolve_unique_by_attribute(&table, &candidates, &query_slot, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result_slot,
            AttributeResolution::Resolved(h(71)),
            "feature_id=Slot should pick handle 71"
        );
        assert!(diagnostics.is_empty());

        // (b) feature_id=Boss → handle 70.
        let query_boss = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: Some(boss.clone()),
        };
        let mut diagnostics = Vec::new();
        let result_boss =
            resolve_unique_by_attribute(&table, &candidates, &query_boss, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result_boss,
            AttributeResolution::Resolved(h(70)),
            "feature_id=Boss should pick handle 70"
        );
        assert!(diagnostics.is_empty());

        // (c) feature_id=Other → Unresolved with zero-match diagnostic.
        // Entries exist on candidates (so we are NOT in the
        // imported-geometry FallbackToComputed arm), but no candidate
        // matches feature_id="Other".
        let query_other = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: Some(other),
        };
        let mut diagnostics = Vec::new();
        let result_other = resolve_unique_by_attribute(
            &table,
            &candidates,
            &query_other,
            span(),
            KernelId::Occt,
            &mut diagnostics,
        );
        assert_eq!(result_other, AttributeResolution::Unresolved);
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.message.contains("matched 0 sub-shapes"),
            "message should contain 'matched 0 sub-shapes', got: {}",
            diag.message
        );
    }

    /// step-15 — defensive edge cases.
    ///
    /// (a) Empty candidate slice + populated table → FallbackToComputed.
    ///     No supplied candidate carries an entry by definition; the
    ///     resolver routes through computed selectors.
    ///
    /// (b) All-None query on populated candidates → Unresolved with the
    ///     zero-match diagnostic. A query with no constraints matches
    ///     nothing by definition; this defends against accidental
    ///     "match-everything" semantics.
    ///
    /// (c) Duplicate candidate ids → Resolved. The resolver must
    ///     deduplicate before counting matches so a misbehaving extractor
    ///     that returned the same handle three times still yields
    ///     `Resolved(handle)`, via the defense-in-depth `HashSet::insert`
    ///     discipline.
    #[test]
    fn edge_cases() {
        // (a) Empty candidate slice + populated table.
        let mut table_a = TopologyAttributeTable::default();
        table_a.record(KernelHandle { kernel: KernelId::Occt, id: h(80) }, attr(Role::Side, 0));
        let candidates_a: [GeometryHandleId; 0] = [];
        let query_a = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result_a = resolve_unique_by_attribute(
            &table_a,
            &candidates_a,
            &query_a,
            span(),
            KernelId::Occt,
            &mut diagnostics,
        );
        assert_eq!(
            result_a,
            AttributeResolution::FallbackToComputed,
            "empty candidates → FallbackToComputed"
        );
        assert!(diagnostics.is_empty());

        // (b) All-None query on populated candidates.
        let mut table_b = TopologyAttributeTable::default();
        table_b.record(KernelHandle { kernel: KernelId::Occt, id: h(81) }, attr(Role::Side, 0));
        let candidates_b = [h(81)];
        let query_b = AttributeQuery {
            role_and_index: None,
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result_b = resolve_unique_by_attribute(
            &table_b,
            &candidates_b,
            &query_b,
            span(),
            KernelId::Occt,
            &mut diagnostics,
        );
        assert_eq!(
            result_b,
            AttributeResolution::Unresolved,
            "all-None query → Unresolved (no constraint matches nothing)"
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].code,
            Some(DiagnosticCode::TopologyAttributeStale)
        );
        assert!(
            diagnostics[0].message.contains("matched 0 sub-shapes"),
            "message should contain 'matched 0 sub-shapes', got: {}",
            diagnostics[0].message
        );

        // (c) Duplicate candidate ids → Resolved (dedup before counting).
        let mut table_c = TopologyAttributeTable::default();
        table_c.record(KernelHandle { kernel: KernelId::Occt, id: h(80) }, attr(Role::Side, 0));
        // h(80) repeated three times.
        let candidates_c = [h(80), h(80), h(80)];
        let query_c = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result_c = resolve_unique_by_attribute(
            &table_c,
            &candidates_c,
            &query_c,
            span(),
            KernelId::Occt,
            &mut diagnostics,
        );
        assert_eq!(
            result_c,
            AttributeResolution::Resolved(h(80)),
            "duplicate candidates → resolver dedups, single match"
        );
        assert!(diagnostics.is_empty());
    }

    /// Coverage-parity mirror of the analogous v0.1 tag-based-resolver
    /// interleaved-duplicates regression test (deleted alongside the v0.1
    /// resolver): dedup must apply to the full candidate set, not only
    /// matching ids. Interleaves a matching id with a non-matching id (both
    /// duplicated) so a dedup guard that only tracked ids reaching the match
    /// branch would still leave the earlier case (c) above passing (every
    /// occurrence there matches), while this shape would resurface a
    /// spurious multi-match. Pins the user-observable outcome of
    /// `collect_matches`'s unconditional `seen.insert` regardless of match
    /// order.
    #[test]
    fn resolve_unique_by_attribute_interleaved_matching_and_nonmatching_duplicates() {
        let id_match = h(90);
        let id_nomatch = h(91);
        let mut table = TopologyAttributeTable::default();
        table.record(KernelHandle { kernel: KernelId::Occt, id: id_match }, attr(Role::Side, 0));
        table.record(KernelHandle { kernel: KernelId::Occt, id: id_nomatch }, attr(Role::Side, 1));
        let candidates = [id_match, id_nomatch, id_nomatch, id_match];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result,
            AttributeResolution::Resolved(id_match),
            "duplicate candidate ids must not inflate the match count regardless of tag-match order"
        );
        assert!(
            diagnostics.is_empty(),
            "no spurious TopologyAttributeStale when matching and non-matching duplicates are interleaved; got: {:?}",
            diagnostics
        );
    }

    /// Regression pin for the feature_id-only contract (plan #2704).
    ///
    /// A query with `feature_id=Some` but `role_and_index = None` is
    /// contractually invalid per [`AttributeQuery`]'s docs. The resolver
    /// intentionally routes such queries through the all-None positional
    /// branch, returning `Unresolved` with a `TopologyAttributeStale`
    /// "matched 0 sub-shapes" diagnostic — the same outcome as an all-None
    /// query.
    ///
    /// This is a **behavior pin**, not a doc-string assertion: it locks the
    /// documented contract so a future maintainer cannot silently change the
    /// all-None positional check to also consult `feature_id` and divert
    /// feature_id-only queries to the FallbackToComputed arm (which would
    /// misclassify a caller bug as an imported-geometry signal).
    #[test]
    fn feature_id_only_query_is_treated_as_all_none_positional_miss() {
        // Populate the table with two entries so we are NOT in the
        // imported-geometry FallbackToComputed arm.
        // h(90) is attributed to the default feature (feat()).
        // h(91) is attributed to a different feature — confirming that
        // feature_id is NOT consulted by the all-None positional pre-pass
        // even when some candidates would match the filter.
        let other_feature = FeatureId::realization("OtherFeature", 0);
        let mut table = TopologyAttributeTable::default();
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(90) }, attr(Role::Side, 0));
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(91) }, attr_for(other_feature, Role::Side, 1));
        let candidates = [h(90), h(91)];

        // feature_id=Some, but role_and_index is None.
        // This is a contract-illegal query per AttributeQuery's docs.
        let query = AttributeQuery {
            role_and_index: None,
            feature_id: Some(feat()),
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);

        // The all-None positional check fires regardless of feature_id, so
        // the resolver returns Unresolved with the standard zero-match
        // diagnostic. feature_id alone does not supply a query.
        assert_eq!(
            result,
            AttributeResolution::Unresolved,
            "feature_id-only query must be routed through the all-None positional branch"
        );
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.message.contains("matched 0 sub-shapes"),
            "message should contain 'matched 0 sub-shapes', got: {}",
            diag.message
        );
    }

    /// Pins the populator-bug case where `try_cluster_after_split` would be
    /// too permissive: matching on the parent-key alone is insufficient to
    /// justify routing to `AmbiguousAfterSplit`. If all matched attributes
    /// ALSO share the same `mod_history` (no `split_index` distinguishes
    /// them), the cluster is genuinely indistinguishable and can only arise
    /// from a populator bug. The resolver must fall through to `Unresolved`
    /// with the canonical "matched N sub-shapes" diagnostic rather than
    /// producing an unselectable `AmbiguousAfterSplit { children }` whose
    /// elements the future task-10 `split_by(...)` selector could never
    /// disambiguate.
    ///
    /// Contrast with
    /// `resolve_returns_ambiguous_after_split_when_role_idx_match_clusters_on_parent_key`
    /// (positive case): DISTINCT `split_index` values → `AmbiguousAfterSplit`.
    /// This test (negative case): IDENTICAL `mod_history` → `Unresolved`.
    #[test]
    fn resolve_keeps_unresolved_when_matches_share_parent_key_and_mod_history() {
        let mut table = TopologyAttributeTable::default();
        // Both entries share the parent-key (feat(), Side, 0, None) AND the
        // same mod_history — the populator-bug signature (no split_index
        // distinguishes them).
        let mut a = attr(Role::Side, 0);
        a.mod_history = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index: 0,
        }];
        let mut b = attr(Role::Side, 0);
        b.mod_history = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index: 0, // same as a — populator bug: identical split_index
        }];
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(60) }, a);
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(61) }, b);
        let candidates = [h(60), h(61)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result,
            AttributeResolution::Unresolved,
            "identical mod_history → Unresolved, not AmbiguousAfterSplit (populator-bug case)"
        );
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.message.contains("matched 2 sub-shapes"),
            "message should contain 'matched 2 sub-shapes' (canonical sub-form), got: {}",
            diag.message
        );
        assert!(
            !diag.message.contains("split children"),
            "populator-bug case must NOT use the split-children sub-form, got: {}",
            diag.message
        );
    }

    /// Populator-bug case where both attrs have the *default* empty `mod_history`
    /// (`Vec::new()`). Before this fix two such attrs would wrongly route to
    /// `AmbiguousAfterSplit`; this is the canonical regression since `attr()`
    /// already defaults to `mod_history: Vec::new()` with no explicit setup.
    ///
    /// Complements `resolve_keeps_unresolved_when_matches_share_parent_key_and_mod_history`
    /// (which uses a non-empty identical `mod_history`). Empty mod_history is the
    /// most common populator-bug form and was the original motivation for the fix.
    #[test]
    fn resolve_keeps_unresolved_when_matches_share_parent_key_and_empty_mod_history() {
        let mut table = TopologyAttributeTable::default();
        // Both attrs use the default empty mod_history — no split has been
        // recorded at all, yet the parent-key matches. Classic populator bug.
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(70) }, attr(Role::Side, 0));
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(71) }, attr(Role::Side, 0));
        let candidates = [h(70), h(71)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result,
            AttributeResolution::Unresolved,
            "empty mod_history → Unresolved, not AmbiguousAfterSplit (populator-bug case)"
        );
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.message.contains("matched 2 sub-shapes"),
            "message should contain 'matched 2 sub-shapes' (canonical sub-form), got: {}",
            diag.message
        );
        assert!(
            !diag.message.contains("split children"),
            "empty-mod_history case must NOT use the split-children sub-form, got: {}",
            diag.message
        );
    }

    /// Three-handle populator-bug case with empty `mod_history`. Confirms that
    /// the diagnostic count scales correctly ("matched 3 sub-shapes") and that
    /// the all(distinct) predicate continues to return None for any cluster size
    /// ≥ 2 where no split_index distinguishes the elements.
    #[test]
    fn resolve_keeps_unresolved_for_three_matches_with_empty_mod_history() {
        let mut table = TopologyAttributeTable::default();
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(80) }, attr(Role::Side, 0));
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(81) }, attr(Role::Side, 0));
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(82) }, attr(Role::Side, 0));
        let candidates = [h(80), h(81), h(82)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result,
            AttributeResolution::Unresolved,
            "three handles with empty mod_history → Unresolved (populator-bug case)"
        );
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.message.contains("matched 3 sub-shapes"),
            "message should contain 'matched 3 sub-shapes' (count scales with handle count), got: {}",
            diag.message
        );
        assert!(
            !diag.message.contains("split children"),
            "empty-mod_history case must NOT use the split-children sub-form, got: {}",
            diag.message
        );
    }

    /// Pins the `windows(2).all(distinct)` predicate in `try_cluster_after_split`
    /// for the **partially-duplicate** `[A, A, B]` mod_history cluster explicitly
    /// called out in the function docstring.
    ///
    /// `windows(2)` yields pairs `(A, A)` and `(A, B)`. The first pair has
    /// equal `mod_history` → `all(distinct)` returns `false` → the cluster is
    /// rejected → the resolver falls through to `Unresolved` with the canonical
    /// "matched N sub-shapes" diagnostic.
    ///
    /// A regression that weakened the predicate to a first/last-only comparison
    /// (`cluster[0].mod_history != cluster.last().mod_history`) would evaluate
    /// A vs B, find them distinct, and incorrectly return `AmbiguousAfterSplit`
    /// with the "split children" message — silently breaking this case while
    /// still passing the existing uniformly-identical-mod_history tests.
    ///
    /// Contrast with:
    /// - `resolve_returns_ambiguous_after_split_when_role_idx_match_clusters_on_parent_key`
    ///   (positive case): ALL `mod_history` values distinct → `AmbiguousAfterSplit`.
    /// - `resolve_keeps_unresolved_when_matches_share_parent_key_and_mod_history`
    ///   (negative case): ALL `mod_history` values identical → `Unresolved`.
    ///
    /// This test: PARTIALLY duplicate `[A, A, B]` → must also yield `Unresolved`.
    #[test]
    fn resolve_keeps_unresolved_when_partial_duplicate_mod_history() {
        let mut table = TopologyAttributeTable::default();
        // A = split_index 0, B = split_index 1; pattern is [A, A, B].
        // The (A, A) window has equal mod_history, so all(distinct) → false.
        let mod_entry_a = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index: 0,
        }];
        let mod_entry_b = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index: 1,
        }];
        let mut h60 = attr(Role::Side, 0);
        h60.mod_history = mod_entry_a.clone(); // A
        let mut h61 = attr(Role::Side, 0);
        h61.mod_history = mod_entry_a; // A (duplicate)
        let mut h62 = attr(Role::Side, 0);
        h62.mod_history = mod_entry_b; // B
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(60) }, h60);
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(61) }, h61);
        table.record(KernelHandle { kernel: KernelId::Occt, id: h(62) }, h62);
        let candidates = [h(60), h(61), h(62)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result =
            resolve_unique_by_attribute(&table, &candidates, &query, span(), KernelId::Occt, &mut diagnostics);
        assert_eq!(
            result,
            AttributeResolution::Unresolved,
            "partial-duplicate [A,A,B] mod_history → Unresolved, not AmbiguousAfterSplit"
        );
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.message.contains("matched 3 sub-shapes"),
            "message should contain 'matched 3 sub-shapes' (canonical sub-form), got: {}",
            diag.message
        );
        assert!(
            !diag.message.contains("split children"),
            "partial-duplicate case must NOT use the split-children sub-form, got: {}",
            diag.message
        );
    }

    /// Task 4351 step-5 — RED: `resolve_unique_by_attribute` has no
    /// `scope_kernel` parameter yet, so this 6-arg call (and therefore the
    /// whole crate's lib test target) fails to compile. GREEN (step-6) adds
    /// the parameter and threads it into the fallback pre-pass and
    /// `collect_matches`, replacing the interim `KernelId::Occt` scoping.
    ///
    /// Records an attribute under `KernelHandle{Manifold, h(1)}` and shows
    /// the resolver only finds it when queried with `scope_kernel =
    /// KernelId::Manifold`; querying the SAME candidate id with
    /// `scope_kernel = KernelId::Occt` must miss (`FallbackToComputed`) —
    /// there is no `{Occt, h(1)}` entry, only `{Manifold, h(1)}`. This is
    /// the resolution-scope half of the cross-kernel `GeometryHandleId`
    /// collision task 4351 fixes (the write half is pinned by
    /// `cross_kernel_attribute_collision_e2e.rs`).
    #[test]
    fn resolve_unique_by_attribute_scopes_lookups_by_kernel() {
        let mut table = TopologyAttributeTable::default();
        table.record(
            KernelHandle {
                kernel: KernelId::Manifold,
                id: h(1),
            },
            attr(Role::Side, 0),
        );
        let candidates = [h(1)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Side, 0)),
            feature_id: None,
        };

        let mut diagnostics = Vec::new();
        let result_manifold = resolve_unique_by_attribute(
            &table,
            &candidates,
            &query,
            span(),
            KernelId::Manifold,
            &mut diagnostics,
        );
        assert_eq!(
            result_manifold,
            AttributeResolution::Resolved(h(1)),
            "querying with scope_kernel = Manifold must resolve the entry \
             recorded under KernelHandle{{Manifold, h(1)}}"
        );
        assert!(
            diagnostics.is_empty(),
            "no diagnostics expected on a unique scoped match"
        );

        let mut diagnostics_occt = Vec::new();
        let result_occt = resolve_unique_by_attribute(
            &table,
            &candidates,
            &query,
            span(),
            KernelId::Occt,
            &mut diagnostics_occt,
        );
        assert_eq!(
            result_occt,
            AttributeResolution::FallbackToComputed,
            "querying the SAME candidate id with scope_kernel = Occt must \
             miss — there is no entry under KernelHandle{{Occt, h(1)}}, only \
             Manifold"
        );
    }

    /// The five role keywords map to their `(Role, local_index)` pair; every
    /// other string, including FEA-style names such as `"x_min"`, maps to
    /// `None`. This dictionary is read by both `@face`/`@edge` and Named
    /// selector leaves.
    #[test]
    fn role_keyword_maps_the_five_role_keywords_and_rejects_others() {
        let cases: &[(&str, Option<(Role, u32)>)] = &[
            ("top", Some((Role::Cap(CapKind::Top), 0))),
            ("bottom", Some((Role::Cap(CapKind::Bottom), 0))),
            ("start", Some((Role::Cap(CapKind::Start), 0))),
            ("end", Some((Role::Cap(CapKind::End), 0))),
            ("side", Some((Role::Side, 0))),
            ("nonexistent", None),
            ("x_min", None),
        ];
        for (label, expected) in cases {
            assert_eq!(
                role_keyword(label),
                *expected,
                "label {:?} should map to {:?}",
                label,
                expected
            );
        }
    }

    /// The keyword list a diagnostic shows names every label `role_keyword`
    /// accepts, each once, in table order.
    #[test]
    fn role_keyword_list_names_exactly_the_accepted_keywords() {
        let list = role_keyword_list();
        assert_eq!(list, "top, bottom, start, end, side");
        let keywords: Vec<&str> = list.split(", ").collect();
        let unique: HashSet<&str> = keywords.iter().copied().collect();
        assert_eq!(
            unique.len(),
            keywords.len(),
            "no keyword is listed twice: {list}"
        );
        for keyword in keywords {
            assert!(
                role_keyword(keyword).is_some(),
                "listed keyword {keyword:?} must be accepted by role_keyword"
            );
        }
    }

    /// A caller with no source span (a Named selector leaf) gets the same
    /// zero-match `TopologyAttributeStale` warning, but with no label: there
    /// is no source text to point at, and a fabricated span would point the
    /// LSP at the wrong text.
    #[test]
    fn unlocated_query_stale_diagnostic_carries_no_label() {
        let mut table = TopologyAttributeTable::default();
        table.record(
            KernelHandle {
                kernel: KernelId::Occt,
                id: h(50),
            },
            attr(Role::Side, 0),
        );
        let candidates = [h(50)];
        let query = AttributeQuery {
            role_and_index: Some((Role::Cap(CapKind::Top), 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result = resolve_unique_by_attribute(
            &table,
            &candidates,
            &query,
            None,
            KernelId::Occt,
            &mut diagnostics,
        );
        assert_eq!(result, AttributeResolution::Unresolved);
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.severity, Severity::Warning);
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert!(
            diag.labels.is_empty(),
            "an unlocated query must not attach a label; got {:?}",
            diag.labels
        );
    }

    /// A caller with a source span (`@face`/`@edge`) gets the canonical
    /// "selector call" label at that span on its stale warning.
    #[test]
    fn located_query_stale_diagnostic_labels_the_selector_call() {
        let mut table = TopologyAttributeTable::default();
        table.record(
            KernelHandle {
                kernel: KernelId::Occt,
                id: h(50),
            },
            attr(Role::Side, 0),
        );
        let candidates = [h(50)];
        let selector_span = SourceSpan::new(10, 20);
        let query = AttributeQuery {
            role_and_index: Some((Role::Cap(CapKind::Top), 0)),
            feature_id: None,
        };
        let mut diagnostics = Vec::new();
        let result = resolve_unique_by_attribute(
            &table,
            &candidates,
            &query,
            Some(selector_span),
            KernelId::Occt,
            &mut diagnostics,
        );
        assert_eq!(result, AttributeResolution::Unresolved);
        assert_eq!(diagnostics.len(), 1, "expected exactly one diagnostic");
        let diag = &diagnostics[0];
        assert_eq!(diag.code, Some(DiagnosticCode::TopologyAttributeStale));
        assert_eq!(diag.labels.len(), 1, "expected exactly one label");
        assert_eq!(diag.labels[0].span, selector_span);
        assert_eq!(diag.labels[0].message, "selector call");
    }
}
