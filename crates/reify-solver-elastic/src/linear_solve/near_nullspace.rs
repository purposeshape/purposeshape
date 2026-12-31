//! What the seam knows of the mesh behind a stiffness: the node and the
//! displacement component of every DOF. From it the seam builds the six
//! rigid-body motions, which an elastic stiffness barely resists (PRD
//! `docs/prds/v0_6/elastic-static-solver-performance.md` §4 S15).

/// Per DOF of a system, the node it belongs to and its displacement
/// component; and where the nodes are. The DOFs of one node need be neither
/// complete nor adjacent, so a system may leave constrained ones out.
#[derive(Debug, Clone, PartialEq)]
pub struct NearNullspace {
    /// Per DOF: its node, an index into `node_coords`.
    pub dof_node: Vec<u32>,
    /// Per DOF: its component, 0 for x, 1 for y, 2 for z.
    pub dof_component: Vec<u8>,
    pub node_coords: Vec<[f64; 3]>,
}

impl NearNullspace {
    /// Of a full system on `node_coords`: DOF `3·node + axis` is component
    /// `axis` of `node`.
    ///
    /// # Panics
    /// If there are more than `u32::MAX` nodes.
    pub fn of_nodes(node_coords: Vec<[f64; 3]>) -> Self {
        let n_nodes = u32::try_from(node_coords.len()).expect("node indices fit in u32");
        Self {
            dof_node: (0..n_nodes).flat_map(|node| [node; 3]).collect(),
            dof_component: (0..n_nodes).flat_map(|_| [0, 1, 2]).collect(),
            node_coords,
        }
    }

    /// One row per DOF: its displacement in each of the six rigid-body
    /// motions, three translations then three rotations about the centroid of
    /// `node_coords`.
    pub(crate) fn rigid_body_rows(&self) -> Vec<[f64; 6]> {
        let count = self.node_coords.len() as f64;
        let mut centroid = [0.0; 3];
        for coords in &self.node_coords {
            for (c, x) in centroid.iter_mut().zip(coords) {
                *c += x / count;
            }
        }
        self.dof_node
            .iter()
            .zip(&self.dof_component)
            .map(|(&node, &component)| {
                let at = self.node_coords[node as usize];
                let [x, y, z]: [f64; 3] = std::array::from_fn(|axis| at[axis] - centroid[axis]);
                match component {
                    0 => [1.0, 0.0, 0.0, 0.0, z, -y],
                    1 => [0.0, 1.0, 0.0, -z, 0.0, x],
                    _ => [0.0, 0.0, 1.0, y, -x, 0.0],
                }
            })
            .collect()
    }
}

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
