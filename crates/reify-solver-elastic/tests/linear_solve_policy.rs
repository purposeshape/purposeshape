//! Pure contract of the `linear_solve` seam: `SpdSystem::new` validation
//! (C1) and the tier policy `choose_strategy` (C4) — PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §5.

use faer::sparse::{SparseRowMat, SymbolicSparseRowMat, Triplet};
use reify_solver_elastic::eigensolve::test_support::laplacian_pencil;
use reify_solver_elastic::linear_solve::{
    AmgParams, FactorEstimate, LinearSolverChoice, NearNullspace, PreconditionerKind, SolveFailure,
    SolvePolicy, SpdSystem, Strategy, StrategyDecision, StrategyReason, SystemInvalid,
    choose_strategy,
};

#[path = "common/fea_harness.rs"]
mod fea_harness;
#[path = "common/linear_solve_fixtures.rs"]
mod linear_solve_fixtures;
use linear_solve_fixtures::scalar_dofs;

/// A CSR matrix whose rows hold exactly `rows[i]`, in the given order, with
/// no sorting or deduplication.
fn csr_as_given(ncols: usize, rows: &[Vec<(usize, f64)>]) -> SparseRowMat<usize, f64> {
    let mut row_ptr = vec![0usize];
    let mut col_idx = Vec::new();
    let mut vals = Vec::new();
    for row in rows {
        for &(c, v) in row {
            col_idx.push(c);
            vals.push(v);
        }
        row_ptr.push(col_idx.len());
    }
    let symbolic =
        SymbolicSparseRowMat::new_unsorted_checked(rows.len(), ncols, row_ptr, None, col_idx);
    SparseRowMat::new(symbolic, vals)
}

/// A canonical 4×4 diagonal-dominant matrix with `diag[i]` on the diagonal
/// (`None` = the diagonal is not stored) and `-1` coupling rows 0–1 and 2–3.
fn with_diagonal(diag: [Option<f64>; 4]) -> SparseRowMat<usize, f64> {
    let rows: Vec<Vec<(usize, f64)>> = (0..4)
        .map(|i| {
            let partner = i ^ 1;
            let mut row = vec![(partner, -1.0)];
            if let Some(d) = diag[i] {
                row.push((i, d));
            }
            row.sort_by_key(|&(c, _)| c);
            row
        })
        .collect();
    csr_as_given(4, &rows)
}

/// Why `k`, taken with scalar DOFs, is no valid system.
fn rejection(k: SparseRowMat<usize, f64>) -> Option<SystemInvalid> {
    let dofs = scalar_dofs(k.nrows());
    SpdSystem::new(k, dofs).err()
}

#[test]
fn canonical_spd_matrix_is_accepted() {
    let system = SpdSystem::new(laplacian_pencil(5).0, scalar_dofs(5))
        .expect("tridiag(-1,2,-1) is a valid SpdSystem");
    assert_eq!(system.n_dofs(), 5);
}

#[test]
fn non_square_matrix_is_rejected_with_its_shape() {
    let t = [
        Triplet::new(0, 0, 1.0),
        Triplet::new(1, 1, 1.0),
        Triplet::new(2, 2, 1.0),
    ];
    let k = SparseRowMat::try_new_from_triplets(3, 4, &t).expect("3x4 triplets");
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NotSquare { rows: 3, cols: 4 })
    );
}

#[test]
fn unsorted_row_is_non_canonical() {
    let k = csr_as_given(
        3,
        &[
            vec![(0, 4.0), (1, -1.0)],
            vec![(2, -1.0), (1, 4.0), (0, -1.0)],
            vec![(1, -1.0), (2, 4.0)],
        ],
    );
    assert_eq!(rejection(k), Some(SystemInvalid::NonCanonical));
}

#[test]
fn duplicated_column_is_non_canonical() {
    let k = csr_as_given(
        3,
        &[
            vec![(0, 4.0), (1, -1.0)],
            vec![(0, -1.0), (1, 2.0), (1, 2.0), (2, -1.0)],
            vec![(1, -1.0), (2, 4.0)],
        ],
    );
    assert_eq!(rejection(k), Some(SystemInvalid::NonCanonical));
}

