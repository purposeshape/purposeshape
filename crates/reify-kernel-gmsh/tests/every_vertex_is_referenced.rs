//! Every vertex a gmsh mesher in this crate returns is named by one of its
//! elements.
//!
//! An unreferenced vertex is an FEA node that no element couples, so its row
//! of the assembled stiffness matrix is all zero. Each test here drives one
//! mesher through its public entry point and checks its output's element
//! indices cover every vertex. #12559 found every mesher returning each
//! boundary node once per entity whose closure holds it, the earlier copies
//! referenced by nothing.
//!
//! Each producer takes `GMSH_LOCK` itself and no test reads gmsh's state
//! between calls, so the tests need no ordering mutex of their own.

mod common;
// The shared uniform size field. Declared by `#[path]`; see its module doc.
#[path = "common/size_field.rs"]
mod size_field;

use reify_ir::{ElementOrderTag, GeometryHandleId, VolumeMesh, VolumeMeshing};
use reify_kernel_gmsh::{
    GmshKernel, MeshingOptions, SizeSpec, mesh_plane_2d, refine_volume_with_size_field,
    run_mesh_topological,
};
use reify_test_support::mesh_fixtures::{tessellated_box_body, unit_cube_mesh};
use reify_test_support::validated;

use common::subdivided_unit_cube_surface;
use size_field::uniform_unit_cube_size_field;

const ORDERS: [ElementOrderTag; 2] = [ElementOrderTag::P1, ElementOrderTag::P2];

/// Panic, naming `label`, unless every vertex index below `vertex_count` is
/// named by `element_indices`, each of which must itself be below
/// `vertex_count`.
fn assert_every_vertex_referenced(label: &str, vertex_count: usize, element_indices: &[u32]) {
    let mut referenced = vec![false; vertex_count];
    for &index in element_indices {
        let index = index as usize;
        assert!(
            index < vertex_count,
            "{label}: element index {index} is out of range for {vertex_count} vertices",
        );
        referenced[index] = true;
    }
    let unreferenced: Vec<usize> = referenced
        .iter()
        .enumerate()
        .filter(|(_, is_referenced)| !**is_referenced)
        .map(|(index, _)| index)
        .collect();
    assert!(
        unreferenced.is_empty(),
        "{label}: {} of {vertex_count} vertices are named by no element; the first are {:?}",
        unreferenced.len(),
        &unreferenced[..unreferenced.len().min(8)],
    );
}

/// [`assert_every_vertex_referenced`] over a tet [`VolumeMesh`].
fn assert_every_tet_vertex_referenced(label: &str, vm: &VolumeMesh) {
    let tet_indices = vm
        .tet_indices()
        .unwrap_or_else(|| panic!("{label}: the volume mesh must carry tet indices"));
    assert_every_vertex_referenced(label, vm.vertices.len() / 3, tet_indices);
}

fn deterministic_options() -> MeshingOptions {
    MeshingOptions {
        deterministic: true,
        ..Default::default()
    }
}

#[test]
fn mesh_to_volume_references_every_vertex() {
    let cube = unit_cube_mesh();
    for order in ORDERS {
        let vm = GmshKernel::new()
            .mesh_to_volume(&cube, &deterministic_options(), order)
            .unwrap_or_else(|e| panic!("{order:?} mesh_to_volume must succeed: {e:?}"));
        assert_every_tet_vertex_referenced(&format!("mesh_to_volume {order:?}"), &vm);
    }
}

#[test]
fn refine_volume_with_size_field_references_every_vertex() {
    let cube = unit_cube_mesh();
    let field = uniform_unit_cube_size_field(0.25);
    for order in ORDERS {
        let vm = refine_volume_with_size_field(&cube, &field, &deterministic_options(), order)
            .unwrap_or_else(|e| {
                panic!("{order:?} refine_volume_with_size_field must succeed: {e:?}")
            });
        assert_every_tet_vertex_referenced(
            &format!("refine_volume_with_size_field {order:?}"),
            &vm,
        );
    }
}

#[test]
fn attributed_producer_references_every_vertex() {
    let surface = subdivided_unit_cube_surface();
    let anchors: Vec<(GeometryHandleId, [f64; 3])> = vec![
        (GeometryHandleId(101), [0.0, 0.0, -0.5]),
        (GeometryHandleId(102), [0.0, 0.0, 0.5]),
        (GeometryHandleId(103), [0.0, -0.5, 0.0]),
        (GeometryHandleId(104), [0.0, 0.5, 0.0]),
        (GeometryHandleId(105), [-0.5, 0.0, 0.0]),
        (GeometryHandleId(106), [0.5, 0.0, 0.0]),
    ];
    for order in ORDERS {
        let vm = GmshKernel::new()
            .mesh_surface_to_volume_attributed(&validated(surface.clone()), order, &anchors, 0.3)
            .unwrap_or_else(|e| {
                panic!("{order:?} mesh_surface_to_volume_attributed must succeed: {e:?}")
            });
        assert_every_tet_vertex_referenced(
            &format!("mesh_surface_to_volume_attributed {order:?}"),
            &vm,
        );
    }
}

#[test]
fn run_mesh_topological_references_every_vertex() {
    let body = tessellated_box_body(1.0, 1.0, 1.0);
    let cases = [
        (0.1, ElementOrderTag::P1),
        (0.25, ElementOrderTag::P1),
        (0.25, ElementOrderTag::P2),
    ];
    for (h, order) in cases {
        let (vm, _, _) = run_mesh_topological(&body, SizeSpec::Uniform { h }, order, u64::MAX)
            .unwrap_or_else(|e| {
                panic!("{order:?} run_mesh_topological at h {h} must succeed: {e:?}")
            });
        assert_every_tet_vertex_referenced(
            &format!("run_mesh_topological {order:?} at h {h}"),
            &vm,
        );
    }
}

#[test]
fn mesh_plane_2d_references_every_vertex() {
    let outer = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]];
    for recombine in [false, true] {
        let result = mesh_plane_2d(&outer, &[], Some(0.5), recombine, true).unwrap_or_else(|e| {
            panic!("mesh_plane_2d (recombine {recombine}) must succeed: {e:?}")
        });
        let elements: Vec<u32> = result
            .triangle_indices
            .iter()
            .chain(&result.quad_indices)
            .copied()
            .collect();
        assert_every_vertex_referenced(
            &format!("mesh_plane_2d (recombine {recombine})"),
            result.vertices_xy.len() / 2,
            &elements,
        );
    }
}
