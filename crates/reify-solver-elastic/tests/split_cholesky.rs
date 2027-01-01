//! Behaviour tests for [`SplitCholesky`]: a sparse Cholesky factor `A = G·Gᵀ`
//! that applies `G⁻¹` and `G⁻ᵀ` SEPARATELY.
//!
//! faer's own `Llt` exposes only the composed solve `A⁻¹ = G⁻ᵀG⁻¹`; a
//! Cholesky-symmetrized Lanczos needs the two halves on either side of an
//! operator. These tests pin the solves by what they must compose to, never
//! by the factor's internal layout:
//!
//! - `G⁻¹·A·G⁻ᵀ = I` (the symmetric reduction the Lanczos relies on),
//! - `G⁻ᵀ·G⁻¹ = A⁻¹` (agreement with faer's own composed solve), and
//! - the composed solve `A⁻¹` is faer's own, bit for bit (under faer's
//!   `Par::Seq` global, PRD C2),
//!
//! each on a fixture that faer factors SIMPLICIALLY and one it factors
//! SUPERNODALLY. Which arm a fixture takes is asserted through faer's public
//! symbolic API, so neither fixture can silently drift onto the other arm.
//! The same API pins that faer reorders each fixture by a permutation that is
//! not an involution. Otherwise a swap of the forward and inverse arrays
//! would leave both identities green.

#[path = "common/spd_fixtures.rs"]
mod spd_fixtures;

use faer::linalg::solvers::SolveCore;
use faer::sparse::linalg::LltError;
use faer::sparse::linalg::cholesky::SymbolicCholeskyRaw;
use faer::sparse::{SparseRowMat, Triplet};
use faer::{Conj, Mat, Side};
use reify_solver_elastic::split_cholesky::SplitCholesky;
use spd_fixtures::{
    REL_TOL, assert_halves_compose_to_the_inverse, faer_symbolic_cholesky, relative_difference,
    supernodal_banded, tridiagonal, two_column_rhs,
};

/// Whether faer's PUBLIC symbolic analysis picks the supernodal arm for `a`.
fn faer_factors_supernodally(a: &SparseRowMat<usize, f64>) -> bool {
    matches!(
        faer_symbolic_cholesky(a).raw(),
        SymbolicCholeskyRaw::Supernodal(_)
    )
}

/// Whether faer's fill-reducing permutation for `a` is something other than an
/// involution (the identity included).
///
/// Most of [`SplitCholesky`]'s logic is the permutation convention: which of
/// the forward and inverse arrays each half applies. Under an involution the
/// two arrays are EQUAL, so swapping them would leave both composition
/// identities green. A fixture only pins that convention if this holds.
fn faer_permutation_is_not_an_involution(a: &SparseRowMat<usize, f64>) -> bool {
    match faer_symbolic_cholesky(a).perm() {
        Some(perm) => {
            let (forward, inverse) = perm.arrays();
            forward != inverse
        }
        None => false,
    }
}

/// `A·X` for a CSR `A`, column by column, by walking stored entries — an
/// independent matvec, not faer's.
fn csr_times(a: &SparseRowMat<usize, f64>, x: &Mat<f64>) -> Mat<f64> {
    let a_ref = a.as_ref();
    let symbolic = a_ref.symbolic();
    Mat::from_fn(a.nrows(), x.ncols(), |i, j| {
        symbolic
            .col_idx_of_row_raw(i)
            .iter()
            .zip(a_ref.val_of_row(i))
            .map(|(&col, &value)| value * x[(col, j)])
            .sum()
    })
}

/// (a) `G⁻¹·A·G⁻ᵀ·X = X`.
fn assert_symmetric_reduction_is_identity(a: &SparseRowMat<usize, f64>, label: &str) {
    let g = SplitCholesky::try_new(a).expect("fixture is SPD");
    let x = two_column_rhs(a.nrows());

    let mut y = x.clone();
    g.solve_factor_transpose_in_place(y.as_mut());
    let mut z = csr_times(a, &y);
    g.solve_factor_in_place(z.as_mut());

    let rel = relative_difference(&z, &x);
    assert!(
        rel <= REL_TOL,
        "{label}: ‖G⁻¹·A·G⁻ᵀ·X − X‖/‖X‖ = {rel:.3e} > {REL_TOL:.0e}",
    );
}