#[test]
fn non_compressed_storage_is_non_canonical() {
    // Row 1 reserves a third slot that `row_nnz` leaves unused.
    let row_ptr = vec![0usize, 2, 5, 7];
    let row_nnz = Some(vec![2usize, 2, 2]);
    let col_idx = vec![0usize, 1, 0, 1, 2, 1, 2];
    let vals = vec![4.0, -1.0, -1.0, 4.0, 0.0, -1.0, 4.0];
    let symbolic = SymbolicSparseRowMat::new_unsorted_checked(3, 3, row_ptr, row_nnz, col_idx);
    let k = SparseRowMat::new(symbolic, vals);
    assert_eq!(rejection(k), Some(SystemInvalid::NonCanonical));
}

#[test]
fn missing_diagonal_is_rejected() {
    let k = with_diagonal([Some(4.0), None, Some(4.0), Some(4.0)]);
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonPositiveDiagonal { dof: 1 })
    );
}

#[test]
fn zero_diagonal_is_rejected() {
    let k = with_diagonal([Some(4.0), Some(4.0), Some(0.0), Some(4.0)]);
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonPositiveDiagonal { dof: 2 })
    );
}

#[test]
fn negative_diagonal_is_rejected() {
    let k = with_diagonal([Some(-4.0), Some(4.0), Some(4.0), Some(4.0)]);
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonPositiveDiagonal { dof: 0 })
    );
}

#[test]
fn nan_diagonal_is_a_non_finite_entry() {
    let k = with_diagonal([Some(4.0), Some(4.0), Some(4.0), Some(f64::NAN)]);
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonFiniteEntry { row: 3, col: 3 })
    );
}

#[test]
fn infinite_diagonal_is_a_non_finite_entry() {
    let k = with_diagonal([Some(4.0), Some(f64::INFINITY), Some(4.0), Some(4.0)]);
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonFiniteEntry { row: 1, col: 1 })
    );
}

#[test]
fn non_finite_off_diagonal_is_rejected_with_its_position() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let k = csr_as_given(
            3,
            &[
                vec![(0, 4.0), (1, -1.0)],
                vec![(0, -1.0), (1, 4.0), (2, bad)],
                vec![(1, -1.0), (2, 4.0)],
            ],
        );
        assert_eq!(
            rejection(k),
            Some(SystemInvalid::NonFiniteEntry { row: 1, col: 2 }),
            "{bad}"
        );
    }
}

#[test]
fn first_non_finite_entry_in_row_major_order_is_named() {
    let k = csr_as_given(
        3,
        &[
            vec![(0, 4.0), (1, -1.0)],
            vec![(0, -1.0), (1, 4.0), (2, f64::NAN)],
            vec![(0, f64::NAN), (1, -1.0), (2, 4.0)],
        ],
    );
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonFiniteEntry { row: 1, col: 2 })
    );
}

#[test]
fn non_finite_entry_after_an_empty_row_names_its_own_row() {
    let k = csr_as_given(
        4,
        &[
            vec![(0, 4.0)],
            vec![],
            vec![],
            vec![(0, f64::INFINITY), (3, 4.0)],
        ],
    );
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonFiniteEntry { row: 3, col: 0 })
    );
}

#[test]
fn lowest_offending_dof_is_named() {
    let k = with_diagonal([Some(4.0), Some(0.0), Some(4.0), None]);
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonPositiveDiagonal { dof: 1 })
    );
}

#[test]
fn shape_is_checked_before_canonical_form() {
    let k = csr_as_given(
        4,
        &[
            vec![(1, -1.0), (0, 4.0)],
            vec![(0, -1.0), (1, 4.0)],
            vec![(2, 4.0)],
        ],
    );
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NotSquare { rows: 3, cols: 4 })
    );
}

#[test]
fn canonical_form_is_checked_before_finiteness() {
    let k = csr_as_given(
        3,
        &[
            vec![(0, 4.0), (1, f64::NAN)],
            vec![(1, 4.0), (0, -1.0)],
            vec![(2, 4.0)],
        ],
    );
    assert_eq!(rejection(k), Some(SystemInvalid::NonCanonical));
}

