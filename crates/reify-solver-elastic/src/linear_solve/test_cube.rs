//! The mesh fixture of the seam's unit tests: the unit cube of P1 tets,
//! assembled with E = 1. Integration tests build theirs from
//! `tests/common/fea_harness.rs`, which unit tests cannot import.

use std::num::NonZeroUsize;
use std::ops::ControlFlow;

use faer::sparse::SparseRowMat;

use crate::interpolation::test_meshes::make_box_of_tets;
use crate::{
    AssemblyElement, ElementOrder, ElementStiffness, IsotropicElastic, assemble_stiffness,
    element_stiffness, never_cancel,
};

/// The node coordinates and the unclamped stiffness of the unit cube of
/// `m³` cells. Its first `(m+1)²` nodes are the x = 0 face.
pub(crate) fn free_stiffness(m: usize) -> (Vec<[f64; 3]>, SparseRowMat<usize, f64>) {
    let material = IsotropicElastic {
        youngs_modulus: 1.0,
        poisson_ratio: 0.3,
    };
    let (nodes, conns) = make_box_of_tets(m);
    let stiffness: Vec<ElementStiffness> = conns
        .iter()
        .map(|conn| element_stiffness(ElementOrder::P1, &conn.map(|i| nodes[i]), &material))
        .collect();
    let elements: Vec<AssemblyElement<'_>> = conns
        .iter()
        .zip(&stiffness)
        .enumerate()
        .map(|(id, (conn, k_e))| AssemblyElement::new(id, conn.as_slice(), k_e))
        .collect();
    let ControlFlow::Continue(k) =
        assemble_stiffness(nodes.len(), &elements, NonZeroUsize::MIN, &mut never_cancel);
    (nodes, k)
}
