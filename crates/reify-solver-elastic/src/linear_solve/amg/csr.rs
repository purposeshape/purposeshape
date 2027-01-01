//! The AMG tier's compressed-row matrix: rectangular, `u32` columns sorted in
//! every row, and the products its setup needs. Every operation runs
//! sequentially in row order, so it gives the same bits on every run.

use faer::sparse::{SparseColMat, SparseRowMat, SymbolicSparseColMat};

/// Rows of `(column, value)` entries, columns strictly increasing in a row.
pub(crate) struct Csr {
    ncols: usize,
    row_ptr: Vec<usize>,
    col_idx: Vec<u32>,
    values: Vec<f64>,
}

impl Csr {
    /// The matrix whose rows are appended by `fill_row(i, col_idx, values)`,
    /// `i` ascending. Each call must append strictly increasing columns below
    /// `ncols`, a value for each.
    pub(crate) fn from_rows(
        nrows: usize,
        ncols: usize,
        mut fill_row: impl FnMut(usize, &mut Vec<u32>, &mut Vec<f64>),
    ) -> Self {
        assert!(
            u32::try_from(ncols).is_ok(),
            "AMG level of {ncols} columns: column indices must fit in u32"
        );
        let mut row_ptr = Vec::with_capacity(nrows + 1);
        row_ptr.push(0);
        let mut col_idx = Vec::new();
        let mut values = Vec::new();
        for i in 0..nrows {
            fill_row(i, &mut col_idx, &mut values);
            row_ptr.push(col_idx.len());
        }
        Self {
            ncols,
            row_ptr,
            col_idx,
            values,
        }
    }

    /// A copy of the canonical `k` without its stored zeros, except on the
    /// diagonal. A clamped DOF's row is then its diagonal entry alone.
    pub(crate) fn from_canonical(k: &SparseRowMat<usize, f64>) -> Self {
        let (symbolic, stored) = k.parts();
        let (row_ptr, columns) = (symbolic.row_ptr(), symbolic.col_idx());
        Self::from_rows(k.nrows(), k.ncols(), |i, col_idx, values| {
            for slot in row_ptr[i]..row_ptr[i + 1] {
                if stored[slot] != 0.0 || columns[slot] == i {
                    col_idx.push(columns[slot] as u32);
                    values.push(stored[slot]);
                }
            }
        })
    }

    pub(crate) fn nrows(&self) -> usize {
        self.row_ptr.len() - 1
    }

    pub(crate) fn ncols(&self) -> usize {
        self.ncols
    }

    pub(crate) fn nnz(&self) -> usize {
        self.values.len()
    }

    /// The memory its three arrays take.
    pub(crate) fn held_bytes(&self) -> u64 {
        (size_of_val(&self.row_ptr[..])
            + size_of_val(&self.col_idx[..])
            + size_of_val(&self.values[..])) as u64
    }

    /// Row `i`'s stored entries, columns ascending.
    pub(crate) fn row(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let slots = self.row_ptr[i]..self.row_ptr[i + 1];
        self.col_idx[slots.clone()]
            .iter()
            .zip(&self.values[slots])
            .map(|(&col, &value)| (col as usize, value))
    }

    /// `y ← A·x`.
    pub(crate) fn mul_vec(&self, x: &[f64], y: &mut [f64]) {
        for (i, y) in y.iter_mut().enumerate() {
            *y = self
                .row(i)
                .fold(0.0, |sum, (col, value)| sum + value * x[col]);
        }
    }

