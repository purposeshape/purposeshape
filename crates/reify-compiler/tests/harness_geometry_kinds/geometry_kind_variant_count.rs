//! Regression-lock for Task 5754 (units-length κ): every `GeometryOp` kind family
//! must expose a `VARIANT_COUNT` associated const that is accessible to crate-external
//! consumers, mirroring the `ModifyKind::VARIANT_COUNT` precedent locked by
//! its sibling module `harness_geometry_kinds/modify_kind_public_api.rs`.
//!
//! This test compiles as a separate crate — it is a module of the `harness_geometry_kinds`
//! integration-test binary (C1 layout contract,
//! docs/contributor/harness-layout-contract.md) — exercising the public API surface exactly as
//! a downstream crate would.  A unit test inside `types.rs` would pass even if a
//! `VARIANT_COUNT` were narrowed to `pub(crate)` by accident; placing it here pins the
//! *external* visibility contract itself, whether or not a crate-external consumer reads a
//! given family's const today.
//!
//! **Deliberately NOT pinned here: the numeric census.**  A family's variant count is
//! locked only where a mismatch means something real (a hand-written table has fallen
//! out of step with its enum):
//!   * `reify-compiler/src/geometry_modify.rs` — `CASES.len() == ModifyKind::VARIANT_COUNT`
//!   * `harness_geometry_solver/geometry_traits_sweep_inference_tests.rs` — `ALL_SWEEP_KINDS`
//!     is typed `[SweepKind; SweepKind::VARIANT_COUNT]`
//!
//! Code that needs every variant of a kind enum iterates it through
//! `strum::IntoEnumIterator` (`SweepKind::iter()`, …) instead of keeping a copy of the
//! enum that a count would have to guard.
//!
//! Hard-coding the values here would cause a spurious test failure whenever a new variant
//! is legitimately added, without adding contract coverage not already present.  Do not
//! "helpfully" add numeric assertions to this file.

use reify_compiler::{
    BooleanOp, CurveKind, PatternKind, PrimitiveKind, ProfileKind, SurfaceKind, SweepKind,
    TransformKind,
};

// Compile-time visibility checks: `VARIANT_COUNT` must be reachable from an external
// crate for every kind family.  These fail to compile — not merely to assert — if a
// const is removed or narrowed below `pub`.
const _: usize = PrimitiveKind::VARIANT_COUNT;
const _: usize = BooleanOp::VARIANT_COUNT;
const _: usize = TransformKind::VARIANT_COUNT;
const _: usize = PatternKind::VARIANT_COUNT;
const _: usize = SweepKind::VARIANT_COUNT;
const _: usize = CurveKind::VARIANT_COUNT;
const _: usize = ProfileKind::VARIANT_COUNT;
const _: usize = SurfaceKind::VARIANT_COUNT;

#[test]
#[allow(clippy::assertions_on_constants)]
fn variant_counts_are_publicly_accessible() {
    // Read each constant to exercise the public API at runtime.  We assert only that
    // each is non-zero (sanity), not the exact value — see the module header for why
    // this file asserts no numeric census.
    assert!(PrimitiveKind::VARIANT_COUNT > 0);
    assert!(BooleanOp::VARIANT_COUNT > 0);
    assert!(TransformKind::VARIANT_COUNT > 0);
    assert!(PatternKind::VARIANT_COUNT > 0);
    assert!(SweepKind::VARIANT_COUNT > 0);
    assert!(CurveKind::VARIANT_COUNT > 0);
    assert!(ProfileKind::VARIANT_COUNT > 0);
    assert!(SurfaceKind::VARIANT_COUNT > 0);
}
