//! The one rule for the synthetic box an FEA solve meshes when no realized
//! mesh reaches it (coordinate-target-fea §5 C8; ζ #8252): the
//! `(nx, ny, nz)` grid of the structured Freudenthal box both the static
//! cantilever solve (`elastic_static`) and the modal solve (`modal_ops`)
//! build over `[0, L] × [0, W] × [0, H]`.
//!
//! Without a coordinate-addressed target each solve keeps its pre-ζ grid
//! exactly (BT10): nz = 6, nx = round(L/h · 6), ny = 1, the static solve
//! clamping nx to [`NX_MAX`]. A coordinate kind (a `PointSupport` today)
//! needs the width resolved, so the box gains elements across y at the x
//! spacing; a thin P2 body takes two quadratic layers instead. Either is
//! held under [`SYNTHETIC_GRID_DOF_CEILING`], coarsening in-plane and
//! warning (`FeaSyntheticGridCapped`) when the ceiling binds. Semantics:
//! docs/notes/fea-point-supports.md.

use reify_core::{Diagnostic, DiagnosticCode};
use reify_solver_elastic::ElementOrder;

/// Maximum nx of the STATIC legacy synthetic box (task #4877).
///
/// Derived from the legacy DOF formula and `PARALLEL_DOF_THRESHOLD`:
/// - n_dofs = 3·(nx+1)·(ny+1)·(nz+1) = 3·(nx+1)·2·7 = 42·(nx+1)  (ny=1, nz=6)
/// - For n_dofs < PARALLEL_DOF_THRESHOLD (10,000): nx ≤ 237
/// - NX_MAX = 120 satisfies that bound (42·121 = 5,082 < 10,000) with headroom,
///   and is ≥ 60 so every body with L/h ≤ 20 (including the standard cantilever
///   nx=60) is untouched by the clamp.
///
/// The thin-body advisory already tells users that P1 tets are unreliable for
/// thin bodies (aspect ratio > 20) regardless of refinement; the solve only needs
/// to TERMINATE on the serial path.  Capping nx ensures exactly that. The modal
/// solve never clamped (F6), so only [`SyntheticSolve::ElasticStatic`] applies it.
pub(crate) const NX_MAX: usize = 120;

/// The largest order-correct DOF count a coordinate-kind synthetic box may
/// have (coordinate-target-fea §5 C8). Decided by
/// measurement in ζ #8252 (release, Jacobi-CG at the default `max_iter` 20000
/// and `cg_tolerance` 1e-6, `deterministic: true`, one thread, on a host at
/// load ~150 on 32 cores where wall clock ran ~1.45× CPU time):
/// - every near-cubic static box converges far inside half the CG cap at any
///   candidate (2112 / 2294 / 2824 iterations at 40,656 / 60,984 / 99,099
///   DOFs);
/// - 40k is the SMALLEST measured candidate that admits both gated fixtures
///   uncapped: the ζ gate plate (17×27×2 P2, 28,875 DOFs) and the 7189 beam
///   (120×12×6, 33,033 DOFs, 961 iterations, ~6.6 s wall);
/// - it already EXCEEDS the ~10 s design budget on Jacobi-CG: a near-cubic
///   static box at this ceiling takes ~21 s wall (~15 s CPU, ≈1.5× the
///   budget); a three-point P2 modal plate takes ~9 s wall (~6 s CPU);
/// - 60k and 100k roughly double and quadruple that static time;
/// - revisit the budget, and this ceiling, when β #8374's tiered direct
///   solve lands.
///
/// Above `PARALLEL_DOF_THRESHOLD` (10,000) a static solve is bit-stable across
/// thread counts only under `deterministic: true` until ξ #8375 removes the
/// threshold, so coordinate-kind static fixtures set it; modal assembly is
/// always deterministic.
pub(crate) const SYNTHETIC_GRID_DOF_CEILING: usize = 40_000;

/// Elements through the thickness of every legacy and linear-rule box.
const LINEAR_NZ: usize = 6;

