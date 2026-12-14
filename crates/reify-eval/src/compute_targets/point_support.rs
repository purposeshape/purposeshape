//! Coordinate-addressed support targets (task 7189): the decoded
//! `PointSupport` and its resolution to FE nodes on whichever mesh drives a
//! static or modal solve. Pure and kernel-less, so both solve paths share one
//! definition. Semantics and limits: docs/notes/fea-point-supports.md.

use std::collections::BTreeSet;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

/// The stdlib structure a [`PointTarget`] is decoded from, as its
/// diagnostics name it.
pub(crate) const POINT_SUPPORT: &str = "PointSupport";

/// One decoded `PointSupport` (coordinate-target-fea C2): the SI point `at`,
/// the SI patch `radius` (finite, non-negative), and the construction-site
/// span its diagnostics point at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PointTarget {
    pub at: [f64; 3],
    pub radius: f64,
    pub span: Option<SourceSpan>,
}

impl PointTarget {
    /// The decoder establishes the invariant; a target built anywhere else
    /// is checked here, since a NaN radius would silently shrink its patch
    /// to the nearest node and a negative one act as its magnitude.
    fn debug_assert_valid(&self) {
        debug_assert!(
            self.at.iter().all(|c| c.is_finite()) && self.radius.is_finite() && self.radius >= 0.0,
            "a PointTarget needs a finite `at` and a finite, non-negative `radius`: {self:?}"
        );
    }
}

/// Every node within `target.radius` of `target.at` (boundary inclusive),
/// else the single nearest node: a patch is never empty. Sorted ascending.
pub(crate) fn patch_nodes(target: &PointTarget, coords: &[[f64; 3]]) -> Vec<usize> {
    target.debug_assert_valid();
    let radius2 = target.radius * target.radius;
    let patch: Vec<usize> = coords
        .iter()
        .enumerate()
        .filter(|(_, p)| distance2(p, &target.at) <= radius2)
        .map(|(i, _)| i)
        .collect();
    if patch.is_empty() {
        vec![nearest_node(coords, target.at)]
    } else {
        patch
    }
}

/// The three translational DOFs of every node in the union of the targets'
/// patches, sorted and duplicate-free (Dirichlet elimination requires both).
pub(crate) fn point_support_dofs(targets: &[PointTarget], coords: &[[f64; 3]]) -> Vec<usize> {
    let nodes: BTreeSet<usize> = targets
        .iter()
        .flat_map(|target| patch_nodes(target, coords))
        .collect();
    nodes
        .into_iter()
        .flat_map(|n| [3 * n, 3 * n + 1, 3 * n + 2])
        .collect()
}

/// The longest edge over the corner connectivity of `tets`.
pub(crate) fn max_tet_edge_length(coords: &[[f64; 3]], tets: &[[usize; 4]]) -> f64 {
    const EDGES: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
    tets.iter()
        .flat_map(|tet| EDGES.iter().map(move |&(a, b)| (tet[a], tet[b])))
        .map(|(a, b)| distance2(&coords[a], &coords[b]).sqrt())
        .fold(0.0, f64::max)
}

/// A point whose nearest mesh node lies `distance` away, farther than the
/// mesh's longest tet edge `h_max`: provably off the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OffBody {
    pub distance: f64,
    pub h_max: f64,
}

/// `Err` when `target.at` is provably outside the meshed body: a point
/// inside lies in some tet, hence within that tet's diameter (≤ `h_max`) of
/// a node.
pub(crate) fn check_on_body(
    target: &PointTarget,
    coords: &[[f64; 3]],
    h_max: f64,
) -> Result<(), OffBody> {
    target.debug_assert_valid();
    let nearest = nearest_node(coords, target.at);
    let distance = distance2(&coords[nearest], &target.at).sqrt();
    if distance <= h_max {
        Ok(())
    } else {
        Err(OffBody { distance, h_max })
    }
}