/// (b) `SplitCholesky`'s composed solve is faer's own `A⁻¹·R`, bit for bit.
fn assert_composed_solve_is_faers_bit_for_bit(a: &SparseRowMat<usize, f64>, label: &str) {
    let g = SplitCholesky::try_new(a).expect("fixture is SPD");
    let r = two_column_rhs(a.nrows());

    let mut ours = r.clone();
    g.solve_in_place(ours.as_mut());

    let llt = a.sp_cholesky(Side::Lower).expect("fixture is SPD");
    let mut faers = r.clone();
    SolveCore::<f64>::solve_in_place_with_conj(&llt, Conj::No, faers.as_mut());

    for j in 0..r.ncols() {
        for i in 0..r.nrows() {
            assert_eq!(
                ours[(i, j)].to_bits(),
                faers[(i, j)].to_bits(),
                "{label}: (A⁻¹R)[({i}, {j})] = {:.17e} from SplitCholesky, {:.17e} from faer's Llt",
                ours[(i, j)],
                faers[(i, j)],
            );
        }
    }
}

#[test]
fn simplicial_fixture_takes_the_simplicial_arm() {
    assert!(
        !faer_factors_supernodally(&tridiagonal(80)),
        "the tridiagonal fixture must pin faer's SIMPLICIAL arm",
    );
}

#[test]
fn supernodal_fixture_takes_the_supernodal_arm() {
    assert!(
        faer_factors_supernodally(&supernodal_banded()),
        "the banded fixture must pin faer's SUPERNODAL arm",
    );
}

#[test]
fn simplicial_fixture_is_permuted_by_a_non_involution() {
    assert!(
        faer_permutation_is_not_an_involution(&tridiagonal(80)),
        "the tridiagonal fixture must be reordered by a permutation whose forward \
         and inverse arrays differ",
    );
}

#[test]
fn supernodal_fixture_is_permuted_by_a_non_involution() {
    assert!(
        faer_permutation_is_not_an_involution(&supernodal_banded()),
        "the banded fixture must be reordered by a permutation whose forward and \
         inverse arrays differ",
    );
}

#[test]
fn simplicial_symmetric_reduction_is_the_identity() {
    assert_symmetric_reduction_is_identity(&tridiagonal(80), "simplicial");
}

#[test]
fn simplicial_halves_compose_to_the_inverse() {
    let a = tridiagonal(80);
    let g = SplitCholesky::try_new(&a).expect("fixture is SPD");
    assert_halves_compose_to_the_inverse(&g, &a, "simplicial");
}

#[test]
fn supernodal_symmetric_reduction_is_the_identity() {
    assert_symmetric_reduction_is_identity(&supernodal_banded(), "supernodal");
}

#[test]
fn supernodal_halves_compose_to_the_inverse() {
    let a = supernodal_banded();
    let g = SplitCholesky::try_new(&a).expect("fixture is SPD");
    assert_halves_compose_to_the_inverse(&g, &a, "supernodal");
}

#[test]
fn simplicial_composed_solve_is_faers_bit_for_bit() {
    assert_composed_solve_is_faers_bit_for_bit(&tridiagonal(80), "simplicial");
}

#[test]
fn supernodal_composed_solve_is_faers_bit_for_bit() {
    assert_composed_solve_is_faers_bit_for_bit(&supernodal_banded(), "supernodal");
}

/// (c) An indefinite matrix is a NUMERIC failure — the same discrimination
/// `sp_cholesky` makes — never a panic and never a resource error.
#[test]
fn indefinite_matrix_is_a_numeric_failure() {
    let n = 10;
    let mut trips = Vec::new();
    for i in 0..n {
        trips.push(Triplet::new(i, i, if i % 2 == 0 { 1.0 } else { -1.0 }));
        if i > 0 {
            trips.push(Triplet::new(i, i - 1, 0.1));
        }
        if i + 1 < n {
            trips.push(Triplet::new(i, i + 1, 0.1));
        }
    }
    let a = SparseRowMat::try_new_from_triplets(n, n, &trips).unwrap();
    match SplitCholesky::try_new(&a) {
        Err(LltError::Numeric(_)) => {}
        Err(other) => panic!("expected LltError::Numeric, got {other:?}"),
        Ok(_) => panic!("an indefinite matrix must not factor"),
    }
}

/// (d) `n()` is the matrix dimension.
#[test]
fn dimension_is_the_matrix_dimension() {
    assert_eq!(SplitCholesky::try_new(&tridiagonal(80)).unwrap().n(), 80);
    assert_eq!(
        SplitCholesky::try_new(&supernodal_banded()).unwrap().n(),
        300
    );
}
