//! Everything that acts on the solved body of an elastic static solve
//! (coordinate-target-fea C4): what holds it and what loads it, decoded once
//! and carried as one value through the single-shot solve and both adaptive
//! lanes. It names no mesh: each solve resolves it against the mesh it
//! assembles on. Contract: docs/prds/v0_6/coordinate-target-fea.md §5 C4,
//! whose invariants are cited here as I1 to I6.

use reify_compute_contract::PointTargetKind;
use reify_solver_elastic::{ElementOrder, apply_point_load};

use super::node_patch::{PointTarget, patch_nodes, patch_weights};
use super::point_diagnostics::kind_names;
use super::stdlib_inputs::{PointForceSpec, PointMassSpec, PressureDirection};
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
/// load: the root clamp, no override, no coordinate kind.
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
    /// Coordinate-addressed masses, whose weight is theirs times `gravity`.
    /// Always empty until #8255 decodes them and applies that weight.
    pub(crate) point_masses: Vec<PointMassSpec>,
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
            point_masses: Vec::new(),
            tip_force: [0.0; 3],
            pressures: Vec::new(),
            gravity: [0.0; 3],
        }
    }
}

impl SolveBoundary {
    /// Everything that acts at a coordinate, with its kind: the supports, then
    /// the forces, then the masses. The one list of the coordinate kinds.
    pub(crate) fn coordinate_targets(
        &self,
    ) -> impl Iterator<Item = (PointTargetKind, &PointTarget)> {
        let supports = self.point_supports.iter();
        let forces = self.point_forces.iter().map(|force| &force.target);
        let masses = self.point_masses.iter().map(|mass| &mass.target);
        supports
            .map(|target| (PointTargetKind::Support, target))
            .chain(forces.map(|target| (PointTargetKind::Force, target)))
            .chain(masses.map(|target| (PointTargetKind::Mass, target)))
    }

    /// The [`Self::coordinate_targets`] that put something on their nodes: a
    /// support's reaction or a point load that is not zero.
    pub(crate) fn carrying_targets(&self) -> impl Iterator<Item = (PointTargetKind, &PointTarget)> {
        let supports = self.point_supports.iter();
        supports
            .map(|target| (PointTargetKind::Support, target))
            .chain(self.nonzero_point_loads())
    }

    /// The forces that are not zero, then the masses gravity gives a weight.
    fn nonzero_point_loads(&self) -> impl Iterator<Item = (PointTargetKind, &PointTarget)> {
        let forces = self.point_forces.iter();
        let forces = forces.filter(|point| !is_zero(point.force));
        let weightless = is_zero(self.gravity);
        let masses = self.point_masses.iter();
        let masses = masses.filter(move |point| !weightless && point.mass != 0.0);
        forces
            .map(|point| (PointTargetKind::Force, &point.target))
            .chain(masses.map(|point| (PointTargetKind::Mass, &point.target)))
    }

    /// Whether anything acts at a coordinate. It selects the C8 synthetic
    /// grid ([`Self::synthetic_grid`]), and so the tet route's validation
    /// mesh and cap Warning, and it declines adaptive refinement
    /// (`elastic_static::adaptive_refinement`).
    pub(crate) fn has_coordinate_kind(&self) -> bool {
        self.coordinate_targets().next().is_some()
    }

    /// The coordinate kinds present, as a diagnostic names them; `None` when
    /// nothing acts at a coordinate.
    pub(crate) fn coordinate_kind_names(&self) -> Option<String> {
        self.has_coordinate_kind()
            .then(|| kind_names(self.coordinate_targets().map(|(kind, _)| kind)))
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

    /// Add every point force to the load vector `f` of the mesh
    /// `(coords, tets)`, spread over its patch by nodal volume share (C3).
    ///
    /// I1: a node index dies with its mesh, so each target is resolved
    /// against the mesh being solved, on every call, and no index is kept.
    pub(crate) fn assemble_point_forces(
        &self,
        f: &mut [f64],
        coords: &[[f64; 3]],
        tets: &[[usize; 4]],
    ) {
        for PointForceSpec { target, force } in &self.point_forces {
            let patch = patch_nodes(target, coords);
            for (node, weight) in patch_weights(coords, tets, &patch) {
                apply_point_load(f, node, force.map(|component| component * weight));
            }
        }
    }

    /// Whether nothing loads a body of the given `density`. I6: a point force
    /// is a load, and a point mass is one under gravity.
    pub(crate) fn applies_no_load(&self, density: Option<f64>) -> bool {
        is_zero(self.tip_force)
            && self.pressures.is_empty()
            && is_zero(self.body_force(density))
            && self.nonzero_point_loads().next().is_none()
    }
}

/// Whether the load vector `v` is zero. Its components come from `.ri`
/// literals and are never denormal in practice, so the test is exact equality,
/// not a relative epsilon.
fn is_zero(v: [f64; 3]) -> bool {
    v.iter().all(|&c| c == 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// A support always carries a reaction; a zero force and a mass without
    /// weight carry nothing, though each is still a coordinate target.
    #[test]
    fn a_zero_force_and_a_weightless_mass_carry_nothing() {
        let supported = SolveBoundary {
            point_supports: vec![target()],
            ..SolveBoundary::default()
        };
        for (boundary, expected) in [
            (supported, Some(PointTargetKind::Support)),
            (forced([0.0, 0.0, -75.0]), Some(PointTargetKind::Force)),
            (forced([0.0; 3]), None),
            (massed([0.0, 0.0, -9.81]), Some(PointTargetKind::Mass)),
            (massed([0.0; 3]), None),
        ] {
            let carrying: Vec<_> = boundary.carrying_targets().map(|(kind, _)| kind).collect();
            assert_eq!(carrying, Vec::from_iter(expected), "{boundary:?}");
            assert_eq!(boundary.coordinate_targets().count(), 1, "{boundary:?}");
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
