//! The contract of the shared FEA harness, `tests/common/fea_harness.rs`,
//! driven through its public functions.

#[path = "common/fea_harness.rs"]
mod fea_harness;

use fea_harness::dedup_bcs;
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
