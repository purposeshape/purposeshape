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
