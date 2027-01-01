//! Everything that acts on the solved body of an elastic static solve
//! (coordinate-target-fea C4): what holds it and what loads it, decoded once
//! and carried as one value through the single-shot solve and both adaptive
//! lanes. It names no mesh: each solve resolves it against the mesh it
//! assembles on. Contract: docs/prds/v0_6/coordinate-target-fea.md §5 C4,
//! whose invariants are cited here as I1 to I6.

use reify_solver_elastic::ElementOrder;

use super::node_patch::PointTarget;
use super::stdlib_inputs::{PointForceSpec, PressureDirection};
use super::synthetic_grid::{SyntheticGrid, SyntheticSolve, synthetic_grid};

/// Per-side selector-resolved node sets, `(clamp, load)` (task 4092): a
/// `Some` side replaces that side's coordinate-selected cantilever node set,
/// a `None` side keeps it, and the outer `None` (production today, no
/// Load/Support `target`) keeps both.
pub(crate) type BcNodeSetOverride = Option<(Option<Vec<usize>>, Option<Vec<usize>>)>;

/// A pressure load on one of the synthetic box's faces.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PressureSpec {
    /// Surface pressure, Pa.
    pub(crate) magnitude: f64,
    /// One of the synthetic box's face names (`x_min` … `z_max`).
    pub(crate) face: String,
    pub(crate) direction: PressureDirection,
}

/// What holds and loads the body. `Default` is the legacy cantilever with no
/// load: the root clamp, no override, no point support.
#[derive(Clone, Debug)]
pub(crate) struct SolveBoundary {
    /// I3: node INDICES of one mesh, so its presence refuses the localized
    /// adaptive lane. Transitional until #5313 / #8078 carry a selector.
    pub(crate) node_override: BcNodeSetOverride,
    /// Whether the (root or overridden) face clamp applies.
    pub(crate) apply_face_clamp: bool,
    /// Coordinate-addressed supports, united with the face clamp.
    pub(crate) point_supports: Vec<PointTarget>,
    /// Coordinate-addressed forces.
    pub(crate) point_forces: Vec<PointForceSpec>,
    /// `Σ force · direction` over the legacy point loads (N), a resultant
    /// spread over the tip face. I5: transitional until #5313.
    pub(crate) tip_force: [f64; 3],
    /// One per pressure load on a box face.
    pub(crate) pressures: Vec<PressureSpec>,
    /// `Σ magnitude · direction` over the gravity loads (m·s⁻²).
    pub(crate) gravity: [f64; 3],
}

impl Default for SolveBoundary {
    fn default() -> Self {
        Self {
            node_override: None,
            apply_face_clamp: true,
            point_supports: Vec::new(),
            point_forces: Vec::new(),
            tip_force: [0.0; 3],
            pressures: Vec::new(),
            gravity: [0.0; 3],
        }
    }
}

impl SolveBoundary {
    /// Whether anything acts at a coordinate (a point support today). It
    /// selects the C8 synthetic grid ([`Self::synthetic_grid`]), and so the
    /// tet route's validation mesh and cap Warning, and it declines adaptive
    /// refinement (`elastic_static::adaptive_refinement`). The one predicate
    /// the later coordinate kinds (point forces, point masses) extend.
    pub(crate) fn has_coordinate_kind(&self) -> bool {
        !self.point_supports.is_empty()
    }

    /// The synthetic box grid a static solve under this boundary meshes over
    /// `dims` (`[L, W, H]`, SI metres): the C8 rule ([`synthetic_grid`]) at
    /// [`Self::has_coordinate_kind`], P1 because the static solve reads no
    /// element order until #7075. The static path's only call into the rule
    /// that reads a predicate.
    pub(crate) fn synthetic_grid(&self, dims: [f64; 3]) -> SyntheticGrid {
        synthetic_grid(
            dims,
            self.has_coordinate_kind(),
            ElementOrder::P1,
            SyntheticSolve::ElasticStatic,
        )
    }

    /// Gravity's body force (N·m⁻³) at the body's uniform `density`; zero for
    /// `None`, a body without one (a heterogeneous material).
    pub(crate) fn body_force(&self, density: Option<f64>) -> [f64; 3] {
        density.map_or([0.0; 3], |density| self.gravity.map(|g| density * g))
    }

    /// Whether nothing loads a body of the given `density`. The components
    /// come from `.ri` literals and are never denormal in practice, so the
    /// test is exact equality with zero, not a relative epsilon.
    pub(crate) fn applies_no_load(&self, density: Option<f64>) -> bool {
        let is_zero = |v: [f64; 3]| v.iter().all(|&c| c == 0.0);
        is_zero(self.tip_force) && self.pressures.is_empty() && is_zero(self.body_force(density))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute_targets::stdlib_inputs::PointMassSpec;

    fn target() -> PointTarget {
        PointTarget {
            at: [0.1, 0.01, 0.005],
            radius: 0.0,
            span: None,
        }
    }

    fn forced(force: [f64; 3]) -> SolveBoundary {
        SolveBoundary {
            point_forces: vec![PointForceSpec {
                target: target(),
                force,
            }],
            ..SolveBoundary::default()
        }
    }

    fn massed(gravity: [f64; 3]) -> SolveBoundary {
        SolveBoundary {
            point_masses: vec![PointMassSpec {
                target: target(),
                mass: 2.0,
            }],
            gravity,
            ..SolveBoundary::default()
        }
    }

    /// I6: a point force is a load unless it is zero, and a point mass is one
    /// only where gravity gives it weight, with or without a uniform density.
    #[test]
    fn a_point_force_and_a_weighed_point_mass_are_loads() {
        let down = [0.0, 0.0, -9.81];
        for density in [None, Some(7850.0)] {
            assert!(SolveBoundary::default().applies_no_load(density));
            assert!(!forced([0.0, 0.0, -75.0]).applies_no_load(density));
            assert!(forced([0.0; 3]).applies_no_load(density));
            assert!(!massed(down).applies_no_load(density));
            assert!(massed([0.0; 3]).applies_no_load(density));
        }
    }

    /// Any coordinate kind alone selects the C8 grid: y resolved at the x
    /// spacing, where the legacy cantilever keeps one element.
    #[test]
    fn every_coordinate_kind_alone_selects_the_coordinate_grid() {
        let dims = [0.04, 0.02, 0.01];
        let supported = SolveBoundary {
            point_supports: vec![target()],
            ..SolveBoundary::default()
        };
        for boundary in [supported, forced([0.0, 0.0, -75.0]), massed([0.0; 3])] {
            assert!(boundary.has_coordinate_kind(), "{boundary:?}");
            assert_eq!(boundary.synthetic_grid(dims).counts, (24, 12, 6));
        }
        let legacy = SolveBoundary::default();
        assert!(!legacy.has_coordinate_kind());
        assert_eq!(legacy.synthetic_grid(dims).counts, (24, 1, 6));
    }
}