/// A P2 body with H / min(L, W) below this ratio is a thin plate for the
/// quadratic rule; it matches the shell route's `shell_threshold` default.
const QUADRATIC_THIN_RATIO: f64 = 0.2;

/// Quadratic layers through a thin P2 plate's thickness.
const QUADRATIC_PLATE_NZ: usize = 2;

/// A thin P2 plate's largest in-plane element size, in units of H.
const QUADRATIC_IN_PLANE_SIZE_PER_H: f64 = 2.5;

/// Relative slack on `ceil(L / size)`, so a length that is an exact multiple
/// of the size in real arithmetic does not gain an element to round-off.
const CEIL_SLACK: f64 = 1e-9;

/// The solve a synthetic box is built for: it selects that solve's legacy
/// nx clamp, the only axis on which the two pre-ζ rules differed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntheticSolve {
    /// The static cantilever solve: nx clamped to [`NX_MAX`] (#4877), which
    /// keeps the legacy box below `PARALLEL_DOF_THRESHOLD`.
    ElasticStatic,
    /// The modal solve: nx never clamped (F6).
    Modal,
}

impl SyntheticSolve {
    /// The largest nx this solve's rule admits.
    fn nx_max(self) -> usize {
        match self {
            SyntheticSolve::ElasticStatic => NX_MAX,
            SyntheticSolve::Modal => usize::MAX,
        }
    }
}

/// A synthetic box's grid counts, and the counts the rule asked for when
/// [`SYNTHETIC_GRID_DOF_CEILING`] coarsened them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SyntheticGrid {
    /// `(nx, ny, nz)`: elements along length, width and height.
    pub counts: (usize, usize, usize),
    /// `Some(requested)` when the ceiling bound and `counts` is the
    /// in-plane-coarsened grid; `None` when the rule's grid is used as is.
    pub capped_from: Option<(usize, usize, usize)>,
}

impl SyntheticGrid {
    /// The `FeaSyntheticGridCapped` Warning for a capped grid, naming the
    /// requested grid, the grid solved on and the ceiling; `None` when the
    /// ceiling did not bind.
    pub(crate) fn capped_warning(&self) -> Option<Diagnostic> {
        let requested = self.capped_from?;
        let message = format!(
            "the synthetic mesh for a coordinate-addressed target would be {} elements, above \
             the {SYNTHETIC_GRID_DOF_CEILING}-DOF ceiling; it was coarsened in-plane to {} \
             elements, so the target resolves on a coarser grid",
            grid_text(requested),
            grid_text(self.counts),
        );
        Some(Diagnostic::warning(message).with_code(DiagnosticCode::FeaSyntheticGridCapped))
    }
}

fn grid_text((nx, ny, nz): (usize, usize, usize)) -> String {
    format!("{nx}×{ny}×{nz}")
}

