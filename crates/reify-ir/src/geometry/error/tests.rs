use super::*;

#[test]
fn geometry_error_mesh_contract_violation_display_and_from_mesh_violation() {
    let counts = MeshViolationCounts {
        reversed_edges: 3,
        open_edges: 3,
        ..Default::default()
    };
    let witness = MeshWitness::Edge { u: 0, v: 1 };
    let violation = MeshContractViolation {
        invariant: MeshInvariant::ConsistentWinding,
        counts,
        witness,
    };

    let occt_error = GeometryError::MeshContractViolation {
        kernel: "occt",
        invariant: violation.invariant,
        counts: violation.counts,
        witness: violation.witness,
    };
    let rendered = occt_error.to_string();
    assert!(
        rendered.contains("occt"),
        "Display must name the kernel: {rendered}"
    );
    assert!(
        rendered.contains("ConsistentWinding"),
        "Display must name the invariant: {rendered}"
    );
    assert!(
        rendered.contains('3'),
        "Display must include the violation counts: {rendered}"
    );

    match GeometryError::from_mesh_violation("manifold", violation) {
        GeometryError::MeshContractViolation {
            kernel,
            invariant,
            counts: bridged_counts,
            witness: bridged_witness,
        } => {
            assert_eq!(kernel, "manifold");
            assert_eq!(invariant, MeshInvariant::ConsistentWinding);
            assert_eq!(bridged_counts, counts);
            assert_eq!(bridged_witness, witness);
        }
        other => panic!("expected MeshContractViolation, got {other:?}"),
    }
}

const FFI_OP: &str = "make_pipe_with_history";
const SWEEP_DETAIL: &str = "profile could not be swept along the spine";

#[test]
fn kernel_failure_display_is_detail_and_op_is_debug_only() {
    let e = GeometryError::KernelFailure {
        op: FFI_OP.into(),
        detail: SWEEP_DETAIL.into(),
    };
    let rendered = e.to_string();
    assert!(
        rendered.contains(SWEEP_DETAIL),
        "Display must carry the user-facing detail: {rendered}"
    );
    assert!(
        !rendered.contains(FFI_OP),
        "Display must not show the kernel-side op: {rendered}"
    );
    let debugged = format!("{e:?}");
    assert!(
        debugged.contains(FFI_OP),
        "Debug must keep the kernel-side op: {debugged}"
    );
}

#[test]
fn contract_violation_display_carries_detail() {
    let e = GeometryError::ContractViolation {
        detail: SWEEP_DETAIL.into(),
    };
    let rendered = e.to_string();
    assert!(
        rendered.contains(SWEEP_DETAIL),
        "Display must carry the user-facing detail: {rendered}"
    );
}

#[test]
fn corrupt_handle_display_names_the_handle_and_differs_from_invalid_reference() {
    let id = GeometryHandleId(3);
    let corrupt = GeometryError::CorruptHandle(id).to_string();
    assert!(
        corrupt.contains(&format!("{id:?}")),
        "Display must name the handle: {corrupt}"
    );
    assert_ne!(
        corrupt,
        GeometryError::InvalidReference(id).to_string(),
        "a corrupt handle must not read as an unknown one"
    );
}

#[test]
fn kernel_failure_and_contract_violation_render_distinct_classes() {
    let kernel_failure = GeometryError::KernelFailure {
        op: FFI_OP.into(),
        detail: SWEEP_DETAIL.into(),
    }
    .to_string();
    let contract_violation = GeometryError::ContractViolation {
        detail: SWEEP_DETAIL.into(),
    }
    .to_string();
    assert_ne!(
        kernel_failure, contract_violation,
        "the error class must survive into the user text"
    );
}

#[test]
fn cancelled_displays_as_a_cancellation() {
    let text = GeometryError::Cancelled.to_string();
    assert!(
        text.contains("cancel"),
        "a cancelled op must say so, got {text:?}"
    );
}

#[test]
fn a_cancel_is_handed_back_not_split_off_as_a_kernel_fault() {
    assert!(matches!(
        KernelFault::try_from(GeometryError::Cancelled),
        Err(GeometryError::Cancelled)
    ));
}
