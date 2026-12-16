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
    use super::{OffBody, PointTarget, check_on_body, max_tet_edge_length, nearest_node, patch_nodes};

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