#[test]
fn finiteness_is_checked_before_the_diagonal() {
    let k = csr_as_given(
        3,
        &[
            vec![(0, 0.0), (1, -1.0)],
            vec![(0, -1.0), (1, 4.0)],
            vec![(1, f64::NAN), (2, 4.0)],
        ],
    );
    assert_eq!(
        rejection(k),
        Some(SystemInvalid::NonFiniteEntry { row: 2, col: 1 })
    );
}

#[test]
fn canonical_form_is_checked_before_the_diagonal() {
    let k = csr_as_given(
        3,
        &[
            vec![(0, -4.0), (1, -1.0)],
            vec![(1, 4.0), (0, -1.0)],
            vec![(2, 4.0)],
        ],
    );
    assert_eq!(rejection(k), Some(SystemInvalid::NonCanonical));
}

/// Why a valid 5×5 matrix with `dofs` is no valid system.
fn dofs_rejection(dofs: NearNullspace) -> Option<SystemInvalid> {
    SpdSystem::new(laplacian_pencil(5).0, dofs).err()
}

#[test]
fn a_near_nullspace_of_another_length_is_rejected_naming_the_lengths() {
    let mut short_nodes = scalar_dofs(5);
    short_nodes.dof_node.pop();
    assert_eq!(
        dofs_rejection(short_nodes),
        Some(SystemInvalid::NearNullspaceLength {
            n_dofs: 5,
            dof_node: 4,
            dof_component: 5
        })
    );
    let mut long_components = scalar_dofs(5);
    long_components.dof_component.push(0);
    assert_eq!(
        dofs_rejection(long_components),
        Some(SystemInvalid::NearNullspaceLength {
            n_dofs: 5,
            dof_node: 5,
            dof_component: 6
        })
    );
}

#[test]
fn a_dof_of_an_unknown_node_or_component_is_rejected_naming_it() {
    let mut unknown_node = scalar_dofs(5);
    unknown_node.dof_node[3] = 5;
    assert_eq!(
        dofs_rejection(unknown_node),
        Some(SystemInvalid::UnknownNode {
            dof: 3,
            node: 5,
            n_nodes: 5
        })
    );
    let mut unknown_component = scalar_dofs(5);
    unknown_component.dof_component[2] = 3;
    assert_eq!(
        dofs_rejection(unknown_component),
        Some(SystemInvalid::UnknownComponent {
            dof: 2,
            component: 3
        })
    );
}

#[test]
fn a_non_finite_coordinate_is_rejected_naming_its_node() {
    for coordinate in [f64::NAN, f64::INFINITY] {
        let mut dofs = scalar_dofs(5);
        dofs.node_coords[4][1] = coordinate;
        assert_eq!(
            dofs_rejection(dofs),
            Some(SystemInvalid::NonFiniteCoordinate { node: 4 }),
            "{coordinate}"
        );
    }
}

#[test]
fn the_matrix_is_checked_before_the_near_nullspace() {
    let k = with_diagonal([Some(4.0), None, Some(4.0), Some(4.0)]);
    assert_eq!(
        SpdSystem::new(k, scalar_dofs(3)).err(),
        Some(SystemInvalid::NonPositiveDiagonal { dof: 1 })
    );
}

// ---------------------------------------------------------------------------
// choose_strategy (C4)
// ---------------------------------------------------------------------------

const GIB: u64 = 1024 * 1024 * 1024;

const ESTIMATE: FactorEstimate = FactorEstimate {
    n_dofs: 100,
    len_val: 1000,
    factor_bytes: 10_000,
    predicted_flops: 5.0e4,
};

const AMG: Strategy = Strategy::Pcg(PreconditionerKind::SmoothedAggregation);

fn policy(auto_direct_budget: u64, direct_ceiling: u64, work: Option<f64>) -> SolvePolicy {
    SolvePolicy {
        auto_direct_budget,
        direct_ceiling,
        auto_direct_work_budget: work,
        amg: AmgParams::default(),
    }
}

fn decision(strategy: Strategy, reason: StrategyReason) -> Result<StrategyDecision, SolveFailure> {
    Ok(StrategyDecision { strategy, reason })
}