/// One `FeaPointOffBody` Error per target provably off the body (longest
/// tet edge `h_max`), labelled at the target's span.
pub(crate) fn off_body_errors(
    targets: &[PointTarget],
    coords: &[[f64; 3]],
    h_max: f64,
) -> Vec<Diagnostic> {
    targets
        .iter()
        .filter_map(|target| {
            let OffBody { distance, h_max } = check_on_body(target, coords, h_max).err()?;
            let message = format!(
                "{POINT_SUPPORT} at {:?} m lies off the body: its nearest mesh node is \
                 {distance:.6} m away, farther than the longest element edge \
                 h_max = {h_max:.6} m",
                target.at
            );
            Some(labelled(
                Diagnostic::error(message).with_code(DiagnosticCode::FeaPointOffBody),
                target.span,
            ))
        })
        .collect()
}

/// The `FeaPointSupportsUnderRestrained` Error when the targets alone leave
/// rigid-body modes of the body free (a singular stiffness the solver cannot
/// take), labelled at the first target's span; `None` when they hold it.
pub(crate) fn rigid_restraint_error(
    targets: &[PointTarget],
    coords: &[[f64; 3]],
) -> Option<Diagnostic> {
    let free = unrestrained_rigid_body_modes(coords, &point_support_dofs(targets, coords));
    if free == 0 {
        return None;
    }
    let message = format!(
        "{POINT_SUPPORT}s alone leave {free} rigid-body mode(s) of the body unrestrained, \
         so its stiffness is singular: pin at least 3 non-collinear points or add a face \
         support"
    );
    Some(labelled(
        Diagnostic::error(message).with_code(DiagnosticCode::FeaPointSupportsUnderRestrained),
        targets.first().and_then(|target| target.span),
    ))
}

/// `diagnostic`, labelled with its own message at `span` when there is one.
fn labelled(diagnostic: Diagnostic, span: Option<SourceSpan>) -> Diagnostic {
    match span {
        Some(span) => {
            let message = diagnostic.message.clone();
            diagnostic.with_label(DiagnosticLabel::new(span, message))
        }
        None => diagnostic,
    }
}

/// How many of the 6 rigid-body motions leave every DOF in `dofs` (node
/// `dof / 3`, axis `dof % 3`) at zero: 6 − rank of the rigid-mode Gram matrix
/// over those DOFs, computed in centred, length-normalised coordinates.
pub(crate) fn unrestrained_rigid_body_modes(coords: &[[f64; 3]], dofs: &[usize]) -> usize {
    if dofs.is_empty() {
        return 6;
    }
    let (centre, scale) = centre_and_scale(coords, dofs);
    let mut gram = faer::Mat::<f64>::zeros(6, 6);
    for &dof in dofs {
        let (node, axis) = (dof / 3, dof % 3);
        let q: [f64; 3] = std::array::from_fn(|k| (coords[node][k] - centre[k]) / scale);
        let row = rigid_mode_row(q, axis);
        for i in 0..6 {
            for j in 0..6 {
                gram[(i, j)] += row[i] * row[j];
            }
        }
    }
    let Ok(eigenvalues) = gram.self_adjoint_eigenvalues(faer::Side::Lower) else {
        return 6; // fail closed: an unsolvable Gram establishes no restraint
    };
    let largest = eigenvalues
        .iter()
        .copied()
        .fold(f64::MIN_POSITIVE, f64::max);
    eigenvalues.iter().filter(|&&l| l < 1e-10 * largest).count()
}

/// Component `axis` of the displacement each rigid mode (3 translations, then
/// rotations about x, y, z) produces at the normalised position `q`.
fn rigid_mode_row(q: [f64; 3], axis: usize) -> [f64; 6] {
    let mut row = [0.0; 6];
    row[axis] = 1.0;
    for k in 0..3 {
        let mut e = [0.0; 3];
        e[k] = 1.0;
        row[3 + k] = cross(e, q)[axis];
    }
    row
}

