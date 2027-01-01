//! The map from a coarse level's unknowns to a level's: it reproduces the
//! rigid-body motions exactly on every aggregate, then is smoothed so that
//! the coarse basis functions cost little energy.

use super::aggregation::{Aggregates, Blocks};
use super::csr::Csr;
use crate::vector_kernels::{dot, norm2_squared};

/// A near-nullspace column counts on an aggregate only when more than this
/// fraction of its norm there is independent of the columns before it.
const RANK_TOLERANCE: f64 = 1e-6;

/// Power iterations behind the estimate of `ρ(D⁻¹A)`.
const POWER_STEPS: usize = 30;

/// The power iteration approaches `ρ` from below; this covers the rest.
const RADIUS_SAFETY: f64 = 1.05;

/// Damping of the prolongator smoother, over the spectral radius.
const SMOOTHER_NUMERATOR: f64 = 4.0 / 3.0;

/// The prolongator before smoothing, and what the coarse level inherits.
pub(crate) struct Tentative {
    pub(crate) prolongator: Csr,
    /// The coarse DOFs, one block per aggregate.
    pub(crate) coarse_blocks: Blocks,
    /// The near-nullspace on the coarse DOFs: `prolongator` maps it back to
    /// the fine one.
    pub(crate) coarse_near_nullspace: Vec<[f64; 6]>,
}

impl Tentative {
    /// On each aggregate, an orthonormal basis of what `near_nullspace`, one
    /// row per DOF, spans there. An aggregate gets as many coarse DOFs as that
    /// has dimensions: 6, or fewer when its nodes are too few to tell the
    /// motions apart.
    pub(crate) fn new(
        blocks: &Blocks,
        aggregates: &Aggregates,
        near_nullspace: &[[f64; 6]],
    ) -> Self {
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); aggregates.count];
        for block in 0..blocks.count() {
            members[aggregates.of_block[block] as usize].extend(blocks.dofs(block));
        }
        let mut sizes = Vec::with_capacity(aggregates.count);
        let mut coarse_near_nullspace = Vec::new();
        // Per DOF: its row of its aggregate's basis, and that basis's first
        // coarse DOF.
        let mut basis_row: Vec<Vec<f64>> = vec![Vec::new(); near_nullspace.len()];
        let mut first_coarse_dof = vec![0; near_nullspace.len()];
        for dofs in &members {
            let motions: [Vec<f64>; 6] =
                std::array::from_fn(|j| dofs.iter().map(|&dof| near_nullspace[dof][j]).collect());
            let basis = orthonormal_basis(&motions);
            let first = coarse_near_nullspace.len();
            for (row, &dof) in dofs.iter().enumerate() {
                basis_row[dof] = basis.iter().map(|column| column[row]).collect();
                first_coarse_dof[dof] = first;
            }
            for column in &basis {
                coarse_near_nullspace.push(std::array::from_fn(|j| dot(column, &motions[j])));
            }
            sizes.push(basis.len());
        }
        let n_coarse = coarse_near_nullspace.len();
        let prolongator = Csr::from_rows(near_nullspace.len(), n_coarse, |dof, col_idx, values| {
            let first = first_coarse_dof[dof] as u32;
            col_idx.extend(first..first + basis_row[dof].len() as u32);
            values.extend(&basis_row[dof]);
        });
        Self {
            prolongator,
            coarse_blocks: Blocks::of_sizes(&sizes),
            coarse_near_nullspace,
        }
    }
}

/// An orthonormal basis of the span of `columns`, by modified Gram–Schmidt
/// applied twice. Dependent columns, by [`RANK_TOLERANCE`], add nothing.
fn orthonormal_basis(columns: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let mut basis: Vec<Vec<f64>> = Vec::with_capacity(columns.len());
    for column in columns {
        let original_norm = norm2_squared(column).sqrt();
        let mut rest = column.clone();
        for _ in 0..2 {
            for unit in &basis {
                let component = dot(unit, &rest);
                for (r, u) in rest.iter_mut().zip(unit) {
                    *r -= component * u;
                }
            }
        }
        let rest_norm = norm2_squared(&rest).sqrt();
        if rest_norm > RANK_TOLERANCE * original_norm {
            for r in &mut rest {
                *r /= rest_norm;
            }
            basis.push(rest);
        }
    }
    basis
}

/// `(I − ω·D⁻¹·A)·prolongator` with `ω = 4/(3ρ)`, `ρ` the estimated
/// `ρ(D⁻¹A)` and `D` the diagonal of `a`, given inverted. A row of `a` that is
/// uncoupled, as a clamped DOF's is, keeps its row of `prolongator`.
pub(crate) fn smoothed(a: &Csr, inv_diag: &[f64], prolongator: &Csr) -> Csr {
    let radius = RADIUS_SAFETY * spectral_radius_estimate(a, inv_diag);
    let omega = SMOOTHER_NUMERATOR / radius;
    let weights: Vec<f64> = (0..a.nrows())
        .map(|i| {
            if a.row(i).any(|(col, value)| col != i && value != 0.0) {
                omega * inv_diag[i]
            } else {
                0.0
            }
        })
        .collect();
    prolongator.sub_scaled_rows(&a.product(prolongator), &weights)
}