/// The synthetic box grid for a `[L, W, H]` body (SI metres).
///
/// - No coordinate kind: the solve's legacy grid, whatever the element
///   order (BT10): nz = 6, nx = round(L/H · 6) in [1, the solve's nx max],
///   ny = 1.
/// - Linear rule (P1, or a P2 body with H / min(L, W) ≥ 0.2): legacy nx and
///   nz, ny = max(1, round(W · nx / L)), so y is resolved at the x spacing.
/// - Quadratic thin-plate rule (P2 with H / min(L, W) < 0.2): nz = 2 and
///   the fewest in-plane elements no larger than 5·H/2.
///
/// A coordinate-kind grid whose order-correct DOF count exceeds
/// [`SYNTHETIC_GRID_DOF_CEILING`] is coarsened to the finest common
/// in-plane size that fits, nz kept, and reports `capped_from`.
pub(crate) fn synthetic_grid(
    [length, width, height]: [f64; 3],
    has_coordinate_kind: bool,
    element_order: ElementOrder,
    solve: SyntheticSolve,
) -> SyntheticGrid {
    let nx_max = solve.nx_max();
    let nx = ((length / height * LINEAR_NZ as f64).round() as usize).clamp(1, nx_max);
    if !has_coordinate_kind {
        return SyntheticGrid {
            counts: (nx, 1, LINEAR_NZ),
            capped_from: None,
        };
    }
    let thin = height / length.min(width) < QUADRATIC_THIN_RATIO;
    let requested = match element_order {
        ElementOrder::P2 if thin => {
            let size = QUADRATIC_IN_PLANE_SIZE_PER_H * height;
            (
                elements_at_most(length, size).min(nx_max),
                elements_at_most(width, size),
                QUADRATIC_PLATE_NZ,
            )
        }
        ElementOrder::P1 | ElementOrder::P2 => {
            let ny = ((width * nx as f64 / length).round() as usize).max(1);
            (nx, ny, LINEAR_NZ)
        }
    };
    if dof_count(requested, element_order) <= SYNTHETIC_GRID_DOF_CEILING {
        return SyntheticGrid {
            counts: requested,
            capped_from: None,
        };
    }
    SyntheticGrid {
        counts: coarsened(requested, [length, width], element_order, nx_max),
        capped_from: Some(requested),
    }
}

/// The fewest elements of size at most `size` spanning `extent` (≥ 1).
fn elements_at_most(extent: f64, size: f64) -> usize {
    ((extent / size * (1.0 - CEIL_SLACK)).ceil() as usize).max(1)
}

/// The order-correct DOF count of a synthetic `(nx, ny, nz)` box: P1 has a
/// node per grid vertex, P2 adds every edge midpoint (a `2n + 1` lattice
/// per axis).
fn dof_count((nx, ny, nz): (usize, usize, usize), element_order: ElementOrder) -> usize {
    let nodes = match element_order {
        ElementOrder::P1 => (nx + 1) * (ny + 1) * (nz + 1),
        ElementOrder::P2 => (2 * nx + 1) * (2 * ny + 1) * (2 * nz + 1),
    };
    3 * nodes
}

/// The finest common in-plane element size whose grid fits the ceiling, as
/// counts with nz kept. The DOF count never grows with the size, so a
/// bisection between the requested spacing (over the ceiling) and one
/// element per axis (far under it) finds it.
fn coarsened(
    requested: (usize, usize, usize),
    [length, width]: [f64; 2],
    element_order: ElementOrder,
    nx_max: usize,
) -> (usize, usize, usize) {
    let nz = requested.2;
    let counts_at = |size: f64| {
        (
            elements_at_most(length, size).min(nx_max),
            elements_at_most(width, size),
            nz,
        )
    };
    let fits = |size: f64| dof_count(counts_at(size), element_order) <= SYNTHETIC_GRID_DOF_CEILING;
    let mut over = (length / requested.0 as f64).min(width / requested.1 as f64);
    let mut under = length.max(width);
    debug_assert!(!fits(over) && fits(under));
    for _ in 0..200 {
        let mid = 0.5 * (over + under);
        if mid <= over || mid >= under {
            break;
        }
        if fits(mid) {
            under = mid;
        } else {
            over = mid;
        }
    }
    counts_at(under)
}

#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, Severity};
    use reify_solver_elastic::{
        AssemblyMode, ElementOrder, PARALLEL_DOF_THRESHOLD, SolverMode, resolve_execution_modes,
        thin_body_advisory,
    };

    use super::{
        NX_MAX, SYNTHETIC_GRID_DOF_CEILING, SyntheticGrid, SyntheticSolve, synthetic_grid,
    };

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
        type Counts = (usize, usize, usize);
        // (dims, static counts, modal counts)
        let rows: [([f64; 3], Counts, Counts); 4] = [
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
        assert!(
            l / nx as f64 <= size * (1.0 + 1e-9),
            "dx = {}",
            l / nx as f64
        );
        assert!(
            w / ny as f64 <= size * (1.0 + 1e-9),
            "dy = {}",
            w / ny as f64
        );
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