fn centre_and_scale(coords: &[[f64; 3]], dofs: &[usize]) -> ([f64; 3], f64) {
    let nodes: BTreeSet<usize> = dofs.iter().map(|dof| dof / 3).collect();
    let count = nodes.len() as f64;
    let centre: [f64; 3] =
        std::array::from_fn(|k| nodes.iter().map(|&n| coords[n][k]).sum::<f64>() / count);
    let scale = nodes
        .iter()
        .map(|&n| distance2(&coords[n], &centre).sqrt())
        .fold(0.0, f64::max);
    (centre, if scale > 0.0 { scale } else { 1.0 })
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn distance2(p: &[f64; 3], q: &[f64; 3]) -> f64 {
    (0..3).map(|k| (p[k] - q[k]) * (p[k] - q[k])).sum()
}

/// Index of the mesh node nearest `target` in Euclidean distance; an exact tie
/// resolves to the lowest index.
///
/// Fail-closed, never panics (PRD `compute-fea-hardening.md` Resolved design
/// decision 5): normalizes a non-finite squared distance to `+INFINITY` so a
/// non-finite node/target coordinate can never win an [`f64::total_cmp`]
/// pick, and emits a WARN as telemetry. Assumes coordinates stay within a
/// non-overflowing range — an extreme but finite coordinate that overflows
/// `dist2` to `+INFINITY` trips the same guard/WARN. See the tests below for
/// the NaN-sign-bit and infinite-coordinate edge cases this covers.
pub(crate) fn nearest_node(nodes: &[[f64; 3]], target: [f64; 3]) -> usize {
    let dist2 = |p: &[f64; 3]| -> f64 {
        let dx = p[0] - target[0];
        let dy = p[1] - target[1];
        let dz = p[2] - target[2];
        dx * dx + dy * dy + dz * dz
    };

    // Latches on any non-finite dist2 (NaN, or +INFINITY from a non-finite
    // or overflowing coordinate) for the WARN below, and normalizes NaN to
    // +INFINITY so it can never win the total_cmp pick (see doc comment).
    let saw_non_finite = std::cell::Cell::new(false);
    let key = |p: &[f64; 3]| -> f64 {
        let d = dist2(p);
        if !d.is_finite() {
            saw_non_finite.set(true);
        }
        if d.is_nan() { f64::INFINITY } else { d }
    };

    // Precompute each node's key once, rather than inside the `min_by`
    // comparator (which would otherwise re-run it ~2(n-1) times over the
    // node set for a single pick).
    let nearest = nodes
        .iter()
        .enumerate()
        .map(|(i, p)| (i, key(p)))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(i, _)| i)
        .expect("mesh has at least one node");

    if saw_non_finite.get() {
        tracing::warn!(
            target: "reify_eval::compute_targets::point_support",
            reason = "non_finite_squared_distance",
            n_nodes = nodes.len(),
            "nearest_node: non-finite squared distance (non-finite or \
             overflowing node/target coordinate); falling back to total_cmp \
             for a deterministic nearest-node pick (a support anchor may be \
             mis-placed)"
        );
    }

    nearest
}

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, DiagnosticCode, Severity, SourceSpan};

    use super::*;

    /// A row of `nx` unit cubes along x, each split into the 6 Freudenthal tets
    /// sharing its c[0]→c[6] diagonal (the synthetic cantilever's table). Node
    /// `(ix, iy, iz)` has index `iz·2(nx+1) + iy·(nx+1) + ix`.
    fn freudenthal_row(nx: usize) -> (Vec<[f64; 3]>, Vec<[usize; 4]>) {
        let nx1 = nx + 1;
        let node_idx = |ix: usize, iy: usize, iz: usize| iz * 2 * nx1 + iy * nx1 + ix;
        let mut coords = vec![[0.0; 3]; nx1 * 4];
        for iz in 0..2 {
            for iy in 0..2 {
                for ix in 0..nx1 {
                    coords[node_idx(ix, iy, iz)] = [ix as f64, iy as f64, iz as f64];
                }
            }
        }
        let mut tets = Vec::new();
        for hx in 0..nx {
            let c = [
                node_idx(hx, 0, 0),
                node_idx(hx + 1, 0, 0),
                node_idx(hx + 1, 1, 0),
                node_idx(hx, 1, 0),
                node_idx(hx, 0, 1),
                node_idx(hx + 1, 0, 1),
                node_idx(hx + 1, 1, 1),
                node_idx(hx, 1, 1),
            ];
            tets.extend([
                [c[0], c[1], c[2], c[6]],
                [c[0], c[2], c[3], c[6]],
                [c[0], c[5], c[1], c[6]],
                [c[0], c[3], c[7], c[6]],
                [c[0], c[4], c[5], c[6]],
                [c[0], c[7], c[4], c[6]],
            ]);
        }
        (coords, tets)
    }

    fn target(at: [f64; 3], radius: f64) -> PointTarget {
        PointTarget {
            at,
            radius,
            span: None,
        }
    }

    fn spanned(at: [f64; 3], span: SourceSpan) -> PointTarget {
        PointTarget {
            at,
            radius: 0.0,
            span: Some(span),
        }
    }

    fn xyz(nodes: &[usize]) -> Vec<usize> {
        nodes
            .iter()
            .flat_map(|&n| [3 * n, 3 * n + 1, 3 * n + 2])
            .collect()
    }

    /// `diagnostic` is an Error carrying `code`, whose message names every
    /// one of `needles`.
    fn assert_coded_error(diagnostic: &Diagnostic, code: DiagnosticCode, needles: &[&str]) {
        assert_eq!(diagnostic.severity, Severity::Error, "{diagnostic:?}");
        assert_eq!(diagnostic.code, Some(code), "{diagnostic:?}");
        for needle in needles {
            assert!(
                diagnostic.message.contains(needle),
                "the message must name {needle:?}: {:?}",
                diagnostic.message
            );
        }
    }

    // ── patch_nodes ─────────────────────────────────────────────────────────

    #[test]
    fn a_zero_radius_target_resolves_to_the_single_nearest_node() {
        let (cube, _) = freudenthal_row(1);
        assert_eq!(patch_nodes(&target([0.9, 0.1, 0.05], 0.0), &cube), vec![1]);
    }

    #[test]
    fn a_target_on_a_node_resolves_to_that_node() {
        let (cube, _) = freudenthal_row(1);
        assert_eq!(patch_nodes(&target([1.0, 1.0, 1.0], 0.0), &cube), vec![7]);
    }

    #[test]
    fn an_exact_tie_resolves_to_the_lowest_index() {
        let (cube, _) = freudenthal_row(1);
        assert_eq!(patch_nodes(&target([0.5, 0.0, 0.0], 0.0), &cube), vec![0]);
    }

    #[test]
    fn a_radius_includes_every_node_within_it_boundary_inclusive() {
        let (cube, _) = freudenthal_row(1);
        assert_eq!(
            patch_nodes(&target([0.0, 0.0, 0.0], 1.0), &cube),
            vec![0, 1, 2, 4]
        );
        let (row, _) = freudenthal_row(2);
        assert_eq!(
            patch_nodes(&target([1.0, 0.0, 0.0], 1.0), &row),
            vec![0, 1, 2, 4, 7]
        );
    }

    #[test]
    fn a_radius_below_the_nearest_distance_still_resolves_the_nearest_node() {
        let (cube, _) = freudenthal_row(1);
        assert_eq!(patch_nodes(&target([0.2, 0.1, 0.1], 0.1), &cube), vec![0]);
    }

    #[test]
    fn point_support_dofs_are_the_sorted_union_of_patch_nodes_times_three() {
        let (row, _) = freudenthal_row(2);
        let targets = [target([0.0, 0.0, 0.0], 1.0), target([1.0, 0.0, 0.0], 0.0)];
        assert_eq!(point_support_dofs(&targets, &row), xyz(&[0, 1, 3, 6]));
    }

    // ── max_tet_edge_length / check_on_body / off_body_errors ───────────────

    #[test]
    fn the_longest_freudenthal_edge_is_the_body_diagonal() {
        for nx in [1, 2] {
            let (coords, tets) = freudenthal_row(nx);
            let h_max = max_tet_edge_length(&coords, &tets);
            assert!((h_max - 3f64.sqrt()).abs() < 1e-12, "h_max = {h_max}");
        }
    }

    #[test]
    fn points_inside_or_within_one_element_of_the_body_are_on_it() {
        let (cube, tets) = freudenthal_row(1);
        let h_max = max_tet_edge_length(&cube, &tets);
        for at in [[0.5, 0.5, 0.5], [0.5, 0.5, 1.5]] {
            assert_eq!(
                check_on_body(&target(at, 0.0), &cube, h_max),
                Ok(()),
                "{at:?}"
            );
        }
    }

    #[test]
    fn a_point_beyond_one_element_of_the_body_is_off_it() {
        let (cube, tets) = freudenthal_row(1);
        let h_max = max_tet_edge_length(&cube, &tets);
        let off = check_on_body(&target([0.5, 0.5, 11.0], 0.0), &cube, h_max)
            .expect_err("a point 10 units off the body is refused");
        assert!((off.distance - 100.5f64.sqrt()).abs() < 1e-12, "{off:?}");
        assert_eq!(off.h_max, h_max);
    }

    #[test]
    fn off_body_errors_are_one_coded_error_per_off_body_point() {
        let (cube, tets) = freudenthal_row(1);
        let h_max = max_tet_edge_length(&cube, &tets);
        let span = SourceSpan::new(12, 48);
        let errors = off_body_errors(
            &[
                target([0.5, 0.5, 0.5], 0.0),
                spanned([0.5, 0.5, 11.0], span),
            ],
            &cube,
            h_max,
        );
        let [error] = errors.as_slice() else {
            panic!("expected exactly one off-body Error, got {errors:?}");
        };
        assert_coded_error(
            error,
            DiagnosticCode::FeaPointOffBody,
            &["PointSupport", "[0.5, 0.5, 11.0]", "10.024969", "1.732051"],
        );
        assert!(
            error.labels.iter().any(|label| label.span == span),
            "the error is labelled at the off-body point's span: {error:?}"
        );
        assert!(off_body_errors(&[target([0.5, 0.5, 0.5], 0.0)], &cube, h_max).is_empty());
    }

    // ── unrestrained_rigid_body_modes / rigid_restraint_error ───────────────

    #[test]
    fn rigid_body_modes_left_by_pinned_node_sets_are_exact() {
        let (cube, _) = freudenthal_row(1);
        let (row, _) = freudenthal_row(2);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &[]), 6);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0])), 3);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0, 7])), 1);
        assert_eq!(unrestrained_rigid_body_modes(&row, &xyz(&[0, 1, 2])), 1);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0, 1, 3])), 0);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0, 1, 2, 3])), 0);
    }

    #[test]
    fn z_only_pins_leave_both_in_plane_translations_and_the_spin() {
        let (cube, _) = freudenthal_row(1);
        let z_dofs: Vec<usize> = [0, 1, 3].iter().map(|&n| 3 * n + 2).collect();
        assert_eq!(unrestrained_rigid_body_modes(&cube, &z_dofs), 3);
    }

    #[test]
    fn three_non_collinear_points_restrain_every_rigid_body_mode() {
        let (cube, _) = freudenthal_row(1);
        let points = [
            target([0.0, 0.0, 0.0], 0.0),
            target([1.0, 0.0, 0.0], 0.0),
            target([0.0, 1.0, 0.0], 0.0),
        ];
        let error = rigid_restraint_error(&points, &cube);
        assert!(error.is_none(), "{error:?}");
    }

    #[test]
    fn two_collinear_points_are_a_coded_under_restraint_error() {
        let (cube, _) = freudenthal_row(1);
        let first = SourceSpan::new(3, 30);
        let points = [
            spanned([0.0, 0.0, 0.0], first),
            target([1.0, 1.0, 1.0], 0.0),
        ];
        let error = rigid_restraint_error(&points, &cube)
            .expect("two points leave the spin about their axis free");
        assert_coded_error(
            &error,
            DiagnosticCode::FeaPointSupportsUnderRestrained,
            &["1 rigid-body"],
        );
        assert!(
            error.labels.iter().any(|label| label.span == first),
            "the error is labelled at the first point's span: {error:?}"
        );
    }

    // ── nearest_node (moved from modal_ops with its edge cases) ─────────────

    /// step-1 (RED → GREEN in step-2): a NaN node coordinate must not win the
    /// `min_by` pick. Node 0's distance² to `target` is NaN (poisoned by its
    /// NaN x-coordinate); the true finite nearest is node 2 (dist² = 0.0 vs.
    /// node 1's dist² = 16.0). Before the `total_cmp` swap,
    /// `partial_cmp(...).unwrap_or(Ordering::Equal)` treats the NaN distance
    /// as equal-to-everything and `min_by` returns the NaN node (index 0)
    /// instead — this assertion is RED until step-2 lands. Also asserts
    /// repeated calls are deterministic (not a silently-arbitrary pick).
    #[test]
    fn nearest_node_picks_true_finite_nearest_over_nan_deterministically() {
        let nodes = [[f64::NAN, 0.0, 0.0], [5.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let target = [1.0, 0.0, 0.0];

        assert_eq!(
            nearest_node(&nodes, target),
            2,
            "true nearest node (dist² = 0.0) must win over the NaN-poisoned \
             node 0, not be silently treated as equal-to-everything"
        );

        for _ in 0..3 {
            assert_eq!(
                nearest_node(&nodes, target),
                2,
                "repeated calls on the same NaN-containing input must yield \
                 the identical index (deterministic, not arbitrary)"
            );
        }
    }

    /// step-1 (positive characterization): on all-finite node coordinates,
    /// `nearest_node` still picks the true nearest node by Euclidean
    /// distance — dist² = [3.61, 0.81, 0.01], so node 2 wins.
    #[test]
    fn nearest_node_picks_true_nearest_on_finite_nodes() {
        let nodes = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let target = [1.9, 0.0, 0.0];

        assert_eq!(nearest_node(&nodes, target), 2);
    }

    /// step-3 (RED → GREEN in step-4): a non-finite node/target coordinate
    /// must emit a WARN (telemetry only — the pick itself is already
    /// deterministic via `total_cmp` after step-2). Clean, all-finite input
    /// must stay quiet (no spurious warn).
    #[test]
    fn nearest_node_warns_once_on_non_finite_and_is_quiet_on_finite() {
        use reify_test_support::warn_capturing_subscriber;

        let (subscriber, capture) = warn_capturing_subscriber();
        tracing::subscriber::with_default(subscriber, || {
            let _ = super::nearest_node(&[[f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]], [1.0, 0.0, 0.0]);
        });
        capture.assert_count_and_any_message_contains(1, "non-finite");

        let (subscriber, capture) = warn_capturing_subscriber();
        tracing::subscriber::with_default(subscriber, || {
            let nodes = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
            let _ = super::nearest_node(&nodes, [1.9, 0.0, 0.0]);
        });
        capture.assert_count(0);
    }

    /// Amendment (suggestion 1): a *negatively*-signed NaN node coordinate
    /// (e.g. the x86_64 "real indefinite" QNaN bit pattern
    /// `0xFFF8_0000_0000_0000`) must not win the pick either. `total_cmp`
    /// alone ranks a negative-signed NaN below every finite value (and below
    /// `-infinity`), so without the `key` helper's explicit NaN → `+INFINITY`
    /// normalization, this exact case would select the poisoned node instead
    /// of the true nearest — the fail-open the guard exists to prevent.
    #[test]
    fn nearest_node_picks_true_finite_nearest_over_negative_signed_nan() {
        let neg_nan = f64::from_bits(0xFFF8_0000_0000_0000);
        assert!(neg_nan.is_nan(), "fixture must actually be NaN");
        assert!(
            neg_nan.is_sign_negative(),
            "fixture must be a negative-signed NaN"
        );

        let nodes = [[neg_nan, 0.0, 0.0], [5.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let target = [1.0, 0.0, 0.0];

        assert_eq!(
            nearest_node(&nodes, target),
            2,
            "true nearest node (dist² = 0.0) must win over a negative-signed \
             NaN-poisoned node — total_cmp alone ranks negative NaN below \
             every finite value, so an unguarded comparison would wrongly \
             pick the poisoned node here"
        );
    }

    /// Amendment (suggestion 2): non-finite `+infinity`/`-infinity` node
    /// coordinates must not win the pick either, pinning the "non-finite
    /// never wins" contract for the infinite case alongside the NaN cases
    /// above.
    #[test]
    fn nearest_node_picks_true_finite_nearest_over_infinite_coordinates() {
        let nodes = [
            [f64::INFINITY, 0.0, 0.0],
            [f64::NEG_INFINITY, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ];
        let target = [1.0, 0.0, 0.0];

        assert_eq!(
            nearest_node(&nodes, target),
            2,
            "true finite nearest node must win over both +infinity and \
             -infinity node coordinates"
        );
    }
}
