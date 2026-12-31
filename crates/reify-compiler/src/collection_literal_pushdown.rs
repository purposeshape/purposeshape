//! Expected-type pushdown into collection literals: the engagement classifiers
//! and the empty-literal call-argument push-down.

use reify_core::Type;
use reify_core::overload::type_carries_type_param;

// ── task-4701: Expected-type pushdown α — engagement classifier (PRD §6) ─────
//
// Design note: three separate classifiers (`list_engagement`, `set_engagement`,
// `map_engagement`) are kept flat rather than collapsed into a single generic
// helper.  `map_engagement` returns `Engagement<(&Type, &Type)>` while the other
// two return `Engagement<&Type>`, so a single generic closure-based combinator
// would need an extra type parameter for a 3-line saving.  The flat explicit
// structure is self-documenting and easy to audit; β/δ can add parallel
// classifiers at the call-argument level the same way without shared generic
// machinery.

/// 3-state engagement classifier for expected-type pushdown (PRD §6, task #4701).
///
/// Each collection-literal compilation arm classifies the `expected_type` slot
/// into one of three states before deciding how to compile:
///
/// - `NotEngaged`: no expected type provided (`None`) — preserve the existing
///   default behaviour byte-for-byte (warn + `dimensionless_scalar` / `String`).
/// - `KindMismatch`: expected type provided but its collection kind does not match
///   the literal kind.  β/δ will attach a `CollectionLiteralKindMismatch` diagnostic
///   here; in α both `KindMismatch` and `NotEngaged` route to the same preserved
///   default so production (always `None`) is byte-for-byte unchanged.
/// - `Resolve(S)`: expected type provided and its kind matches — `S` carries the
///   resolved element/key/value slot(s). The arm compiles children with
///   `compile_expr_guarded_with_expected(child, Some(elem))` and, for an empty
///   literal, uses the expected element type as the result type with no warning.
#[derive(Debug, PartialEq)]
pub(crate) enum Engagement<S> {
    /// No expected type supplied — use the existing default behaviour.
    NotEngaged,
    /// Expected type supplied but kind does not match the literal (e.g. `Type::Int`
    /// for a `ListLiteral`). β/δ will attach a diagnostic; α treats as default.
    KindMismatch,
    /// Expected type supplied and kind matches; `S` holds the resolved slot(s).
    Resolve(S),
}

/// Classify `expected` against a `ListLiteral` context.
///
/// - `None` → `NotEngaged`
/// - `Some(Type::List(elem))` → `Resolve(&*elem)`
/// - `Some(_)` (non-List) → `KindMismatch`
pub(crate) fn list_engagement(expected: Option<&Type>) -> Engagement<&Type> {
    match expected {
        None => Engagement::NotEngaged,
        Some(Type::List(elem)) => Engagement::Resolve(elem.as_ref()),
        Some(_) => Engagement::KindMismatch,
    }
}

/// Classify `expected` against a `SetLiteral` context.
///
/// - `None` → `NotEngaged`
/// - `Some(Type::Set(elem))` → `Resolve(&*elem)`
/// - `Some(_)` (non-Set) → `KindMismatch`
pub(crate) fn set_engagement(expected: Option<&Type>) -> Engagement<&Type> {
    match expected {
        None => Engagement::NotEngaged,
        Some(Type::Set(elem)) => Engagement::Resolve(elem.as_ref()),
        Some(_) => Engagement::KindMismatch,
    }
}

/// Classify `expected` against a `MapLiteral` context.
///
/// - `None` → `NotEngaged`
/// - `Some(Type::Map(k, v))` → `Resolve((&*k, &*v))`
/// - `Some(_)` (non-Map) → `KindMismatch`
pub(crate) fn map_engagement(expected: Option<&Type>) -> Engagement<(&Type, &Type)> {
    match expected {
        None => Engagement::NotEngaged,
        Some(Type::Map(k, v)) => Engagement::Resolve((k.as_ref(), v.as_ref())),
        Some(_) => Engagement::KindMismatch,
    }
}

// ── end task-4701 engagement classifier ──────────────────────────────────────

// ── task-4703 δ: push-down helpers (PRD §6/§7) ───────────────────────────────

/// Returns `true` when `arg` is an empty `ListLiteral`, `SetLiteral`, or
/// `MapLiteral` (no elements/entries). Used by the FunctionCall arm push-down
/// pre-scan (zero-regression short-circuit).
pub(crate) fn is_empty_coll_literal(arg: &reify_ast::Expr) -> bool {
    match &arg.kind {
        reify_ast::ExprKind::ListLiteral(v) => v.is_empty(),
        reify_ast::ExprKind::SetLiteral(v) => v.is_empty(),
        reify_ast::ExprKind::MapLiteral(v) => v.is_empty(),
        _ => false,
    }
}

/// 3-state return value for [`push_down_expected_for_empty_coll`].
///
/// Encodes the three distinct outcomes of matching an empty-collection-literal
/// argument against its substituted parameter type, so the call site branches on
/// a single value instead of re-matching `(arg_kind, param_type_subst)` twice.
pub(crate) enum PushDownResult {
    /// The collection kind matches and all element/key/value types are concrete
    /// (no unbound `TypeParam` after substitution).  Push `param_type_subst` as
    /// the `expected_type` for the empty literal (α Resolve arm).
    Concrete(Type),
    /// The collection kind matches but an element/key/value slot still carries an
    /// unbound `TypeParam`.  The call site should emit
    /// `DiagnosticCode::TypeUndetermined` and poison the call.
    UnboundParam {
        /// "list" / "set" / "map"
        kind_name: &'static str,
        /// Human-readable type-parameter display (e.g. `"T"` or `"(K, V)"`).
        display: String,
    },
    /// The arg kind and the param type are incompatible (e.g. `ListLiteral` vs
    /// `Map<K,V>`) — compile with `expected_type = None` (existing default path).
    NoMatch,
}

/// Classify an empty collection-literal argument against its substituted
/// parameter type, returning a [`PushDownResult`].
///
/// `arg_kind` is the AST kind of the empty literal; `param_type_subst` is the
/// selected candidate's parameter type after substituting non-empty-arg bindings.
pub(crate) fn push_down_expected_for_empty_coll(
    arg_kind: &reify_ast::ExprKind,
    param_type_subst: &Type,
) -> PushDownResult {
    match (arg_kind, param_type_subst) {
        (reify_ast::ExprKind::ListLiteral(_), Type::List(elem)) => {
            if type_carries_type_param(elem) {
                PushDownResult::UnboundParam {
                    kind_name: "list",
                    display: format!("{elem}"),
                }
            } else {
                PushDownResult::Concrete(param_type_subst.clone())
            }
        }
        (reify_ast::ExprKind::SetLiteral(_), Type::Set(elem)) => {
            if type_carries_type_param(elem) {
                PushDownResult::UnboundParam {
                    kind_name: "set",
                    display: format!("{elem}"),
                }
            } else {
                PushDownResult::Concrete(param_type_subst.clone())
            }
        }
        (reify_ast::ExprKind::MapLiteral(_), Type::Map(k, v)) => {
            if type_carries_type_param(k) || type_carries_type_param(v) {
                let (k, v) = Type::pair_names(k, v);
                PushDownResult::UnboundParam {
                    kind_name: "map",
                    display: format!("({k}, {v})"),
                }
            } else {
                PushDownResult::Concrete(param_type_subst.clone())
            }
        }
        _ => PushDownResult::NoMatch,
    }
}

// ── end task-4703 δ push-down helpers ────────────────────────────────────────

#[cfg(test)]
mod tests;