    pub(crate) fn transpose(&self) -> Self {
        let nrows = self.nrows();
        assert!(
            u32::try_from(nrows).is_ok(),
            "AMG level of {nrows} rows: row indices must fit in u32"
        );
        let mut row_ptr = vec![0; self.ncols + 1];
        for &col in &self.col_idx {
            row_ptr[col as usize + 1] += 1;
        }
        for col in 0..self.ncols {
            row_ptr[col + 1] += row_ptr[col];
        }
        let mut next = row_ptr.clone();
        let mut col_idx = vec![0; self.nnz()];
        let mut values = vec![0.0; self.nnz()];
        for i in 0..nrows {
            for (col, value) in self.row(i) {
                col_idx[next[col]] = i as u32;
                values[next[col]] = value;
                next[col] += 1;
            }
        }
        Self {
            ncols: nrows,
            row_ptr,
            col_idx,
            values,
        }
    }

    /// `A·b`, by Gustavson's row-wise algorithm.
    pub(crate) fn product(&self, b: &Self) -> Self {
        assert_eq!(self.ncols, b.nrows(), "Csr::product: inner sizes differ");
        // `sums[col]` belongs to the row `row_of[col]` names, and to no other.
        let mut row_of = vec![usize::MAX; b.ncols];
        let mut sums = vec![0.0; b.ncols];
        let mut touched: Vec<u32> = Vec::new();
        Self::from_rows(self.nrows(), b.ncols, |i, col_idx, values| {
            touched.clear();
            for (inner, left) in self.row(i) {
                for (col, right) in b.row(inner) {
                    if row_of[col] == i {
                        sums[col] += left * right;
                    } else {
                        row_of[col] = i;
                        sums[col] = left * right;
                        touched.push(col as u32);
                    }
                }
            }
            touched.sort_unstable();
            for &col in &touched {
                col_idx.push(col);
                values.push(sums[col as usize]);
            }
        })
    }

    /// `A − diag(weights)·b`, for `b` of the same shape.
    pub(crate) fn sub_scaled_rows(&self, b: &Self, weights: &[f64]) -> Self {
        assert_eq!(
            (self.nrows(), self.ncols),
            (b.nrows(), b.ncols),
            "Csr::sub_scaled_rows: shapes differ"
        );
        Self::from_rows(self.nrows(), self.ncols, |i, col_idx, values| {
            let (mut left, mut right) = (self.row(i).peekable(), b.row(i).peekable());
            loop {
                let col = match (left.peek(), right.peek()) {
                    (Some(&(l, _)), Some(&(r, _))) => l.min(r),
                    (Some(&(col, _)), None) | (None, Some(&(col, _))) => col,
                    (None, None) => break,
                };
                let minuend = left.next_if(|&(l, _)| l == col).map_or(0.0, |(_, v)| v);
                let subtrahend = right.next_if(|&(r, _)| r == col).map_or(0.0, |(_, v)| v);
                col_idx.push(col as u32);
                values.push(minuend - weights[i] * subtrahend);
            }
        })
    }

