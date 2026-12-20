//! A `ContainmentQuery` double that answers every containment query with one pre-programmed
//! verdict.

use reify_expr::ContainmentQuery;
use reify_ir::Value;

/// A [`ContainmentQuery`] that answers every query with a pre-programmed
/// `Option<bool>`, ignoring the region and point it is handed.
///
/// Requires the `containment-doubles` feature (which is what supplies
/// `reify-expr`; `eval-helpers` includes it).
///
/// The trivial stub for tests that do not exercise real `restrict`/`sample`
/// containment resolution but must still supply the capability: constructing
/// it needs no `Engine` and no geometry kernel.
///
/// One parameterized double rather than a family of zero-field ones (a struct
/// per answer): the answers a `ContainmentQuery` can give are exactly the three
/// inhabitants of `result`, so a test needing a different answer sets the field
/// instead of adding another struct here.
///
/// Choose `result` by the semantics [`ContainmentQuery`] documents for its
/// return value — the three are NOT interchangeable, even where two of them
/// produce the same observable `Value`:
/// - `Some(true)` — the point is inside the region.
/// - `Some(false)` — the point is strictly outside.
/// - `None` — containment is *indeterminate* (non-geometry region, malformed
///   point, kernel error). This yields `Value::Undef`, the same value
///   `Some(false)` yields, but for a different reason — so a test that means
///   "outside" must say `Some(false)`, not `None`.
///
/// `crates/reify-expr/tests/field_op_dispatch_tests.rs` imports this double
/// directly (task #6322, follow-up to #6216) rather than hand-rolling its
/// own copy — see the `reify-expr` entry in this crate's Cargo.toml for the
/// measured reason the `containment-doubles`/`eval-helpers` split exists.
pub struct MockContainmentQuery {
    /// The answer returned for every `(region, point)` pair.
    pub result: Option<bool>,
}

impl ContainmentQuery for MockContainmentQuery {
    fn contains(&self, _region: &Value, _point: &Value) -> Option<bool> {
        self.result
    }
}

// No unit test pins `MockContainmentQuery` here: one could only restate its
// own one-line body (`self.result`), and sampled argument pairs cannot
// establish the "for every (region, point)" claim anyway. The double is
// already load-bearing in the consuming tests, which fail loudly on any
// behaviour change — reify-eval's
// `cell_eval_ctx_containment_resolves_via_wired_query` only reaches
// `Value::Real(42.0)` because its `result: Some(true)` instance answers
// inside, and the determinacy assertions in the same module fail if a
// `result: None` instance ever starts resolving. Those tests also perform
// the `&dyn ContainmentQuery` coercion, so it needs no separate guard here
// either.
