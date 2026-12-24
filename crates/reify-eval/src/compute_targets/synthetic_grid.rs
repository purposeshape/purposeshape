//! The one rule for the synthetic box an FEA solve meshes when no realized
//! mesh reaches it (coordinate-target-fea §5 C8; ζ #8252).

#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, Severity};
    use reify_solver_elastic::{
        AssemblyMode, ElementOrder, PARALLEL_DOF_THRESHOLD, SolverMode, resolve_execution_modes,
        thin_body_advisory,
    };

    use super::{NX_MAX, SYNTHETIC_GRID_DOF_CEILING, SyntheticGrid, SyntheticSolve, synthetic_grid};

    const ORDERS: [ElementOrder; 2] = [ElementOrder::P1, ElementOrder::P2];

    /// The order-correct DOF count of a synthetic `(nx, ny, nz)` box: P1 has
    /// one node per grid vertex, P2 adds every edge midpoint (a `2n + 1`
    /// lattice per axis).
    fn dofs((nx, ny, nz): (usize, usize, usize), order: ElementOrder) -> usize {
        match order {
            ElementOrder::P1 => 3 * (nx + 1) * (ny + 1) * (nz + 1),
            ElementOrder::P2 => 3 * (2 * nx + 1) * (2 * ny + 1) * (2 * nz + 1),
        }
    }

    fn grid(
        dims: [f64; 3],
        has_coordinate_kind: bool,
        order: ElementOrder,
        solve: SyntheticSolve,
    ) -> SyntheticGrid {
        synthetic_grid(dims, has_coordinate_kind, order, solve)
    }

    // ── (a) BT10: no coordinate kind keeps each solve's pre-ζ grid ────────────

    /// The literal pre-ζ formulas: `elastic_static::synthetic_grid_counts`
    /// (nz = 6, nx = round(L/h·6) clamped to [1, NX_MAX], ny = 1) and
    /// `modal_ops::build_beam_mesh` (the same with no upper clamp). The
    /// element order never entered either.
    #[test]
    fn no_coordinate_kind_keeps_each_solves_legacy_counts_for_every_order() {
        // (dims, static counts, modal counts)
        let rows: [([f64; 3], (usize, usize, usize), (usize, usize, usize)); 4] = [
            ([1.0, 0.1, 0.1], (60, 1, 6), (60, 1, 6)),
            ([1.0, 0.05, 0.04], (120, 1, 6), (150, 1, 6)),
            ([0.02, 0.05, 0.1], (1, 1, 6), (1, 1, 6)),
            ([1.0, 0.1, 0.01], (120, 1, 6), (600, 1, 6)),
        ];
        for (dims, static_counts, modal_counts) in rows {
            for order in ORDERS {
                let elastic = grid(dims, false, order, SyntheticSolve::ElasticStatic);
                assert_eq!(elastic.counts, static_counts, "static {dims:?} {order:?}");
                assert_eq!(elastic.capped_from, None, "static {dims:?} {order:?}");
                let modal = grid(dims, false, order, SyntheticSolve::Modal);
                assert_eq!(modal.counts, modal_counts, "modal {dims:?} {order:?}");
                assert_eq!(modal.capped_from, None, "modal {dims:?} {order:?}");
            }
        }
    }

    // ── (b) the #4877 facts (migrated from elastic_static.rs) ────────────────

    /// Task #4877: the static legacy grid of a thin body stays strictly below
    /// `PARALLEL_DOF_THRESHOLD`, so `resolve_execution_modes` picks the
    /// load-independent Deterministic modes whatever the thread count (an
    /// unclamped nx = 600 would give 25,242 DOFs). No wall-clock assertion:
    /// the DOF-vs-threshold bound is the deterministic proxy.
    #[test]
    fn static_thin_body_legacy_grid_stays_below_the_parallel_threshold() {
        let counts = grid(
            [1.0, 1.0, 0.01],
            false,
            ElementOrder::P1,
            SyntheticSolve::ElasticStatic,
        )
        .counts;
        let n_dofs = dofs(counts, ElementOrder::P1);
        assert!(
            n_dofs < PARALLEL_DOF_THRESHOLD,
            "thin body {counts:?}: {n_dofs} DOFs must be < {PARALLEL_DOF_THRESHOLD}"
        );
        let host_threads = 32;
        assert_eq!(
            resolve_execution_modes(false, host_threads, n_dofs),
            (AssemblyMode::Deterministic, SolverMode::Deterministic),
            "a thin body ({n_dofs} DOFs) must solve Deterministic at threads={host_threads}"
        );
    }

    /// Task #4877: NX_MAX clamps nx exactly when round(L/h·6) > NX_MAX, i.e.
    /// L/h > 20, a strict subset of the thin-body advisory's L/h > 10, so
    /// every clamped mesh also carries the accuracy caveat. L/h = 10 is
    /// untouched by the clamp.
    #[test]
    fn static_nx_clamps_to_nx_max_only_past_l_over_h_20() {
        let clamped = grid(
            [1.0, 1.0, 0.04],
            false,
            ElementOrder::P1,
            SyntheticSolve::ElasticStatic,
        );
        assert_eq!(clamped.counts.0, NX_MAX, "L/h = 25 clamps nx");
        assert!(
            thin_body_advisory(1.0, 1.0, 0.04, 10.0).is_some(),
            "a clamped body (L/h = 25) always carries the thin-body advisory"
        );
        let standard = grid(
            [1.0, 0.1, 0.1],
            false,
            ElementOrder::P1,
            SyntheticSolve::ElasticStatic,
        );
        assert_eq!(standard.counts, (60, 1, 6), "L/h = 10 is below the clamp");
    }

    // ── (c) the linear coordinate rule ───────────────────────────────────────

    /// With a coordinate kind the box resolves y at the legacy x spacing:
    /// ny = max(1, round(W / (L/nx))), nx and nz as the solve's legacy rule.
    #[test]
    fn linear_coordinate_rule_resolves_y_at_the_x_spacing() {
        let beam = grid(
            [0.2, 0.02, 0.01],
            true,
            ElementOrder::P1,
            SyntheticSolve::ElasticStatic,
        );
        assert_eq!(beam.counts, (120, 12, 6));
        assert_eq!(beam.capped_from, None);

        let block = grid(
            [0.02, 0.05, 0.1],
            true,
            ElementOrder::P1,
            SyntheticSolve::Modal,
        );
        assert_eq!(block.counts, (1, 3, 6));
        assert_eq!(block.capped_from, None);

        // dx = 1.0/60 m, far wider than W = 1 mm: one element across.
        let narrow = grid(
            [1.0, 0.001, 0.1],
            true,
            ElementOrder::P1,
            SyntheticSolve::Modal,
        );
        assert_eq!(narrow.counts, (60, 1, 6));
    }

    #[test]
    fn linear_coordinate_rule_keeps_the_static_nx_clamp() {
        // L/h = 25: static nx clamps to NX_MAX, and ny follows the clamped dx.
        let static_grid = grid(
            [1.0, 0.05, 0.04],
            true,
            ElementOrder::P1,
            SyntheticSolve::ElasticStatic,
        );
        assert_eq!(static_grid.counts.0, NX_MAX);
        assert_eq!(static_grid.counts, (NX_MAX, 6, 6));
        let modal_grid = grid(
            [1.0, 0.05, 0.04],
            true,
            ElementOrder::P1,
            SyntheticSolve::Modal,
        );
        assert_eq!(modal_grid.counts, (150, 8, 6), "modal never clamped nx");
    }

    // ── (d) the quadratic thin-plate rule ────────────────────────────────────

    /// P2 on a thin body (H / min(L, W) < 0.2): two quadratic layers through
    /// the thickness, and the fewest in-plane elements no longer than 5·H/2.
    #[test]
    fn quadratic_thin_plate_rule_uses_two_layers_and_in_plane_size_five_halves_h() {
        let [l, w, h] = [0.5, 0.8, 0.012];
        let plate = grid([l, w, h], true, ElementOrder::P2, SyntheticSolve::Modal);
        let (nx, ny, nz) = plate.counts;
        assert_eq!(nz, 2);
        let size = 2.5 * h;
        assert!(l / nx as f64 <= size * (1.0 + 1e-9), "dx = {}", l / nx as f64);
        assert!(w / ny as f64 <= size * (1.0 + 1e-9), "dy = {}", w / ny as f64);
        assert!(l / (nx - 1) as f64 > size, "nx = {nx} is not minimal");
        assert!(w / (ny - 1) as f64 > size, "ny = {ny} is not minimal");
        assert_eq!(plate.counts, (17, 27, 2));
        assert_eq!(plate.capped_from, None);
    }

    /// A P2 body at or above the thin ratio (here H / min(L, W) = 1) takes
    /// the linear rule.
    #[test]
    fn quadratic_thick_body_takes_the_linear_rule() {
        let dims = [0.02, 0.01, 0.01];
        let p2 = grid(dims, true, ElementOrder::P2, SyntheticSolve::Modal);
        let p1 = grid(dims, true, ElementOrder::P1, SyntheticSolve::Modal);
        assert_eq!(p2.counts, p1.counts);
        assert_eq!(p2.counts, (12, 6, 6));
        assert_eq!(p2.capped_from, None);
    }

    // ── (e) the DOF ceiling ──────────────────────────────────────────────────

    /// A 1 m square, 10 mm plate with a coordinate kind requests far more
    /// than the ceiling under every rule; the grid coarsens in-plane to a
    /// common size, keeps nz, and reports what it would have been.
    #[test]
    fn the_dof_ceiling_coarsens_in_plane_and_reports_the_requested_grid() {
        let dims = [1.0, 1.0, 0.01];
        for (order, solve) in [
            (ElementOrder::P1, SyntheticSolve::ElasticStatic),
            (ElementOrder::P1, SyntheticSolve::Modal),
            (ElementOrder::P2, SyntheticSolve::Modal),
        ] {
            let capped = grid(dims, true, order, solve);
            let requested = capped
                .capped_from
                .unwrap_or_else(|| panic!("{order:?} {solve:?} must cap: {capped:?}"));
            assert!(
                dofs(requested, order) > SYNTHETIC_GRID_DOF_CEILING,
                "{order:?} {solve:?}: the requested {requested:?} exceeds the ceiling"
            );
            let (nx, ny, nz) = capped.counts;
            assert!(
                dofs(capped.counts, order) <= SYNTHETIC_GRID_DOF_CEILING,
                "{order:?} {solve:?}: {:?} has {} DOFs > {SYNTHETIC_GRID_DOF_CEILING}",
                capped.counts,
                dofs(capped.counts, order)
            );
            assert_eq!(nz, requested.2, "{order:?} {solve:?}: nz is kept");
            // One common in-plane size: at the coarser of dx and dy, each axis
            // still needs all but at most one of its elements.
            let (dx, dy) = (dims[0] / nx as f64, dims[1] / ny as f64);
            let coarse = dx.max(dy);
            assert!(
                dims[0] / coarse > nx as f64 - 1.0 && dims[1] / coarse > ny as f64 - 1.0,
                "{order:?} {solve:?}: dx = {dx}, dy = {dy} are not one common size"
            );
            if matches!(solve, SyntheticSolve::ElasticStatic) {
                assert!(nx <= NX_MAX, "the static nx clamp still holds");
            }
        }
    }

    #[test]
    fn a_small_box_with_a_coordinate_kind_is_uncapped() {
        for order in ORDERS {
            let small = grid([0.02, 0.05, 0.1], true, order, SyntheticSolve::Modal);
            assert_eq!(small.capped_from, None, "{order:?}");
            assert!(dofs(small.counts, order) <= SYNTHETIC_GRID_DOF_CEILING);
        }
    }

    // ── (f) the cap Warning ──────────────────────────────────────────────────

    fn grid_text((nx, ny, nz): (usize, usize, usize)) -> String {
        format!("{nx}×{ny}×{nz}")
    }

    #[test]
    fn a_capped_grid_warns_naming_both_grids_and_the_ceiling() {
        let capped = grid(
            [1.0, 1.0, 0.01],
            true,
            ElementOrder::P1,
            SyntheticSolve::Modal,
        );
        let requested = capped.capped_from.expect("the plate caps");
        let warning = capped.capped_warning().expect("a capped grid warns");
        assert_eq!(warning.severity, Severity::Warning);
        assert_eq!(warning.code, Some(DiagnosticCode::FeaSyntheticGridCapped));
        for needle in [
            grid_text(requested),
            grid_text(capped.counts),
            SYNTHETIC_GRID_DOF_CEILING.to_string(),
        ] {
            assert!(
                warning.message.contains(&needle),
                "the cap Warning must name {needle:?}: {}",
                warning.message
            );
        }
    }

    #[test]
    fn an_uncapped_grid_does_not_warn() {
        let beam = grid(
            [0.2, 0.02, 0.01],
            true,
            ElementOrder::P1,
            SyntheticSolve::ElasticStatic,
        );
        assert!(beam.capped_warning().is_none());
        let legacy = grid(
            [1.0, 1.0, 0.01],
            false,
            ElementOrder::P1,
            SyntheticSolve::Modal,
        );
        assert!(legacy.capped_warning().is_none());
    }
}
