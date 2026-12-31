#[cfg(test)]
mod tests {
    use super::super::csr::Csr;
    use super::super::csr::tests::sparse;
    use super::{Aggregates, Blocks, StrengthGraph};

    fn block_dofs(blocks: &Blocks) -> Vec<Vec<usize>> {
        (0..blocks.count())
            .map(|block| blocks.dofs(block).collect())
            .collect()
    }

    fn neighbour_lists(graph: &StrengthGraph) -> Vec<Vec<usize>> {
        (0..graph.starts.len() - 1)
            .map(|block| graph.neighbours(block).collect())
            .collect()
    }

    /// The graph with an edge both ways for each of `edges`.
    fn undirected(n_blocks: usize, edges: &[(u32, u32)]) -> StrengthGraph {
        let mut lists = vec![Vec::new(); n_blocks];
        for &(i, j) in edges {
            lists[i as usize].push(j);
            lists[j as usize].push(i);
        }
        let mut starts = vec![0];
        for list in &mut lists {
            list.sort_unstable();
            starts.push(starts[starts.len() - 1] + list.len());
        }
        StrengthGraph {
            starts,
            neighbours: lists.concat(),
        }
    }

    /// Two nodes of two DOFs: ‖A_00‖_F = 4 and ‖A_11‖_F = 1, so at θ = 0.5
    /// the threshold is 1. The coupling block is `scale·[[0.6, 0], [0, 0.8]]`,
    /// of norm `scale`.
    fn coupled_nodes(scale: f64) -> Csr {
        let (c, d) = (0.6 * scale, 0.8 * scale);
        sparse(&[
            &[2.4, 0.0, c, 0.0],
            &[0.0, 3.2, 0.0, d],
            &[c, 0.0, 0.6, 0.0],
            &[0.0, d, 0.0, 0.8],
        ])
    }

    #[test]
    fn a_neighbour_is_a_block_whose_coupling_norm_reaches_the_threshold() {
        let nodes = Blocks::of_nodes(&[0, 0, 1, 1]);
        let lists =
            |scale| neighbour_lists(&StrengthGraph::new(&coupled_nodes(scale), &nodes, 0.5));
        assert_eq!(lists(1.01), [vec![1], vec![0]]);
        assert_eq!(lists(0.99), [Vec::<usize>::new(), vec![]]);
    }

    #[test]
    fn stored_zeros_couple_nothing_even_at_theta_zero() {
        let a = coupled_nodes(1.0);
        let nodes = Blocks::of_nodes(&[0, 0, 1, 1]);
        let zeroed = Csr::from_rows(4, 4, |i, col_idx, values| {
            for (col, value) in a.row(i) {
                col_idx.push(col as u32);
                values.push(if nodes.of_dof(i) == nodes.of_dof(col) {
                    value
                } else {
                    0.0
                });
            }
        });
        assert_eq!(zeroed.nnz(), a.nnz(), "the zeros are stored");
        let graph = StrengthGraph::new(&zeroed, &nodes, 0.0);
        assert_eq!(neighbour_lists(&graph), [Vec::<usize>::new(), vec![]]);
    }

    #[test]
    fn dofs_are_grouped_by_node_wherever_they_sit() {
        // Node 3 keeps one DOF, node 2 none, and node 1's are not adjacent.
        let blocks = Blocks::of_nodes(&[1, 0, 1, 3, 0]);
        assert_eq!(block_dofs(&blocks), [vec![1, 4], vec![0, 2], vec![3]]);
        let of_dof: Vec<usize> = (0..5).map(|dof| blocks.of_dof(dof)).collect();
        assert_eq!(of_dof, [1, 0, 1, 2, 0]);
    }

    #[test]
    fn coarse_blocks_are_consecutive_runs() {
        let blocks = Blocks::of_sizes(&[2, 1, 3]);
        assert_eq!(block_dofs(&blocks), [vec![0, 1], vec![2], vec![3, 4, 5]]);
        let of_dof: Vec<usize> = (0..6).map(|dof| blocks.of_dof(dof)).collect();
        assert_eq!(of_dof, [0, 0, 1, 2, 2, 2]);
    }

    /// 0 founds {0,1}; 2 has the aggregated neighbour 1; 3 founds {2,3,4}; 5,
    /// next to the aggregated 4, joins it afterwards.
    #[test]
    fn a_path_aggregates_from_its_first_block() {
        let path = undirected(6, &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)]);
        let aggregates = Aggregates::new(&path);
        assert_eq!(aggregates.of_block, [0, 0, 1, 1, 1, 1]);
        assert_eq!(aggregates.count, 2);
    }

    #[test]
    fn isolated_blocks_are_their_own_aggregates() {
        // 2 is the hub of a star on {1, 2, 4}; 0 and 3 are isolated.
        let star = undirected(5, &[(1, 2), (2, 4)]);
        let aggregates = Aggregates::new(&star);
        // 1 founds {1,2}; 4 joins 2's.
        assert_eq!(aggregates.of_block, [0, 1, 1, 2, 1]);
        assert_eq!(aggregates.count, 3);
    }
}