#[test]
fn default_policy_budgets() {
    let p = SolvePolicy::default();
    assert_eq!(p.auto_direct_budget, 2 * 1024u64.pow(3));
    assert_eq!(p.direct_ceiling, 8 * 1024u64.pow(3));
    let work = p.auto_direct_work_budget.expect("a calibrated work budget");
    assert!(work.is_finite() && work > 0.0, "{work}");
}

#[test]
fn default_amg_parameters_are_the_measured_configuration() {
    assert_eq!(
        SolvePolicy::default().amg,
        AmgParams {
            theta: 0.05,
            coarse_max: 4000,
            max_levels: 12,
            stall_ratio: 0.9,
        }
    );
}

#[test]
fn auto_picks_direct_at_exactly_the_byte_budget() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Auto,
            Some(&ESTIMATE),
            &policy(10_000, GIB, None)
        ),
        decision(
            Strategy::Direct,
            StrategyReason::AutoWithinBudget {
                predicted_bytes: 10_000,
                budget: 10_000
            }
        )
    );
}

#[test]
fn auto_one_byte_over_budget_goes_iterative() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Auto,
            Some(&ESTIMATE),
            &policy(9_999, GIB, None)
        ),
        decision(
            AMG,
            StrategyReason::AutoOverBudget {
                predicted_bytes: 10_000,
                budget: 9_999
            }
        )
    );
}

#[test]
fn auto_picks_direct_at_exactly_the_work_budget() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Auto,
            Some(&ESTIMATE),
            &policy(10_000, GIB, Some(5.0e4))
        ),
        decision(
            Strategy::Direct,
            StrategyReason::AutoWithinBudget {
                predicted_bytes: 10_000,
                budget: 10_000
            }
        )
    );
}

#[test]
fn auto_over_the_work_budget_goes_iterative() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Auto,
            Some(&ESTIMATE),
            &policy(10_000, GIB, Some(4.9e4))
        ),
        decision(
            AMG,
            StrategyReason::AutoOverWorkBudget {
                predicted_flops: 5.0e4,
                budget: 4.9e4
            }
        )
    );
}

#[test]
fn auto_over_both_budgets_names_the_memory_term() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Auto,
            Some(&ESTIMATE),
            &policy(9_999, GIB, Some(4.9e4))
        ),
        decision(
            AMG,
            StrategyReason::AutoOverBudget {
                predicted_bytes: 10_000,
                budget: 9_999
            }
        )
    );
}

#[test]
fn direct_within_the_ceiling_is_requested() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Direct,
            Some(&ESTIMATE),
            &policy(GIB, 10_000, None)
        ),
        decision(Strategy::Direct, StrategyReason::Requested)
    );
}

#[test]
fn direct_over_the_ceiling_fails() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Direct,
            Some(&ESTIMATE),
            &policy(GIB, 9_999, None)
        ),
        Err(SolveFailure::FactorExceedsCeiling {
            predicted: 10_000,
            ceiling: 9_999
        })
    );
}

#[test]
fn direct_reads_only_the_ceiling() {
    assert_eq!(
        choose_strategy(
            LinearSolverChoice::Direct,
            Some(&ESTIMATE),
            &policy(1, GIB, Some(0.0))
        ),
        decision(Strategy::Direct, StrategyReason::Requested)
    );
}

#[test]
fn iterative_is_requested_with_or_without_an_estimate() {
    let p = SolvePolicy::default();
    for estimate in [None, Some(&ESTIMATE)] {
        assert_eq!(
            choose_strategy(LinearSolverChoice::Iterative, estimate, &p),
            decision(AMG, StrategyReason::Requested)
        );
    }
}

#[test]
#[should_panic(expected = "Auto")]
fn auto_without_an_estimate_is_a_contract_violation() {
    let _ = choose_strategy(LinearSolverChoice::Auto, None, &SolvePolicy::default());
}

#[test]
#[should_panic(expected = "Direct")]
fn direct_without_an_estimate_is_a_contract_violation() {
    let _ = choose_strategy(LinearSolverChoice::Direct, None, &SolvePolicy::default());
}
