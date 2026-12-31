#[cfg(test)]
mod tests {
    use super::NearNullspace;
    use crate::linear_solve::test_cube;

    #[test]
    fn a_full_system_enumerates_three_components_per_node() {
        let coords = vec![[0.0, 0.0, 0.0], [1.0, 2.0, 3.0]];
        assert_eq!(
            NearNullspace::of_nodes(coords.clone()),
            NearNullspace {
                dof_node: vec![0, 0, 0, 1, 1, 1],
                dof_component: vec![0, 1, 2, 0, 1, 2],
                node_coords: coords,
            }
        );
    }

    /// A rigid motion strains no P1 tet, so `K·b` is round-off alone. A wrong
    /// rotation sign would leave a strain of order one.
    #[test]
    fn every_rigid_body_motion_is_in_the_null_space_of_a_free_cube() {
        let (coords, k) = test_cube::free_stiffness(3);
        let rows = NearNullspace::of_nodes(coords).rigid_body_rows();
        for mode in 0..6 {
            let mut force = vec![0.0_f64; rows.len()];
            let mut scale = vec![0.0_f64; rows.len()];
            for entry in k.triplet_iter() {
                let term = entry.val * rows[entry.col][mode];
                force[entry.row] += term;
                scale[entry.row] += term.abs();
            }
            let largest = |v: &[f64]| v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
            assert!(largest(&scale) > 0.1, "mode {mode} moves the cube");
            assert!(
                largest(&force) <= 1e-12 * largest(&scale),
                "mode {mode}: |K·b| = {:e} against |K|·|b| = {:e}",
                largest(&force),
                largest(&scale)
            );
        }
    }

    #[test]
    fn a_kept_dof_has_the_row_of_its_own_component() {
        let coords = vec![[0.0, 0.0, 0.0], [2.0, 4.0, 6.0]];
        let full = NearNullspace::of_nodes(coords.clone()).rigid_body_rows();
        let reduced = NearNullspace {
            dof_node: vec![1, 0, 1],
            dof_component: vec![2, 1, 0],
            node_coords: coords,
        };
        assert_eq!(reduced.rigid_body_rows(), [full[5], full[1], full[3]]);
        // Node 1 is at (1, 2, 3) from the centroid.
        assert_eq!(full[5], [0.0, 0.0, 1.0, 2.0, -1.0, 0.0]);
    }
}
