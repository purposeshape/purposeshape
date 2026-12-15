//! Names the expression compiler reserves for special dispatch: the determinacy
//! predicates, the fallback combinators, the collection-aggregation and
//! structural-query members, and the wildcard structure kind.

/// The four **determinacy predicate** intrinsics — the single source of truth
/// for the `determinacy_kind` dispatch in the `NoUserFunctions` ladder of
/// expr.rs's FunctionCall arm.
///
/// Unlike every other ladder family, this vocabulary has no `*_signatures.rs`
/// module and no `*_result_type` resolver: the names are transformed into
/// `DeterminacyPredicateKind` nodes inline. Promoting the list to a slice
/// (task #5371) is what lets `unresolved_function::is_known_builtin` see the
/// family at all, so a call to `determined(x)` is not reported as an
/// unresolved function.
///
/// **Maintenance contract**: adding a name here REQUIRES a parallel arm in that
/// `determinacy_kind` dispatch AND a new `DeterminacyPredicateKind`
/// variant. The dispatch *reads* this slice as its membership gate, so a name
/// cannot enter the vocabulary without appearing here. The reverse direction
/// is covered by exhaustiveness, not a test: an entry here with no `match` arm
/// falls to `_ => None` and the predicate silently becomes an ordinary
/// function call — so treat a new entry as incomplete until its arm exists.
///
/// Case-sensitive: Reify function names are snake_case.
pub(crate) const DETERMINACY_PREDICATE_NAMES: &[&str] = &[
    "determined",
    "undetermined",
    "constrained",
    "partially_determined",
];

/// The Option/Map recovery combinators whose `dflt` argument type must unify
/// with the subject's element type (contract C-3,
/// PRD docs/prds/v0_6/result-and-fallback.md).
///
/// `is_fallback_combinator` uses this slice as its single source of truth;
/// the `DiagnosticCode::FallbackType` doc comment in `reify-core/src/diagnostics.rs`
/// references this list rather than re-enumerating members, so adding or
/// removing a combinator name requires only editing this constant.
///
/// `or_else`, `is_some`, and `is_none` are **not** in this set — they carry
/// no default-vs-element contract.
const FALLBACK_COMBINATORS: &[&str] = &["unwrap_or", "or_default", "fallback", "get_or"];

/// Returns `true` for the Option/Map recovery combinators whose default
/// argument type must unify with the subject's element type (contract C-3,
/// PRD docs/prds/v0_6/result-and-fallback.md).
///
/// These names emit `DiagnosticCode::FallbackType` (E_FALLBACK_TYPE) instead
/// of `FnTypeArgConflict` when a type-arg conflict is detected in the generic
/// call resolver.  `or_else` / `is_some` / `is_none` are excluded: they have
/// no default-vs-element contract.
///
/// **Name-shadowing note:** the dispatch is on the raw call-site name string.
/// A user-defined generic function that happens to share one of these names
/// (e.g. `pub fn unwrap_or<T>(…)`) would also receive `E_FALLBACK_TYPE` on a
/// type-arg conflict, even though it has no stdlib default-vs-element contract.
/// This is accepted: these are stdlib-reserved prelude names (see language
/// spec §8.12 reserved builtins), so shadowing is unlikely in practice.
pub(crate) fn is_fallback_combinator(name: &str) -> bool {
    FALLBACK_COMBINATORS.contains(&name)
}

/// Aggregation operations available on collection subs.
///
/// When accessed through `self.<sub>.<member>`, these emit a "drop self." recommendation
/// rather than the indexed-access recommendation used for regular struct members.
/// Also used by the general method-call path to infer result types for collection methods.
pub(crate) const COLLECTION_AGGREGATION_MEMBERS: &[&str] = &["count", "sum", "keys", "values"];

/// Structural-query accessor names on `self` in entity scope.
///
/// When a structure body accesses `self.<name>` where `<name>` is in this list
/// and no user-declared param/let/sub with that name exists, the compiler emits a
/// `CompiledExprKind::MethodCall` node with result type
/// `Type::List(Box::new(Type::StructureRef(WILDCARD_STRUCTURE_KIND)))`.
///
/// Semantics:
/// - `self.children` — direct sub-entity instances (one level deep).
/// - `self.members`  — all members (params + sub-entities) at this level.
/// - `self.descendants` — all sub-entity instances transitively.
///
/// User-declared params/lets/subs shadow these names because the dispatch is
/// placed in the `None` arm of `scope.resolve(member)`, i.e. only when no
/// user-definition matches.
///
/// Runtime enumeration (actually populating the list) is deferred to the β/γ
/// tasks; this α task provides compiler-typing only.
pub(crate) const STRUCTURAL_QUERY_ACCESSORS: &[&str] =
    &crate::source_unit_tables::StructuralQuery::NAMES;

/// Entity-kind name that acts as the purpose-subject wildcard.
///
/// A purpose declared as `purpose check(subject : Structure)` binds to *any*
/// structure entity at activation time — there is no static template to validate
/// member accesses against.  The compiler uses this constant to detect that case
/// and skip member validation.
///
/// If a sibling wildcard kind is ever added (e.g., `"Occurrence"` gains first-class
/// wildcard status), add it here alongside this constant rather than embedding
/// another bare string literal at the call site.
///
/// `pub(crate)` so `member_path::resolve_hop` — the single member-shape
/// authority (task 5424) — applies the same wildcard skip rather than
/// re-embedding the bare `"Structure"` literal.
pub(crate) const WILDCARD_STRUCTURE_KIND: &str = "Structure";

#[cfg(test)]
mod tests;
