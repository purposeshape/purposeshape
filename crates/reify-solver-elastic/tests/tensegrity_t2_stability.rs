//! Integration golden for Tensegrity T2 — self-stress & prestress-stability
//! analysis kernel (null-space + tangent-stiffness).
//!
//! PRD reference: `docs/prds/v0_6/tensegrity-structures.md` §5 / Tier-2 leaf T2.
//!
//! # The user-observable signal
//!
//! Given a realised geometry, a member topology, and per-member force densities,
//! [`analyze_prestress_stability`] reports the classical self-stress / mechanism /
//! stability verdict (PRD §5's five fields). This test drives it through its
//! public crate-root surface on two opposite references:
//!
//!   * **Case 1 — canonical triplex.** The published twisted T-prism with the
//!     closed-form force densities is the textbook *super-stable* tensegrity: one
//!     self-stress state, one internal mechanism, Maxwell number `−6`, prestress-
//!     stable and super-stable.
//!   * **Case 2 — floppy planar square.** Four coplanar nodes joined by four edge
//!     cables (all `q = 1`) carry no self-stress (two perpendicular tensions
//!     cannot self-balance), so the framework is *not* prestress-stable and has at
//!     least one residual internal mechanism — the `s == 0` failure signal.
//!
//! # Fixtures
//!
//! The triplex prism geometry is the shared
//! `reify_test_support::tensegrity_fixtures` canonical prism; its member list and
//! closed-form force densities are `common`'s. The open square is this file's own.

use reify_solver_elastic::{StabilityResult, analyze_prestress_stability};
use reify_test_support::tensegrity_fixtures::{CANONICAL_TRIPLEX_BOTTOM_Z, triplex_node_coords};

mod common;
use common::{analytic_combined_q, triplex_topology};

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// A planar open square: 4 coplanar nodes of the unit square (z = 0).
fn open_square() -> Vec<[f64; 3]> {
    vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ]
}

/// The four edge members of the open square, in ring order.
fn square_members() -> Vec<(usize, usize)> {
    vec![(0, 1), (1, 2), (2, 3), (3, 0)]
}

// ---------------------------------------------------------------------------
// Case 1 — canonical triplex: the PRD §5 super-stable golden
// ---------------------------------------------------------------------------

#[test]
fn canonical_triplex_is_super_stable() {
    let prism = triplex_node_coords(CANONICAL_TRIPLEX_BOTTOM_Z);
    let (members, _) = triplex_topology();
    // At σ = 0 these densities make D rank-deficient by exactly 4 (eigenvalues
    // 0,0,0,0,6,6): the super-stable spectrum.
    let result = analyze_prestress_stability(&prism, &members, &analytic_combined_q(0.0))
        .expect("the canonical triplex + closed-form q is a well-formed analysis input");

    // The full five-field PRD §5 verdict, pinned exactly: one self-stress state,
    // one internal mechanism, Maxwell number m − d·N = 12 − 18 = −6, prestress-
    // stable, and super-stable (D PSD with rank N−d−1 = 2).
    assert_eq!(
        result,
        StabilityResult {
            self_stress_states: 1,
            mechanisms: 1,
            maxwell: -6,
            stable: true,
            super_stable: true,
        },
    );
}

// ---------------------------------------------------------------------------
// Case 2 — floppy planar square: the s == 0 not-stable signal
// ---------------------------------------------------------------------------

#[test]
fn floppy_planar_square_is_not_stable() {
    let q = vec![1.0_f64; 4];
    let result = analyze_prestress_stability(&open_square(), &square_members(), &q)
        .expect("the open square + unit cable q is a well-formed analysis input");

    // Four independent edge directions ⇒ rank(A) = 4 = m ⇒ no self-stress.
    assert_eq!(
        result.self_stress_states, 0,
        "a planar edge-cabled square carries no self-stress",
    );
    // nullity(Aᵀ) = 8 minus the 6 rigid-body modes ⇒ residual internal
    // mechanisms remain (2 for the square); at least one is the floppy signal.
    assert!(
        result.mechanisms >= 1,
        "the floppy square retains at least one internal mechanism, got {}",
        result.mechanisms,
    );
    // No self-stress ⇒ nothing to prestress-stabilise ⇒ not stable, and the
    // rank(D) ≠ N−d−1 condition fails ⇒ not super-stable.
    assert!(!result.stable, "no self-stress ⇒ not prestress-stable");
    assert!(!result.super_stable, "no self-stress ⇒ not super-stable");
}
