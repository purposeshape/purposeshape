//! The iterative tier's preconditioner: smoothed-aggregation algebraic
//! multigrid, one V(1,1) cycle per application (PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5 C3). Setup and
//! cycle are sequential and in a fixed order, so both are deterministic.
//!
//! [`csr`] holds the matrices, [`aggregation`] picks the coarse unknowns,
//! [`prolongation`] maps them back, and this module builds the levels from
//! them and cycles over them. The coarsest level is factored by
//! [`super::direct`]'s driver, so a system of at most
//! [`AmgParams::coarse_max`] DOFs is solved exactly by one application.

mod aggregation;
mod csr;
mod prolongation;

use faer::dyn_stack::MemBuffer;
use faer::mat::MatMut;

use aggregation::{Aggregates, Blocks, StrengthGraph};
use csr::Csr;
use prolongation::{Tentative, smoothed};

use super::control::{SolveControl, SolvePhase};
use super::direct::{self, Factor, FactorizeError, analyse_failure, column_major_bytes};
use super::outcome::{HierarchyShape, NpdSite, SolveFailure, SolveStop};
use super::pcg::Preconditioner;
use super::policy::AmgParams;
use super::system::SpdSystem;

/// The hierarchy built for one system, and the work vectors of its cycle.
pub(crate) struct SmoothedAggregation {
    /// The levels the cycle smooths on, finest first.
    smoothed: Vec<SmoothedLevel>,
    coarsest: CoarsestLevel,
    shape: HierarchyShape,
}

struct SmoothedLevel {
    a: Csr,
    inv_diag: Vec<f64>,
    prolongation: Csr,
    restriction: Csr,
    /// Work vectors: one of this level's size, two of the next one's.
    residual: Vec<f64>,
    coarse_rhs: Vec<f64>,
    coarse_x: Vec<f64>,
}

struct CoarsestLevel {
    factor: Factor,
    scratch: MemBuffer,
}

impl SmoothedAggregation {
    /// Builds the hierarchy of `system`, announcing each level. A break stops
    /// it at that level.
    pub(crate) fn setup(
        system: &SpdSystem,
        params: &AmgParams,
        ctl: &mut SolveControl<'_>,
    ) -> Result<Self, SolveStop> {
        let mut a = Csr::from_canonical(system.matrix());
        let mut blocks = Blocks::of_nodes(&system.near_nullspace().dof_node);
        let mut near_nullspace = system.near_nullspace().rigid_body_rows();
        let finest_nnz = a.nnz();
        let mut total_nnz = finest_nnz;
        let mut smoothed_levels = Vec::new();
        let mut level = 0;
        loop {
            ctl.enter(SolvePhase::AmgSetup { level })?;
            let inv_diag = inverse_diagonal(&a, level)?;
            if a.nrows() <= params.coarse_max || level + 1 >= params.max_levels {
                break;
            }
            let graph = StrengthGraph::new(&a, &blocks, params.theta);
            let tentative = Tentative::new(&blocks, &Aggregates::new(&graph), &near_nullspace);
            let n_coarse = tentative.prolongator.ncols();
            if n_coarse as f64 > params.stall_ratio * a.nrows() as f64 || n_coarse >= a.nrows() {
                break;
            }
            let prolongation = smoothed(&a, &inv_diag, &tentative.prolongator);
            let restriction = prolongation.transpose();
            let coarse_a = restriction.product(&a.product(&prolongation));
            total_nnz += coarse_a.nnz();
            smoothed_levels.push(SmoothedLevel {
                residual: vec![0.0; a.nrows()],
                coarse_rhs: vec![0.0; n_coarse],
                coarse_x: vec![0.0; n_coarse],
                a,
                inv_diag,
                prolongation,
                restriction,
            });
            a = coarse_a;
            blocks = tentative.coarse_blocks;
            near_nullspace = tentative.coarse_near_nullspace;
            level += 1;
        }
        Ok(Self {
            coarsest: CoarsestLevel::factored(&a, level)?,
            smoothed: smoothed_levels,
            shape: HierarchyShape {
                levels: level + 1,
                coarsest_dofs: a.nrows(),
                operator_complexity: total_nnz as f64 / finest_nnz as f64,
            },
        })
    }

    pub(crate) fn shape(&self) -> HierarchyShape {
        self.shape
    }