    /// The same matrix in the column-major form a factorisation reads.
    pub(crate) fn to_col_major(&self) -> SparseColMat<usize, f64> {
        let columns = self.transpose();
        let row_idx = columns.col_idx.iter().map(|&row| row as usize).collect();
        SparseColMat::new(
            SymbolicSparseColMat::new_checked(
                self.nrows(),
                self.ncols,
                columns.row_ptr,
                None,
                row_idx,
            ),
            columns.values,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use faer::sparse::{SparseRowMat, Triplet};

    use super::Csr;

    /// The `Csr` storing the non-zero entries of `dense`, row by row.
    pub(crate) fn sparse(dense: &[&[f64]]) -> Csr {
        Csr::from_rows(dense.len(), dense[0].len(), |i, col_idx, values| {
            for (j, &value) in dense[i].iter().enumerate() {
                if value != 0.0 {
                    col_idx.push(j as u32);
                    values.push(value);
                }
            }
        })
    }

    pub(crate) fn dense(a: &Csr) -> Vec<Vec<f64>> {
        (0..a.nrows())
            .map(|i| {
                let mut row = vec![0.0; a.ncols()];
                for (col, value) in a.row(i) {
                    row[col] = value;
                }
                row
            })
            .collect()
    }

    fn assert_columns_sorted(a: &Csr) {
        for i in 0..a.nrows() {
            let columns: Vec<usize> = a.row(i).map(|(col, _)| col).collect();
            assert!(columns.is_sorted_by(|l, r| l < r), "row {i}: {columns:?}");
        }
    }

    fn a() -> Csr {
        sparse(&[
            &[1.0, 0.0, 2.0, 0.0],
            &[0.0, 3.0, 0.0, -1.0],
            &[4.0, 0.0, 0.0, 5.0],
        ])
    }

    #[test]
    fn products_agree_with_dense_arithmetic() {
        // Row 0 of A reads row 2 of B, whose columns interleave with row 0's.
        let b = sparse(&[&[0.0, 7.0], &[1.0, 1.0], &[-2.0, 3.0], &[2.0, 0.0]]);
        let product = a().product(&b);
        assert_eq!(dense(&product), [[-4.0, 13.0], [1.0, 3.0], [10.0, 28.0]]);
        assert_columns_sorted(&product);

        let mut y = [0.0; 3];
        a().mul_vec(&[1.0, 2.0, 3.0, 4.0], &mut y);
        assert_eq!(y, [7.0, 2.0, 24.0]);
    }

    #[test]
    fn the_transpose_swaps_rows_and_columns() {
        let transposed = a().transpose();
        assert_eq!(
            dense(&transposed),
            [
                [1.0, 0.0, 4.0],
                [0.0, 3.0, 0.0],
                [2.0, 0.0, 0.0],
                [0.0, -1.0, 5.0]
            ]
        );
        assert_columns_sorted(&transposed);
        assert_eq!(dense(&transposed.transpose()), dense(&a()));
    }

    #[test]
    fn scaled_rows_are_subtracted_on_the_union_of_both_patterns() {
        let b = sparse(&[
            &[1.0, 1.0, 0.0, 0.0],
            &[0.0, 0.0, 2.0, 2.0],
            &[0.0, 0.0, 0.0, 1.0],
        ]);
        let difference = a().sub_scaled_rows(&b, &[2.0, 0.5, 0.0]);
        assert_eq!(
            dense(&difference),
            [
                [-1.0, -2.0, 2.0, 0.0],
                [0.0, 3.0, -1.0, -2.0],
                [4.0, 0.0, 0.0, 5.0]
            ]
        );
        assert_columns_sorted(&difference);
    }

    #[test]
    fn a_copy_of_k_drops_stored_zeros_and_keeps_the_diagonal() {
        let entries = [
            (0, 0, 2.0),
            (0, 1, 0.0),
            (1, 0, -0.0),
            (1, 1, 0.0),
            (1, 2, 3.0),
            (2, 2, 1.0),
        ];
        let k = SparseRowMat::try_new_from_triplets(
            3,
            3,
            &entries.map(|(i, j, value)| Triplet::new(i, j, value)),
        )
        .unwrap();
        let copy = Csr::from_canonical(&k);
        let rows: Vec<Vec<(usize, f64)>> = (0..3).map(|i| copy.row(i).collect()).collect();
        assert_eq!(
            rows,
            [vec![(0, 2.0)], vec![(1, 0.0), (2, 3.0)], vec![(2, 1.0)]]
        );
    }

    #[test]
    fn the_column_major_form_stores_the_same_entries() {
        let square = sparse(&[&[4.0, 1.0, 0.0], &[1.0, 3.0, -2.0], &[0.0, -2.0, 5.0]]);
        let entries: Vec<(usize, usize, f64)> = square
            .to_col_major()
            .triplet_iter()
            .map(|t| (t.row, t.col, *t.val))
            .collect();
        assert_eq!(
            entries,
            [
                (0, 0, 4.0),
                (1, 0, 1.0),
                (0, 1, 1.0),
                (1, 1, 3.0),
                (2, 1, -2.0),
                (1, 2, -2.0),
                (2, 2, 5.0)
            ]
        );
    }
}
