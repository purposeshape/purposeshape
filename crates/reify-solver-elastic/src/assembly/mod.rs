//! Element-level stiffness assembly for the linear-elastostatic FEA solver.
//!
//! See PRD `docs/prds/v0_3/structural-analysis-fea.md` task #8. This module
//! ships the per-element stiffness assembly machinery — the dense
//! `K_e = ∫_Ω_e BᵀDB dV` integrand — for both P1 and P2 tetrahedra. Global
//! sparse-matrix assembly via faer-rs is PRD task #9's job and consumes
//! [`ElementStiffness`] row-major.
//!
//! Mixed-element (tet + shell) global assembly was added per PRD
//! `docs/prds/v0_4/structural-analysis-shells.md` task T11; the
//! `assemble_stiffness` entry point is now D-agnostic, deriving each
//! element's `dofs_per_node` from `k_e.n_dofs / connectivity.len()`.

pub mod bar;
pub mod global;
pub mod hex;
mod stiffness_matrix;
pub mod tet;
pub mod volume;
pub mod wedge;

pub use bar::{BarSection, element_stiffness_bar_p1};
pub use global::{
    AssemblyElement, OrphanDofsSummary, assemble_stiffness, detect_orphan_dofs, never_cancel,
};
pub use stiffness_matrix::ElementStiffness;
// Task 4986 (C-3): realized-VolumeMesh -> global stiffness dispatcher (Tet
// P1/P2, Hex, Wedge). See `volume` module docs.
pub use volume::assemble_volume_mesh_stiffness;
// Task 3778: foundation β — per-element field-aware entry points.
// All four `_with_field` entries are also re-exported from the crate
// root (`src/lib.rs`) alongside the legacy `element_stiffness_*`
// entries, so downstream consumers can reach them via either
// `reify_solver_elastic::element_stiffness_p1_with_field` or
// `reify_solver_elastic::assembly::element_stiffness_p1_with_field`.
pub use hex::element_stiffness_hex_p1_with_field;
pub use tet::{element_stiffness_p1_with_field, element_stiffness_p2_with_field};
pub use wedge::element_stiffness_wedge_p1_with_field;

// Test fixture helpers shared between in-crate unit tests and integration
// tests under `crates/reify-solver-elastic/tests/`. The module is
// `#[doc(hidden)] pub` (not `#[cfg(test)]`) so external integration tests
// can import a single source of truth for fixture geometry — preventing
// drift between the in-crate copy and inlined integration-test copies.
// Helpers that integration tests need are individually marked `pub`;
// the remaining `pub(crate)` helpers stay scope-bounded to the crate.
#[doc(hidden)]
pub mod test_support;

use crate::constitutive::IsotropicElastic;

/// Tetrahedral element interpolation order — P1 (linear, 4 nodes) or
/// P2 (quadratic, 10 nodes).
///
/// This is the **Rust-side** order enum local to `reify-solver-elastic`.
/// Bridging to the stdlib-side `ElementOrder` enum (in
/// `crates/reify-compiler/stdlib/solver_elastic.ri`) is PRD task #16's
/// job and lives in the engine-integration layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementOrder {
    /// 4-node linear (P1) tetrahedron; `n_dofs = 12`.
    P1,
    /// 10-node quadratic (P2) tetrahedron with edge-midpoint nodes;
    /// `n_dofs = 30`.
    P2,
}

/// Public dispatch entry point: compute the element-stiffness matrix
/// for a single tetrahedron of the given interpolation order.
///
/// Routes to [`tet::element_stiffness_p1`] for `ElementOrder::P1`
/// (requires `phys_nodes.len() == 4`) or [`tet::element_stiffness_p2`]
/// for `ElementOrder::P2` (requires `phys_nodes.len() == 10`).
///
/// The slice-shaped signature lets a single dispatcher accept either
/// node count without const-generic gymnastics. Length is checked at
/// runtime; a mismatch panics with a descriptive message naming the
/// expected `ElementOrder` variant and the observed length.
///
/// # Panics
///
/// Panics if `phys_nodes.len()` does not match the expected node count
/// for `order` (4 for `P1`, 10 for `P2`).
pub fn element_stiffness(
    order: ElementOrder,
    phys_nodes: &[[f64; 3]],
    material: &IsotropicElastic,
) -> ElementStiffness {
    match order {
        ElementOrder::P1 => {
            assert_eq!(
                phys_nodes.len(),
                4,
                "ElementOrder::P1 requires 4 phys_nodes, got {}",
                phys_nodes.len(),
            );
            // Length checked above, so the conversion is infallible.
            let arr: &[[f64; 3]; 4] = phys_nodes
                .try_into()
                .expect("phys_nodes.len() == 4 just asserted");
            tet::element_stiffness_p1(arr, material)
        }
        ElementOrder::P2 => {
            assert_eq!(
                phys_nodes.len(),
                10,
                "ElementOrder::P2 requires 10 phys_nodes, got {}",
                phys_nodes.len(),
            );
            let arr: &[[f64; 3]; 10] = phys_nodes
                .try_into()
                .expect("phys_nodes.len() == 10 just asserted");
            tet::element_stiffness_p2(arr, material)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::test_support::{dimensionless_steel_like, scaled_p2_phys_nodes};

    /// Canonical 4-node P1 phys layout (unit reference tet).
    const UNIT_TET_P1_NODES: [[f64; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];

    #[test]
    fn dispatch_p1_matches_direct_p1_call_bit_for_bit() {
        let mat = dimensionless_steel_like();
        let direct = tet::element_stiffness_p1(&UNIT_TET_P1_NODES, &mat);
        let dispatched = element_stiffness(ElementOrder::P1, &UNIT_TET_P1_NODES[..], &mat);
        assert_eq!(dispatched.n_dofs(), 12);
        assert_eq!(dispatched.as_row_major().len(), 144);
        // Bit-for-bit match: same inputs through the same generic helper
        // means the floating-point operations are identical.
        assert_eq!(dispatched.as_row_major(), direct.as_row_major());
    }

    #[test]
    fn dispatch_p2_matches_direct_p2_call_bit_for_bit() {
        let mat = dimensionless_steel_like();
        let phys = scaled_p2_phys_nodes(1.0);
        let direct = tet::element_stiffness_p2(&phys, &mat);
        let dispatched = element_stiffness(ElementOrder::P2, &phys[..], &mat);
        assert_eq!(dispatched.n_dofs(), 30);
        assert_eq!(dispatched.as_row_major().len(), 900);
        assert_eq!(dispatched.as_row_major(), direct.as_row_major());
    }

    #[test]
    #[should_panic(expected = "P1")]
    fn dispatch_p1_with_10_node_slice_panics() {
        let mat = dimensionless_steel_like();
        let phys = scaled_p2_phys_nodes(1.0);
        let _ = element_stiffness(ElementOrder::P1, &phys[..], &mat);
    }

    #[test]
    #[should_panic(expected = "P2")]
    fn dispatch_p2_with_4_node_slice_panics() {
        let mat = dimensionless_steel_like();
        let _ = element_stiffness(ElementOrder::P2, &UNIT_TET_P1_NODES[..], &mat);
    }
}
