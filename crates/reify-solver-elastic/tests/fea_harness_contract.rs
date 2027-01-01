//! The contract of the shared FEA harness, `tests/common/fea_harness.rs`,
//! driven through its public functions.

#[path = "common/fea_harness.rs"]
mod fea_harness;

use fea_harness::{BrickGrid, dedup_bcs};
use reify_solver_elastic::DirichletBc;

fn bc(dof: usize, value: f64) -> DirichletBc {
    DirichletBc { dof, value }
}

#[test]
#[should_panic(expected = "dedup_bcs: conflicting values at DOF 4")]
fn dedup_bcs_panics_on_a_conflicting_duplicate() {
    dedup_bcs(&mut vec![bc(4, 0.0), bc(1, 2.0), bc(4, 1.0)]);
}

#[test]
fn dedup_bcs_sorts_and_drops_agreeing_duplicates() {
    let mut bcs = vec![bc(4, 0.5), bc(1, 2.0), bc(4, 0.5)];
    dedup_bcs(&mut bcs);
    let kept: Vec<(usize, f64)> = bcs.iter().map(|bc| (bc.dof, bc.value)).collect();
    assert_eq!(kept, [(1, 2.0), (4, 0.5)]);
}

/// Every axis has its own cell count and spacing, so a swapped axis shows.
#[test]
fn brick_grid_node_ids_address_the_nodes_of_its_mesh() {
    let grid = BrickGrid { nx: 2, ny: 3, nz: 4, lx: 1.0, ly: 6.0, lz: 20.0 };
    let (nodes, tets) = grid.p1_mesh();
    assert_eq!(nodes.len(), 3 * 4 * 5);
    assert_eq!(nodes.len(), grid.n_nodes());
    assert_eq!(tets.len(), 6 * (2 * 3 * 4));
    for k in 0..=4 {
        for j in 0..=3 {
            for i in 0..=2 {
                assert_eq!(
                    nodes[grid.node_id(i, j, k)],
                    [0.5 * i as f64, 2.0 * j as f64, 5.0 * k as f64],
                    "node ({i},{j},{k})",
                );
            }
        }
    }
}
