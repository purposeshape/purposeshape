//! The elastic-static adapter onto `reify_solver_elastic::linear_solve`: one
//! assembled-and-clamped solve for every static lane, its typed stops as coded
//! Errors, and its report as one Info.
//!
//! Contract: PRD `docs/prds/v0_6/elastic-static-solver-performance.md` §5
//! C1–C9 and C13.

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, DiagnosticCode, Severity};
    use reify_solver_elastic::linear_solve::fault_injection::{FaultProbe, ReservationSite};
    use reify_solver_elastic::linear_solve::{
        LinearSolverChoice, PreconditionerKind, SolvePolicy, Strategy, StrategyReason,
    };
    use reify_solver_elastic::{
        AssemblyElement, ElementOrder, ElementStiffness, IsotropicElastic, element_stiffness,
    };

    use super::{
        LinearSolveOptions, SolveEdge, StaticMesh, StaticSolution, StaticSolveStop, solve_static,
        strategy_info,
    };

    /// A steel bar of P1 tets, clamped on its `x = 0` face and loaded
    /// downwards at its far end: 81 nodes, 243 DOFs.
    struct Bar {
        coords: Vec<[f64; 3]>,
        tets: Vec<[usize; 4]>,
        stiffness: Vec<ElementStiffness>,
        load: Vec<f64>,
        clamped: Vec<usize>,
    }

    const CELLS: [usize; 3] = [8, 2, 2];
    const SIZE: [f64; 3] = [0.4, 0.1, 0.1];
    const N_DOFS: usize = 3 * (CELLS[0] + 1) * (CELLS[1] + 1) * (CELLS[2] + 1);

    impl Bar {
        fn new() -> Self {
            let node = |i: [usize; 3]| {
                i[0] + (CELLS[0] + 1) * (i[1] + (CELLS[1] + 1) * i[2])
            };
            let mut coords = vec![[0.0; 3]; N_DOFS / 3];
            for iz in 0..=CELLS[2] {
                for iy in 0..=CELLS[1] {
                    for ix in 0..=CELLS[0] {
                        let i = [ix, iy, iz];
                        coords[node(i)] =
                            std::array::from_fn(|a| SIZE[a] * i[a] as f64 / CELLS[a] as f64);
                    }
                }
            }
            // Kuhn split: one tet per order in which a corner-to-corner walk
            // takes the three axes; odd orders swap two nodes to stay positive.
            const WALKS: [([usize; 3], bool); 6] = [
                ([0, 1, 2], false),
                ([1, 2, 0], false),
                ([2, 0, 1], false),
                ([0, 2, 1], true),
                ([2, 1, 0], true),
                ([1, 0, 2], true),
            ];
            let mut tets = Vec::new();
            for iz in 0..CELLS[2] {
                for iy in 0..CELLS[1] {
                    for ix in 0..CELLS[0] {
                        for (walk, swap) in WALKS {
                            let mut corner = [ix, iy, iz];
                            let mut tet = [node(corner); 4];
                            for (step, axis) in walk.into_iter().enumerate() {
                                corner[axis] += 1;
                                tet[step + 1] = node(corner);
                            }
                            if swap {
                                tet.swap(1, 2);
                            }
                            tets.push(tet);
                        }
                    }
                }
            }
            let mut load = vec![0.0; N_DOFS];
            load[3 * node(CELLS) + 2] = -1000.0;
            let clamped = (0..coords.len()).filter(|&n| coords[n][0] == 0.0).collect();
            let mut bar = Bar {
                coords,
                tets,
                stiffness: Vec::new(),
                load,
                clamped,
            };
            bar.assemble_elements();
            bar
        }

        /// Adds a free tet beside the bar, sharing no node with it.
        fn with_free_tet(mut self) -> Self {
            let first = self.coords.len();
            self.coords.extend([
                [1.0, 0.0, 0.0],
                [1.1, 0.0, 0.0],
                [1.0, 0.1, 0.0],
                [1.0, 0.0, 0.1],
            ]);
            self.tets.push([first, first + 1, first + 2, first + 3]);
            self.load.extend([0.0; 12]);
            self.assemble_elements();
            self
        }

        fn assemble_elements(&mut self) {
            let steel = IsotropicElastic {
                youngs_modulus: 205e9,
                poisson_ratio: 0.29,
            };
            self.stiffness = self
                .tets
                .iter()
                .map(|tet| {
                    let corners = tet.map(|n| self.coords[n]);
                    element_stiffness(ElementOrder::P1, &corners, &steel)
                })
                .collect();
        }

        fn solve(
            &self,
            options: LinearSolveOptions,
            edge: &SolveEdge,
        ) -> Result<StaticSolution, StaticSolveStop> {
            let elements: Vec<_> = self
                .tets
                .iter()
                .zip(&self.stiffness)
                .enumerate()
                .map(|(id, (tet, k_e))| AssemblyElement {
                    id,
                    connectivity: tet,
                    k_e,
                })
                .collect();
            let mesh = StaticMesh {
                coords: &self.coords,
                elements: &elements,
            };
            solve_static(mesh, self.load.clone(), &self.clamped, options, None, edge)
        }

        fn solved(&self, options: LinearSolveOptions) -> StaticSolution {
            self.solve(options, &SolveEdge::detached())
                .unwrap_or_else(|stop| panic!("expected a solution, got {stop:?}"))
        }

        /// The one coded Error of a solve that must fail.
        fn failed(&self, options: LinearSolveOptions, edge: &SolveEdge) -> Diagnostic {
            match self.solve(options, edge) {
                Err(StaticSolveStop::Failed(diagnostic)) => {
                    assert_eq!(diagnostic.severity, Severity::Error);
                    diagnostic
                }
                Err(StaticSolveStop::Cancelled) => panic!("expected a failure, got a cancel"),
                Ok(solution) => panic!("expected a failure, got {:?}", solution.report),
            }
        }
    }

    fn options(choice: LinearSolverChoice) -> LinearSolveOptions {
        LinearSolveOptions {
            choice,
            ..LinearSolveOptions::declared()
        }
    }

    fn edge_with(policy: SolvePolicy) -> SolveEdge {
        SolveEdge::new(None, None, policy)
    }

    /// `diagnostic` carries `code`, and its message contains every needle.
    fn assert_reports(diagnostic: &Diagnostic, code: DiagnosticCode, needles: &[&str]) {
        assert_eq!(diagnostic.code, Some(code), "{diagnostic:?}");
        for needle in needles {
            assert!(
                diagnostic.message.contains(needle),
                "{code:?} must name `{needle}`: {}",
                diagnostic.message
            );
        }
    }

    // ── the tier and its Info ────────────────────────────────────────────────

    #[test]
    fn auto_solves_directly_within_the_default_budget_and_says_why() {
        let options = options(LinearSolverChoice::Auto);
        let solution = Bar::new().solved(options);
        let report = &solution.report;

        let factor_bytes = report.factor.expect("Auto ran the analysis").factor_bytes;
        let budget = SolvePolicy::default().auto_direct_budget;
        assert_eq!(report.decision.strategy, Strategy::Direct);
        assert_eq!(
            report.decision.reason,
            StrategyReason::AutoWithinBudget {
                predicted_bytes: factor_bytes,
                budget,
            }
        );
        assert_eq!(report.iterations, None);
        assert!(report.true_rel_residual <= options.limits.tolerance);
        assert!(solution.u.iter().any(|&u| u != 0.0));

        let info = strategy_info(report);
        assert_eq!(info.severity, Severity::Info);
        assert_reports(
            &info,
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "direct",
                "243 DOFs",
                &format!("{factor_bytes} bytes"),
                "2 GiB",
            ],
        );
    }

    #[test]
    fn auto_over_the_budget_iterates_and_names_both_byte_counts() {
        let policy = SolvePolicy {
            auto_direct_budget: 1536,
            ..SolvePolicy::default()
        };
        let solution = Bar::new()
            .solve(options(LinearSolverChoice::Auto), &edge_with(policy))
            .expect("the iterative tier solves the bar");
        let factor_bytes = solution.report.factor.expect("Auto ran the analysis").factor_bytes;
        assert_reports(
            &strategy_info(&solution.report),
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "jacobi-pcg",
                "exceeds",
                &format!("{factor_bytes} bytes"),
                "1536 bytes (1.5 KiB)",
            ],
        );
    }

    #[test]
    fn an_iterative_request_runs_jacobi_pcg_and_says_requested() {
        let solution = Bar::new().solved(options(LinearSolverChoice::Iterative));
        let report = &solution.report;
        assert_eq!(
            report.decision.strategy,
            Strategy::Pcg(PreconditionerKind::Jacobi)
        );
        assert_eq!(report.decision.reason, StrategyReason::Requested);
        let iterations = report.iterations.expect("PCG counts its iterations");
        assert!(iterations >= 1);
        assert_reports(
            &strategy_info(report),
            DiagnosticCode::FeaLinearSolveStrategy,
            &[
                "jacobi-pcg",
                "requested",
                &format!("{iterations} iterations"),
            ],
        );
    }

    #[test]
    fn a_direct_request_says_requested_and_its_predicted_bytes() {
        let solution = Bar::new().solved(options(LinearSolverChoice::Direct));
        let factor_bytes = solution.report.factor.expect("Direct analyses").factor_bytes;
        assert_reports(
            &strategy_info(&solution.report),
            DiagnosticCode::FeaLinearSolveStrategy,
            &["direct", "requested", &format!("{factor_bytes} bytes")],
        );
    }

    #[test]
    fn the_strategy_text_is_the_same_on_every_run() {
        for choice in [LinearSolverChoice::Auto, LinearSolverChoice::Iterative] {
            let text = || strategy_info(&Bar::new().solved(options(choice)).report).message;
            assert_eq!(text(), text(), "{choice:?}");
        }
    }

    #[test]
    fn a_zero_load_solves_to_zero_on_auto() {
        let mut bar = Bar::new();
        bar.load.fill(0.0);
        let solution = bar.solved(options(LinearSolverChoice::Auto));
        assert!(solution.u.iter().all(|&u| u == 0.0));
        assert_eq!(solution.report.true_rel_residual, 0.0);
    }

    // ── typed stops as coded Errors ──────────────────────────────────────────

    #[test]
    fn a_direct_request_over_the_ceiling_fails_naming_both_byte_counts() {
        let bar = Bar::new();
        let choice = options(LinearSolverChoice::Direct);
        let predicted = bar.solved(choice).report.factor.expect("analysed").factor_bytes;
        let error = bar.failed(
            choice,
            &edge_with(SolvePolicy {
                direct_ceiling: 1,
                ..SolvePolicy::default()
            }),
        );
        assert_reports(
            &error,
            DiagnosticCode::FeaDirectFactorTooLarge,
            &[
                "E_FEA_DIRECT_FACTOR_TOO_LARGE",
                &format!("{predicted} bytes"),
                "1 bytes",
            ],
        );
    }

    #[test]
    fn an_unanchored_part_fails_before_any_solve_naming_its_node_and_size() {
        let probe = FaultProbe::new();
        let _installed = probe.install();
        let error = Bar::new().with_free_tet().failed(
            options(LinearSolverChoice::Auto),
            &SolveEdge::detached(),
        );
        assert_reports(
            &error,
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &[
                "E_FEA_STIFFNESS_NOT_POSITIVE_DEFINITE",
                "unanchored",
                "node 81",
                "4 nodes",
            ],
        );
        assert_eq!(probe.symbolic_calls(), 0, "no solve may be attempted");
    }

    #[test]
    fn an_exhausted_pcg_cap_fails_naming_the_strategy_and_the_count() {
        let mut capped = options(LinearSolverChoice::Iterative);
        capped.limits.max_iter = 1;
        let error = Bar::new().failed(capped, &SolveEdge::detached());
        assert_reports(
            &error,
            DiagnosticCode::FeaCgCapExhausted,
            &["E_FEA_CG_CAP_EXHAUSTED", "jacobi-pcg", "1/1"],
        );
    }

    #[test]
    fn a_non_positive_diagonal_fails_naming_its_node_axis_and_coordinates() {
        let mut bar = Bar::new();
        for k_e in &mut bar.stiffness {
            k_e.data.iter_mut().for_each(|k| *k = -*k);
        }
        // Node 1 is the lowest free node; node 0 is clamped.
        let error = bar.failed(
            options(LinearSolverChoice::Auto),
            &SolveEdge::detached(),
        );
        assert_reports(
            &error,
            DiagnosticCode::FeaStiffnessNotPositiveDefinite,
            &["node 1", "axis x", "(0.05, 0, 0)"],
        );
    }

    #[test]
    fn a_direct_residual_above_the_tolerance_fails_naming_both() {
        let mut strict = options(LinearSolverChoice::Direct);
        strict.limits.tolerance = 1e-300;
        let error = Bar::new().failed(strict, &SolveEdge::detached());
        assert_reports(
            &error,
            DiagnosticCode::FeaDirectResidualAboveTolerance,
            &[
                "E_FEA_DIRECT_RESIDUAL_ABOVE_TOLERANCE",
                "residual",
                "1.000e-300",
            ],
        );
    }

    #[test]
    fn a_failed_reservation_is_an_out_of_memory_error_naming_phase_and_bytes() {
        let probe = FaultProbe::new();
        probe.fail_reservation(ReservationSite::FactorValues);
        let _installed = probe.install();
        let error = Bar::new().failed(
            options(LinearSolverChoice::Auto),
            &SolveEdge::detached(),
        );
        let requested = probe.reservations()[0].bytes;
        assert_reports(
            &error,
            DiagnosticCode::FeaSolverOutOfMemory,
            &[
                "E_FEA_SOLVER_OUT_OF_MEMORY",
                "Factor",
                &format!("{requested} bytes"),
            ],
        );
    }
}
