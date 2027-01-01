//! Which DOFs of a level become one coarse block: the partition of its DOFs
//! into blocks (a mesh node's DOFs on the finest level, an aggregate's on a
//! coarser one), the graph of strongly coupled blocks, and their aggregation.

use super::csr::Csr;

/// The DOFs of a level grouped into numbered, non-empty blocks.
pub(crate) struct Blocks {
    /// Per DOF: its block.
    of_dof: Vec<u32>,
    /// Block `b`'s DOFs are `dofs[starts[b]..starts[b + 1]]`, ascending.
    starts: Vec<usize>,
    dofs: Vec<u32>,
}

impl Blocks {
    /// One block per node that `dof_node`, the node of each DOF, names, in
    /// node order.
    pub(crate) fn of_nodes(dof_node: &[u32]) -> Self {
        let mut dofs: Vec<u32> = (0..dof_node.len() as u32).collect();
        dofs.sort_by_key(|&dof| dof_node[dof as usize]);
        let mut of_dof = vec![0; dof_node.len()];
        let mut starts = vec![0];
        for (slot, &dof) in dofs.iter().enumerate() {
            let node = |slot: usize| dof_node[dofs[slot] as usize];
            if slot > 0 && node(slot) != node(slot - 1) {
                starts.push(slot);
            }
            of_dof[dof as usize] = starts.len() as u32 - 1;
        }
        if !dofs.is_empty() {
            starts.push(dofs.len());
        }
        Self {
            of_dof,
            starts,
            dofs,
        }
    }

    /// Consecutive runs of DOFs, block `b` of `sizes[b]` DOFs.
    pub(crate) fn of_sizes(sizes: &[usize]) -> Self {
        let mut starts = vec![0];
        let mut of_dof = Vec::new();
        for (block, size) in sizes.iter().enumerate() {
            of_dof.resize(of_dof.len() + size, block as u32);
            starts.push(of_dof.len());
        }
        let dofs = (0..of_dof.len() as u32).collect();
        Self {
            of_dof,
            starts,
            dofs,
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.starts.len() - 1
    }

    /// The block of `dof`.
    pub(crate) fn of_dof(&self, dof: usize) -> usize {
        self.of_dof[dof] as usize
    }

    /// The DOFs of `block`, ascending.
    pub(crate) fn dofs(&self, block: usize) -> impl Iterator<Item = usize> + '_ {
        self.dofs[self.starts[block]..self.starts[block + 1]]
            .iter()
            .map(|&dof| dof as usize)
    }
}

/// Per block: the other blocks it is strongly coupled to, ascending.
pub(crate) struct StrengthGraph {
    starts: Vec<usize>,
    neighbours: Vec<u32>,
}

impl StrengthGraph {
    /// Block `j` is a neighbour of block `i` when
    /// `‖A_ij‖_F ≥ theta·√(‖A_ii‖_F·‖A_jj‖_F)` and `A_ij` is not all zero.
    pub(crate) fn new(a: &Csr, blocks: &Blocks, theta: f64) -> Self {
        let entries = |block: usize| blocks.dofs(block).flat_map(|dof| a.row(dof));
        let diagonal_norms: Vec<f64> = (0..blocks.count())
            .map(|block| {
                entries(block)
                    .filter(|&(col, _)| blocks.of_dof(col) == block)
                    .fold(0.0, |sum, (_, value)| sum + value * value)
                    .sqrt()
            })
            .collect();
        // `sums[j]` belongs to the block `row_of[j]` names, and to no other.
        let mut row_of = vec![usize::MAX; blocks.count()];
        let mut sums = vec![0.0_f64; blocks.count()];
        let mut touched: Vec<u32> = Vec::new();
        let mut starts = vec![0];
        let mut neighbours = Vec::new();
        for i in 0..blocks.count() {
            touched.clear();
            for (col, value) in entries(i) {
                let j = blocks.of_dof(col);
                if j == i {
                    continue;
                }
                if row_of[j] != i {
                    row_of[j] = i;
                    sums[j] = 0.0;
                    touched.push(j as u32);
                }
                sums[j] += value * value;
            }
            touched.sort_unstable();
            neighbours.extend(touched.iter().copied().filter(|&j| {
                let j = j as usize;
                let threshold = theta * (diagonal_norms[i] * diagonal_norms[j]).sqrt();
                sums[j] > 0.0 && sums[j].sqrt() >= threshold
            }));
            starts.push(neighbours.len());
        }
        Self { starts, neighbours }
    }

    fn neighbours(&self, block: usize) -> impl Iterator<Item = usize> + '_ {
        self.neighbours[self.starts[block]..self.starts[block + 1]]
            .iter()
            .map(|&j| j as usize)
    }
}

/// A partition of a level's blocks into aggregates, numbered as they form.
pub(crate) struct Aggregates {
    pub(crate) of_block: Vec<u32>,
    pub(crate) count: usize,
}

impl Aggregates {
    /// Greedy aggregation in block order. A block with no aggregated neighbour
    /// founds an aggregate with all its neighbours. Then each block left over
    /// joins the aggregate of its first neighbour that has one. It has such a
    /// neighbour, or it would have founded an aggregate, so none is left.
    pub(crate) fn new(graph: &StrengthGraph) -> Self {
        const NONE: u32 = u32::MAX;
        let n_blocks = graph.starts.len() - 1;
        let mut founded = vec![NONE; n_blocks];
        let mut count = 0;
        for block in 0..n_blocks {
            if founded[block] == NONE && graph.neighbours(block).all(|j| founded[j] == NONE) {
                founded[block] = count;
                for j in graph.neighbours(block) {
                    founded[j] = count;
                }
                count += 1;
            }
        }
        let of_block = (0..n_blocks)
            .map(|block| {
                std::iter::once(block)
                    .chain(graph.neighbours(block))
                    .map(|j| founded[j])
                    .find(|&aggregate| aggregate != NONE)
                    .expect("a block that founded nothing has an aggregated neighbour")
            })
            .collect();
        Self {
            of_block,
            count: count as usize,
        }
    }
}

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
