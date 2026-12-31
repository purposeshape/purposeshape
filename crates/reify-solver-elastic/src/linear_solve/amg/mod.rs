//! The iterative tier's preconditioner: smoothed-aggregation algebraic
//! multigrid.

mod aggregation;
mod csr;
mod prolongation;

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