    /// What keeping this hierarchy costs in memory.
    pub(crate) fn held_bytes(&self) -> u64 {
        let vectors = |lengths: &[usize]| 8 * lengths.iter().sum::<usize>() as u64;
        let smoothed: u64 = self
            .smoothed
            .iter()
            .map(|level| {
                level.a.held_bytes()
                    + level.prolongation.held_bytes()
                    + level.restriction.held_bytes()
                    + vectors(&[
                        level.inv_diag.len(),
                        level.residual.len(),
                        level.coarse_rhs.len(),
                        level.coarse_x.len(),
                    ])
            })
            .sum();
        smoothed
            + vectors(&[self.coarsest.factor.values().len()])
            + self.coarsest.scratch.len() as u64
    }
}

impl Preconditioner for SmoothedAggregation {
    fn apply(&mut self, r: &[f64], z: &mut [f64]) {
        cycle(&mut self.smoothed, &mut self.coarsest, r, z);
    }
}

/// One V(1,1) cycle for `A·x = b` on the first of `levels`, from `x = 0`: a
/// forward Gauss–Seidel sweep, the coarse correction of its residual, and a
/// backward sweep. With no level left, the coarsest one is solved.
///
/// The backward sweep is the transpose of the forward one, so `b ↦ x` is
/// symmetric, which the CG loop requires.
fn cycle(levels: &mut [SmoothedLevel], coarsest: &mut CoarsestLevel, b: &[f64], x: &mut [f64]) {
    let Some((level, coarser)) = levels.split_first_mut() else {
        return coarsest.solve(b, x);
    };
    level.sweep_forward_from_zero(b, x);
    level.a.mul_vec(x, &mut level.residual);
    for (residual, b) in level.residual.iter_mut().zip(b) {
        *residual = b - *residual;
    }
    level
        .restriction
        .mul_vec(&level.residual, &mut level.coarse_rhs);
    cycle(coarser, coarsest, &level.coarse_rhs, &mut level.coarse_x);
    let correction = &mut level.residual;
    level.prolongation.mul_vec(&level.coarse_x, correction);
    for (x, correction) in x.iter_mut().zip(correction) {
        *x += *correction;
    }
    level.sweep_backward(b, x);
}

impl SmoothedLevel {
    /// Gauss–Seidel in ascending order from `x = 0`, so row `i` reads only the
    /// entries left of its diagonal.
    fn sweep_forward_from_zero(&self, b: &[f64], x: &mut [f64]) {
        for i in 0..x.len() {
            let known = self
                .a
                .row(i)
                .take_while(|&(col, _)| col < i)
                .fold(b[i], |rest, (col, value)| rest - value * x[col]);
            x[i] = known * self.inv_diag[i];
        }
    }

    /// Gauss–Seidel in descending order.
    fn sweep_backward(&self, b: &[f64], x: &mut [f64]) {
        for i in (0..x.len()).rev() {
            let known = self
                .a
                .row(i)
                .filter(|&(col, _)| col != i)
                .fold(b[i], |rest, (col, value)| rest - value * x[col]);
            x[i] = known * self.inv_diag[i];
        }
    }
}

impl CoarsestLevel {
    /// Factors `a`, level `level` of its hierarchy, and reserves the workspace
    /// of every later solve.
    fn factored(a: &Csr, level: u8) -> Result<Self, SolveFailure> {
        let phase = SolvePhase::AmgSetup { level };
        let out_of_memory = |requested| SolveFailure::OutOfMemory { requested, phase };
        let columns = a.to_col_major();
        let symbolic = direct::analyse(columns.as_ref().symbolic()).map_err(|error| {
            analyse_failure(error, column_major_bytes(a.nrows(), a.nnz()), phase)
        })?;
        let values =
            direct::factorize(&symbolic, columns.as_ref()).map_err(|error| match error {
                FactorizeError::OutOfMemory { requested } => out_of_memory(requested),
                FactorizeError::NonPositivePivot { dof, .. } => SolveFailure::NotPositiveDefinite {
                    site: NpdSite::CoarseLevel { level, dof },
                },
            })?;
        let factor = Factor::new(symbolic, values);
        let scratch = factor.solve_scratch(1).map_err(out_of_memory)?;
        Ok(Self { factor, scratch })
    }

    fn solve(&mut self, b: &[f64], x: &mut [f64]) {
        x.copy_from_slice(b);
        let n = x.len();
        self.factor.solve_with_scratch(
            MatMut::from_column_major_slice_mut(x, n, 1),
            &mut self.scratch,
        );
    }
}

