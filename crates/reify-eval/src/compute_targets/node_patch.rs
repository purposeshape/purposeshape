//! The resolution of a coordinate to the mesh nodes a coordinate-addressed
//! target acts on (coordinate-target-fea C2) and to the share of its
//! resultant each of them carries (C3), kind-agnostic: it names no stdlib
//! kind, decodes no `Value` and builds no `Diagnostic`, so every coordinate
//! kind and both the static and modal solve paths share one rule.
//! Semantics and limits: docs/notes/fea-point-supports.md.

use reify_core::SourceSpan;
use reify_solver_elastic::tet_volume_p1;

/// One decoded coordinate target (coordinate-target-fea C2): the SI point
/// `at`, the SI patch `radius` (finite, non-negative), and the
/// construction-site span its diagnostics point at.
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
/// Corner and midside nodes alike: only the coordinates in `coords` count.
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

/// The share of a resultant each node of `patch` carries, as `(node, weight)`
/// in the patch's order, the weights summing to 1 (coordinate-target-fea C3).
///
/// A node's volume is the sum, over the tets containing it, of the tet's
/// volume divided by its node count `N` (4, or 10 with midside nodes), and
/// its weight is that volume over the patch's total. A resultant spread so is
/// the one of a uniform body force over the patch, whatever the grading of
/// the mesh (D9). The volume is the corner tet's, so the curvature of a
/// tet10's edges is not seen.
///
/// # Panics
///
/// When a patch of two or more nodes has no positive, finite volume. Every
/// node of a mesh that reaches a solve belongs to a non-degenerate tet, so
/// that is a broken mesh, not a user's mistake.
#[allow(dead_code)] // its first caller is the point-force assembly of step-8
pub(crate) fn patch_weights<const N: usize>(
    coords: &[[f64; 3]],
    elements: &[[usize; N]],
    patch: &[usize],
) -> Vec<(usize, f64)> {
    const { assert!(N == 4 || N == 10, "a tet has 4 or 10 nodes") };
    if let [node] = patch {
        return vec![(*node, 1.0)];
    }
    let mut volumes = vec![0.0; coords.len()];
    for element in elements {
        let corners = std::array::from_fn(|k| coords[element[k]]);
        let share = tet_volume_p1(&corners) / N as f64;
        for &node in element {
            volumes[node] += share;
        }
    }
    let total: f64 = patch.iter().map(|&node| volumes[node]).sum();
    assert!(
        total.is_finite() && total > 0.0,
        "the patch {patch:?} has nodal volume {total}: each of its nodes must belong to a \
         non-degenerate tet"
    );
    patch
        .iter()
        .map(|&node| (node, volumes[node] / total))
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

/// A target point `at` whose nearest mesh node lies `nearest_distance` away,
/// farther than the mesh's longest tet edge `h_max`: provably off the body.
/// The caller formats it into its own kind's diagnostic.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OffBody {
    pub at: [f64; 3],
    pub nearest_distance: f64,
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
    let nearest_distance = distance2(&coords[nearest], &target.at).sqrt();
    if nearest_distance <= h_max {
        Ok(())
    } else {
        Err(OffBody {
            at: target.at,
            nearest_distance,
            h_max,
        })
    }
}

