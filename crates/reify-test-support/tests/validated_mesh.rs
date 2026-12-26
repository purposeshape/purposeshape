//! `reify_test_support::validated`, the test fixtures' single mesh-contract
//! mint (tol 0.0, `MeshContractMode::Enforce`): a valid mesh comes back as a
//! waiver-free witness of the same buffers, and a mesh the contract refuses
//! panics naming the violated obligation.

use reify_test_support::mesh_fixtures::open_triangle_mesh;
use reify_test_support::{minimal_valid_mesh, validated};

#[test]
fn validated_returns_a_waiver_free_witness_of_the_same_buffers() {
    let input = minimal_valid_mesh(false);
    let vm = validated(input.clone());

    assert_eq!(vm.mesh().vertices, input.vertices);
    assert_eq!(vm.mesh().indices, input.indices);
    assert!(
        vm.waiver().is_none(),
        "an Enforce mint never carries a waiver, got {:?}",
        vm.waiver()
    );
    assert_eq!(vm.tol(), 0.0);
}

#[test]
#[should_panic(expected = "Closed")]
fn validated_panics_naming_the_violation_of_an_open_triangle() {
    let _ = validated(open_triangle_mesh());
}