/// `1/a_ii` per row of `a`, level `level` of its hierarchy; the lowest row
/// without a stored positive diagonal entry is a typed failure.
fn inverse_diagonal(a: &Csr, level: u8) -> Result<Vec<f64>, SolveFailure> {
    (0..a.nrows())
        .map(|dof| {
            a.row(dof)
                .find(|&(col, value)| col == dof && value > 0.0)
                .map(|(_, value)| 1.0 / value)
                .ok_or(SolveFailure::NotPositiveDefinite {
                    site: NpdSite::CoarseLevel { level, dof },
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use core::ops::ControlFlow;

    use faer::sparse::{SparseRowMat, Triplet};

    use super::SmoothedAggregation;
    use crate::linear_solve::fault_injection::{FaultProbe, ReservationSite};
    use crate::linear_solve::pcg::Preconditioner;
    use crate::linear_solve::policy::AmgParams;
    use crate::linear_solve::{
        NearNullspace, NpdSite, SolveControl, SolveEvent, SolveFailure, SolvePhase, SolveStop,
        SpdSystem, test_cube,
    };
    use crate::vector_kernels::{dot, norm2_squared, spmv_seq};
    use crate::{DirichletBc, apply_dirichlet_row_elimination};

    /// The unit cube of 4³ cells, E = 1, clamped on x = 0: 375 DOFs, 75 of
    /// them clamped.
    fn clamped_cube() -> SpdSystem {
        let (nodes, mut k) = test_cube::free_stiffness(4);
        assert_eq!(nodes.len(), 125);
        let clamps: Vec<DirichletBc> = (0..75).map(|dof| DirichletBc { dof, value: 0.0 }).collect();
        apply_dirichlet_row_elimination(&mut k, &mut vec![0.0; 375], &clamps);
        SpdSystem::new(k, NearNullspace::of_nodes(nodes)).expect("the clamped cube is SPD")
    }

    /// 12 scalar DOFs, diagonal 1, with the definite pair `[[4,1],[1,4]]` at
    /// (1, 10) and `[[1,c],[c,1]]` at (3, 7), `c` being `coupling`: indefinite
    /// for `|c| > 1`.
    fn twelve_dofs(coupling: f64) -> SpdSystem {
        let mut entries: Vec<_> = (0..12)
            .map(|i| Triplet::new(i, i, if i == 1 || i == 10 { 4.0 } else { 1.0 }))
            .collect();
        for (i, j, value) in [(1, 10, 1.0), (3, 7, coupling)] {
            entries.push(Triplet::new(i, j, value));
            entries.push(Triplet::new(j, i, value));
        }
        let dofs = NearNullspace {
            dof_node: (0..12).collect(),
            dof_component: vec![0; 12],
            node_coords: (0..12).map(|i| [f64::from(i), 0.0, 0.0]).collect(),
        };
        SpdSystem::new(
            SparseRowMat::try_new_from_triplets(12, 12, &entries).unwrap(),
            dofs,
        )
        .expect("a positive diagonal")
    }

    fn down_to(coarse_max: usize) -> AmgParams {
        AmgParams {
            coarse_max,
            ..AmgParams::default()
        }
    }

    /// `setup` under a control that breaks on the event `stop_at`, and the
    /// events it saw.
    fn recorded_setup(
        system: &SpdSystem,
        params: AmgParams,
        stop_at: Option<SolveEvent>,
    ) -> (Result<SmoothedAggregation, SolveStop>, Vec<SolveEvent>) {
        let mut events = Vec::new();
        let mut on_event = |event: &SolveEvent| {
            events.push(*event);
            if stop_at == Some(*event) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let ctl = &mut SolveControl::new(&mut on_event);
        let result = SmoothedAggregation::setup(system, &params, ctl);
        (result, events)
    }

    fn setup(system: &SpdSystem, params: AmgParams) -> SmoothedAggregation {
        recorded_setup(system, params, None)
            .0
            .unwrap_or_else(|stop| panic!("setup: {stop}"))
    }

    fn setup_stop(system: &SpdSystem, params: AmgParams) -> SolveStop {
        match recorded_setup(system, params, None).0 {
            Ok(_) => panic!("setup must stop"),
            Err(stop) => stop,
        }
    }

    fn entering(level: u8) -> SolveEvent {
        SolveEvent::Phase(SolvePhase::AmgSetup { level })
    }

    fn applied(amg: &mut SmoothedAggregation, r: &[f64]) -> Vec<f64> {
        let mut z = vec![f64::NAN; r.len()];
        amg.apply(r, &mut z);
        z
    }

    fn scattered(n: usize, factor: usize) -> Vec<f64> {
        (0..n)
            .map(|i| ((i * factor) % 101) as f64 / 101.0 - 0.5)
            .collect()
    }

    #[test]
    fn setup_announces_every_level_of_the_hierarchy_it_reports() {
        let (amg, events) = recorded_setup(&clamped_cube(), down_to(40), None);
        let shape = amg.unwrap_or_else(|stop| panic!("setup: {stop}")).shape();
        assert!(shape.levels >= 2, "the cube coarsens: {shape:?}");
        assert!(shape.coarsest_dofs < 375, "{shape:?}");
        assert!(shape.operator_complexity > 1.0, "{shape:?}");
        let levels: Vec<SolveEvent> = (0..shape.levels).map(entering).collect();
        assert_eq!(events, levels);
    }

    #[test]
    fn a_break_on_a_level_cancels_setup_there() {
        let (cancelled, events) = recorded_setup(&clamped_cube(), down_to(40), Some(entering(1)));
        assert_eq!(
            cancelled.err(),
            Some(SolveStop::Cancelled {
                phase: SolvePhase::AmgSetup { level: 1 }
            })
        );
        assert_eq!(events, [entering(0), entering(1)]);
    }

    /// The cycle is symmetric in exact arithmetic. Its coarse solve errs by
    /// about the condition number, 1e4 here, times 1e-16.
    #[test]
    fn the_preconditioner_is_symmetric_and_positive() {
        let system = clamped_cube();
        let mut amg = setup(&system, down_to(40));
        let (x, y) = (scattered(375, 7919), scattered(375, 6271));
        let (mx, my) = (applied(&mut amg, &x), applied(&mut amg, &y));
        let scale = (dot(&x, &mx) * dot(&y, &my)).sqrt();
        assert!(scale > 0.0, "M is positive definite");
        let asymmetry = (dot(&x, &my) - dot(&y, &mx)).abs() / scale;
        assert!(asymmetry <= 1e-10, "|x·My − y·Mx| = {asymmetry:e} relative");
    }

    #[test]
    fn a_single_level_is_an_exact_solve() {
        let system = clamped_cube();
        let mut amg = setup(&system, down_to(375));
        assert_eq!((amg.shape().levels, amg.shape().coarsest_dofs), (1, 375));
        assert_eq!(amg.shape().operator_complexity, 1.0);
        let r = scattered(375, 7919);
        let mut difference = vec![0.0; 375];
        spmv_seq(system.matrix(), &applied(&mut amg, &r), &mut difference);
        for (d, r) in difference.iter_mut().zip(&r) {
            *d -= r;
        }
        let relative = (norm2_squared(&difference) / norm2_squared(&r)).sqrt();
        assert!(relative <= 1e-10, "‖K·z − r‖/‖r‖ = {relative:e}");
    }

    #[test]
    fn coarsening_stops_at_the_last_allowed_level() {
        let system = clamped_cube();
        for max_levels in [1, 2] {
            let params = AmgParams {
                max_levels,
                ..down_to(1)
            };
            assert_eq!(setup(&system, params).shape().levels, max_levels);
        }
    }

    /// DOFs 3 and 7 aggregate into the vector `(1,1)/√2`, whose energy under
    /// `[[1,-2],[-2,1]]` is negative. The aggregates before theirs are {0},
    /// {1,10} and {2}.
    #[test]
    fn a_coarse_diagonal_that_is_not_positive_names_its_level_and_dof() {
        assert_eq!(
            setup_stop(&twelve_dofs(-2.0), down_to(4)),
            SolveStop::Failed(SolveFailure::NotPositiveDefinite {
                site: NpdSite::CoarseLevel { level: 1, dof: 3 }
            })
        );
    }

    #[test]
    fn a_non_positive_pivot_of_the_coarsest_factor_names_its_level_and_dof() {
        match setup_stop(&twelve_dofs(2.0), AmgParams::default()) {
            SolveStop::Failed(SolveFailure::NotPositiveDefinite {
                site: NpdSite::CoarseLevel { level: 0, dof },
            }) => assert!(dof == 3 || dof == 7, "dof {dof}"),
            other => panic!("expected a coarsest-level pivot, got {other:?}"),
        }
    }

    #[test]
    fn a_failed_reservation_of_the_coarsest_factor_is_out_of_memory_at_its_level() {
        let system = clamped_cube();
        let coarsest = setup(&system, down_to(40)).shape().levels - 1;
        for site in [
            ReservationSite::FactorValues,
            ReservationSite::NumericScratch,
        ] {
            let probe = FaultProbe::new();
            probe.fail_reservation(site);
            let _installed = probe.install();
            let stop = setup_stop(&system, down_to(40));
            let requested = probe.reservations().last().expect("one reservation").bytes;
            assert_eq!(
                stop,
                SolveStop::Failed(SolveFailure::OutOfMemory {
                    requested,
                    phase: SolvePhase::AmgSetup { level: coarsest }
                }),
                "{site:?}"
            );
        }
    }
}