/// Squared Euclidean distance between `p` and `q`.
pub(crate) fn distance2(p: &[f64; 3], q: &[f64; 3]) -> f64 {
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
/// the squared distance to `+INFINITY` trips the same guard/WARN. See the
/// tests below for the NaN-sign-bit and infinite-coordinate edge cases this
/// covers.
pub(crate) fn nearest_node(nodes: &[[f64; 3]], target: [f64; 3]) -> usize {
    // Latches on any non-finite squared distance (NaN, or +INFINITY from a
    // non-finite or overflowing coordinate) for the WARN below, and
    // normalizes NaN to +INFINITY so it can never win the total_cmp pick
    // (see doc comment).
    let saw_non_finite = std::cell::Cell::new(false);
    let key = |p: &[f64; 3]| -> f64 {
        let d = distance2(p, &target);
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
            target: "reify_eval::compute_targets::node_patch",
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
pub(crate) mod test_mesh {
    /// A row of `nx` unit cubes along x, each split into the 6 Freudenthal tets
    /// sharing its c[0]→c[6] diagonal (the synthetic cantilever's table). Node
    /// `(ix, iy, iz)` has index `iz·2(nx+1) + iy·(nx+1) + ix`.
    pub(crate) fn freudenthal_row(nx: usize) -> (Vec<[f64; 3]>, Vec<[usize; 4]>) {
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
}

#[cfg(test)]
mod tests {
    use super::test_mesh::freudenthal_row;
    use super::{
        OffBody, PointTarget, check_on_body, max_tet_edge_length, nearest_node, patch_nodes,
        patch_weights,
    };

    fn target(at: [f64; 3], radius: f64) -> PointTarget {
        PointTarget {
            at,
            radius,
            span: None,
        }
    }

    /// The node set of one tet10 on the unit tet: its 4 corners (indices
    /// 0..4), then the midpoints of its 6 edges (0-1, 0-2, 0-3, 1-2, 1-3, 2-3
    /// at indices 4..10).
    const UNIT_TET10: [[f64; 3]; 10] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.5, 0.0, 0.0],
        [0.0, 0.5, 0.0],
        [0.0, 0.0, 0.5],
        [0.5, 0.5, 0.0],
        [0.5, 0.0, 0.5],
        [0.0, 0.5, 0.5],
    ];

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

    /// Corner AND midside nodes alike: the resolver reads only the node
    /// coordinates it is given, so a tet10's edge midpoints are candidates on
    /// the same footing as its corners.
    #[test]
    fn midside_nodes_resolve_like_corner_nodes() {
        assert_eq!(
            patch_nodes(&target([0.5, 0.5, 0.0], 0.0), &UNIT_TET10),
            vec![7],
            "a zero-radius target on the 1-2 edge midpoint resolves to it"
        );
        // Corner 1 and the 0-1 / 1-2 midpoints lie √0.125 ≈ 0.354 away; the
        // next nearest (the 1-3 midpoint) lies √0.375 ≈ 0.612 away.
        assert_eq!(
            patch_nodes(&target([0.75, 0.25, 0.0], 0.4), &UNIT_TET10),
            vec![1, 4, 7]
        );
    }

    // ── patch_weights (coordinate-target-fea C3) ────────────────────────────

    fn assert_weights(got: &[(usize, f64)], expected: &[(usize, f64)]) {
        assert_eq!(got.len(), expected.len(), "{got:?}");
        for (&(node, weight), &(expected_node, expected_weight)) in got.iter().zip(expected) {
            assert_eq!(node, expected_node, "the patch's own order: {got:?}");
            assert!(
                (weight - expected_weight).abs() < 1e-12,
                "node {node}: weight {weight}, expected {expected_weight}"
            );
        }
        let total: f64 = got.iter().map(|(_, weight)| weight).sum();
        assert!((total - 1.0).abs() < 1e-12, "the weights sum to {total}");
    }

    /// The unit cube's 6 equal tets: the c0/c6 diagonal's nodes 0 and 7 touch
    /// all 6, every other node touches 2.
    #[test]
    fn a_patch_node_weighs_its_share_of_the_patch_s_nodal_volume() {
        let (cube, tets) = freudenthal_row(1);
        let all: Vec<usize> = (0..8).collect();
        let expected: Vec<(usize, f64)> = all
            .iter()
            .map(|&n| (n, if n == 0 || n == 7 { 0.25 } else { 1.0 / 12.0 }))
            .collect();
        assert_weights(&patch_weights(&cube, &tets, &all), &expected);
        assert_weights(
            &patch_weights(&cube, &tets, &[0, 1]),
            &[(0, 0.75), (1, 0.25)],
        );
        assert_weights(
            &patch_weights(&cube, &tets, &[1, 0]),
            &[(1, 0.25), (0, 0.75)],
        );
    }

    #[test]
    fn a_single_node_patch_carries_everything_exactly() {
        let (cube, tets) = freudenthal_row(1);
        for node in 0..8 {
            assert_eq!(patch_weights(&cube, &tets, &[node]), vec![(node, 1.0)]);
        }
    }

    /// Two tets on the face 0-1-2, apex 3 one unit above it and apex 4 three
    /// below: V2 is 3 × V1. A weight is a volume share, never an element count.
    const UNEQUAL_TETS: ([[f64; 3]; 5], [[usize; 4]; 2]) = (
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -3.0],
        ],
        [[0, 1, 2, 3], [0, 2, 1, 4]],
    );

    #[test]
    fn a_shared_node_accumulates_the_volume_of_every_element_holding_it() {
        let (coords, tets) = UNEQUAL_TETS;
        // Node 0 holds (V1 + V2)/4 and node 3 holds V1/4: 4 to 1.
        assert_weights(
            &patch_weights(&coords, &tets, &[0, 3]),
            &[(0, 0.8), (3, 0.2)],
        );
        // Nodes 3 and 4 hold V1/4 and V2/4: 1 to 3.
        assert_weights(
            &patch_weights(&coords, &tets, &[3, 4]),
            &[(3, 0.25), (4, 0.75)],
        );
    }

    /// A tet10 gives each of its 10 nodes an equal share, corner and midside
    /// alike, and a midside node accumulates over the elements that hold it.
    #[test]
    fn a_tet10_s_midside_nodes_carry_a_share_like_its_corners() {
        use reify_solver_elastic::assembly::test_support::promote_tets_to_p2;
        let (coords, tets) = UNEQUAL_TETS;
        let (lone_nodes, lone) = promote_tets_to_p2(&coords[..4], &tets[..1]);
        let all: Vec<usize> = (0..10).collect();
        assert_weights(
            &patch_weights(&lone_nodes, &lone, &all),
            &all.iter().map(|&n| (n, 0.1)).collect::<Vec<_>>(),
        );

        let (nodes, pair) = promote_tets_to_p2(&coords, &tets);
        let midside = |a: usize, b: usize| {
            nearest_node(
                &nodes,
                std::array::from_fn(|k| 0.5 * (coords[a][k] + coords[b][k])),
            )
        };
        // The 0-1 midpoint is in both elements, the 0-3 midpoint in the
        // first alone: (V1 + V2)/10 to V1/10.
        let (shared, private) = (midside(0, 1), midside(0, 3));
        assert_weights(
            &patch_weights(&nodes, &pair, &[shared, private]),
            &[(shared, 0.8), (private, 0.2)],
        );
    }

    // ── max_tet_edge_length / check_on_body ─────────────────────────────────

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
        let Err(OffBody {
            at,
            nearest_distance,
            h_max: refused_h_max,
        }) = check_on_body(&target([0.5, 0.5, 11.0], 0.0), &cube, h_max)
        else {
            panic!("a point 10 units off the body is refused");
        };
        assert_eq!(at, [0.5, 0.5, 11.0]);
        assert!(
            (nearest_distance - 100.5f64.sqrt()).abs() < 1e-12,
            "nearest_distance = {nearest_distance}"
        );
        assert_eq!(refused_h_max, h_max);
    }

    // ── nearest_node (moved from modal_ops with its edge cases) ─────────────

    /// A NaN node coordinate never wins the pick, and repeated calls agree.
    /// Node 0's distance² to `target` is NaN (poisoned by its NaN
    /// x-coordinate); the true finite nearest is node 2 (dist² = 0.0 vs.
    /// node 1's dist² = 16.0). A comparator that read the NaN distance as
    /// equal-to-everything would return node 0.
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

    /// On all-finite node coordinates, `nearest_node` picks the true nearest
    /// node by Euclidean distance — dist² = [3.61, 0.81, 0.01], so node 2
    /// wins.
    #[test]
    fn nearest_node_picks_true_nearest_on_finite_nodes() {
        let nodes = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let target = [1.9, 0.0, 0.0];

        assert_eq!(nearest_node(&nodes, target), 2);
    }

    /// A non-finite node/target coordinate emits one WARN (telemetry only —
    /// the pick itself is deterministic via `total_cmp`). Clean, all-finite
    /// input stays quiet (no spurious warn).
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

    /// A *negatively*-signed NaN node coordinate (e.g. the x86_64 "real
    /// indefinite" QNaN bit pattern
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

    /// Non-finite `+infinity`/`-infinity` node coordinates never win the
    /// pick either: the "non-finite never wins" contract for the infinite
    /// case, alongside the NaN cases above.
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