/// A lower estimate of `ρ(D⁻¹A)` by power iteration from a fixed vector.
fn spectral_radius_estimate(a: &Csr, inv_diag: &[f64]) -> f64 {
    let mut x: Vec<f64> = (0..a.nrows())
        .map(|i| 1.0 + ((i * 2_654_435_761) % 1000) as f64 / 1000.0)
        .collect();
    let mut y = vec![0.0; a.nrows()];
    let mut radius = 1.0;
    for _ in 0..POWER_STEPS {
        let norm = norm2_squared(&x).sqrt();
        for x in &mut x {
            *x /= norm;
        }
        a.mul_vec(&x, &mut y);
        for (y, inv) in y.iter_mut().zip(inv_diag) {
            *y *= inv;
        }
        radius = norm2_squared(&y).sqrt();
        std::mem::swap(&mut x, &mut y);
    }
    radius
}

#[cfg(test)]
mod tests {
    use super::super::aggregation::{Aggregates, Blocks};
    use super::super::csr::tests::{dense, sparse};
    use super::{Tentative, smoothed};
    use crate::interpolation::test_meshes::make_box_of_tets;
    use crate::linear_solve::NearNullspace;

    fn assert_close(actual: f64, expected: f64, bound: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= bound,
            "{what}: {actual:e} against {expected:e}, over {bound:e}"
        );
    }

    /// The 27 nodes of a 2×2×2-cell cube in aggregates of `of_node(i)`, and
    /// their rigid-body rows.
    fn cube(count: usize, of_node: impl Fn(u32) -> u32) -> (Tentative, Vec<[f64; 6]>) {
        let (nodes, _) = make_box_of_tets(2);
        let near_nullspace = NearNullspace::of_nodes(nodes);
        let aggregates = Aggregates {
            of_block: (0..27).map(of_node).collect(),
            count,
        };
        let rows = near_nullspace.rigid_body_rows();
        let blocks = Blocks::of_nodes(&near_nullspace.dof_node);
        (Tentative::new(&blocks, &aggregates, &rows), rows)
    }

    #[test]
    fn the_tentative_columns_are_orthonormal_and_reproduce_the_rigid_motions() {
        // Three aggregates that interleave: every third node.
        let (tentative, rows) = cube(3, |node| node % 3);
        let p = &tentative.prolongator;
        assert_eq!((p.nrows(), p.ncols()), (81, 18));

        for (i, row) in dense(&p.transpose().product(p)).iter().enumerate() {
            for (j, &value) in row.iter().enumerate() {
                let identity = if i == j { 1.0 } else { 0.0 };
                assert_close(value, identity, 1e-12, &format!("(PᵀP)[{i}][{j}]"));
            }
        }

        let largest = rows.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
        for mode in 0..6 {
            let coarse: Vec<f64> = tentative
                .coarse_near_nullspace
                .iter()
                .map(|row| row[mode])
                .collect();
            let mut fine = vec![0.0; 81];
            p.mul_vec(&coarse, &mut fine);
            for (dof, value) in fine.iter().enumerate() {
                let what = format!("mode {mode} at DOF {dof}");
                assert_close(*value, rows[dof][mode], 1e-12 * largest, &what);
            }
        }
    }

    /// One node tells the three translations apart. Two leave out only the
    /// rotation about the line through them.
    #[test]
    fn an_aggregate_gets_one_coarse_dof_per_motion_its_nodes_tell_apart() {
        // Nodes 0; 1 and 2; and the 24 others.
        let (tentative, _) = cube(3, |node| match node {
            0 => 0,
            1 | 2 => 1,
            _ => 2,
        });
        let sizes: Vec<usize> = (0..3)
            .map(|block| tentative.coarse_blocks.dofs(block).count())
            .collect();
        assert_eq!(sizes, [3, 5, 6]);
        assert_eq!(tentative.coarse_near_nullspace.len(), 14);
    }

    #[test]
    fn smoothing_leaves_an_uncoupled_row_as_it_was() {
        // Row 0 is uncoupled. Row 3's only coupling is a stored zero.
        let a = sparse(&[
            &[5.0, 0.0, 0.0, 0.0],
            &[0.0, 2.0, -1.0, 0.0],
            &[0.0, -1.0, 2.0, 0.0],
            &[0.0, 0.0, 0.0, 7.0],
        ]);
        let stored_zero = super::Csr::from_rows(4, 4, |i, col_idx, values| {
            if i == 3 {
                col_idx.push(0);
                values.push(0.0);
            }
            for (col, value) in a.row(i) {
                col_idx.push(col as u32);
                values.push(value);
            }
        });
        let half = 0.5_f64.sqrt();
        let p = sparse(&[&[half, 0.0], &[0.0, half], &[0.0, half], &[half, 0.0]]);
        let smooth = dense(&smoothed(&stored_zero, &[0.2, 0.5, 0.5, 1.0 / 7.0], &p));
        assert_eq!(smooth[0], [half, 0.0]);
        assert_eq!(smooth[3], [half, 0.0]);
        for row in [1, 2] {
            assert!(
                0.0 < smooth[row][1] && smooth[row][1] < half,
                "row {row}: {:?}",
                smooth[row]
            );
        }
    }
}
