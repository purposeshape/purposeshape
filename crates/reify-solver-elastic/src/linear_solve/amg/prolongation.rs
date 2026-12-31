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
