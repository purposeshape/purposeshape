//! Coordinate-addressed support targets (task 7189): the decoded
//! `PointSupport` and its resolution to FE nodes on whichever mesh drives a
//! static or modal solve. Pure and kernel-less, so both solve paths share one
//! definition. Semantics and limits: docs/notes/fea-point-supports.md.

use reify_core::SourceSpan;

/// One decoded `PointSupport` (coordinate-target-fea C2): the SI point `at`,
/// the SI patch `radius` (finite, non-negative), and the construction-site
/// span its diagnostics point at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PointTarget {
    pub at: [f64; 3],
    pub radius: f64,
    pub span: Option<SourceSpan>,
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
            assert_eq!(check_on_body(&target(at, 0.0), &cube, h_max), Ok(()), "{at:?}");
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
            &[target([0.5, 0.5, 0.5], 0.0), spanned([0.5, 0.5, 11.0], span)],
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
        assert_eq!(rigid_restraint_error(&points, &cube), None);
    }

    #[test]
    fn two_collinear_points_are_a_coded_under_restraint_error() {
        let (cube, _) = freudenthal_row(1);
        let first = SourceSpan::new(3, 30);
        let points = [spanned([0.0, 0.0, 0.0], first), target([1.0, 1.0, 1.0], 0.0)];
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
