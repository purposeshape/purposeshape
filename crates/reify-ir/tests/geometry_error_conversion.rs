//! `From<GeometryError>` for the query, export and tessellation error types.
//!
//! A kernel resolves every operand through one `GeometryError`-returning
//! lookup and propagates it with `?`. These conversions decide what the
//! caller sees: an unknown handle (`InvalidReference`) becomes the target's
//! `InvalidHandle`, `CorruptHandle` / `ContractViolation` / `KernelFailure`
//! keep their class as one shared `KernelFault` (split off a `GeometryError`
//! by `KernelFault::try_from`, turned back into one by `GeometryError::from`),
//! and every other `GeometryError` becomes the target's failure variant
//! carrying its cause.
//!
//! Also the sibling sources of those targets: a bare `KernelFault` nests as
//! `Kernel(fault)`, a `TessError` keeps its handle and kernel structure, and
//! an `std::io::Error` becomes an export `IoError`.

use reify_ir::{ExportError, GeometryError, GeometryHandleId, KernelFault, QueryError, TessError};

fn unknown_handle() -> GeometryError {
    GeometryError::InvalidReference(GeometryHandleId(7))
}

fn corrupted_handle_cause() -> String {
    "shape handle GeometryHandleId(3) wraps null/empty topology (IsNull)".to_string()
}

fn init_failure() -> GeometryError {
    GeometryError::InitFailed("boom".into())
}

#[test]
fn query_error_from_unknown_handle_is_invalid_handle() {
    match QueryError::from(unknown_handle()) {
        QueryError::InvalidHandle(id) => assert_eq!(id, GeometryHandleId(7)),
        other => panic!("expected QueryError::InvalidHandle(7), got {other:?}"),
    }
}

#[test]
fn query_error_from_operation_failed_keeps_the_cause_verbatim() {
    let cause = corrupted_handle_cause();
    match QueryError::from(GeometryError::OperationFailed(cause.clone())) {
        QueryError::QueryFailed(m) => assert_eq!(m, cause),
        other => panic!("expected QueryError::QueryFailed(cause), got {other:?}"),
    }
}

#[test]
fn query_error_from_init_failed_is_a_failure_carrying_its_display() {
    let expected = init_failure().to_string();
    match QueryError::from(init_failure()) {
        QueryError::QueryFailed(m) => assert_eq!(m, expected),
        other => panic!("expected QueryError::QueryFailed, got {other:?}"),
    }
}

#[test]
fn export_error_from_unknown_handle_is_invalid_handle() {
    match ExportError::from(unknown_handle()) {
        ExportError::InvalidHandle(id) => assert_eq!(id, GeometryHandleId(7)),
        other => panic!("expected ExportError::InvalidHandle(7), got {other:?}"),
    }
}

#[test]
fn export_error_from_operation_failed_keeps_the_cause_verbatim() {
    let cause = corrupted_handle_cause();
    match ExportError::from(GeometryError::OperationFailed(cause.clone())) {
        ExportError::FormatError(m) => assert_eq!(m, cause),
        other => panic!("expected ExportError::FormatError(cause), got {other:?}"),
    }
}

#[test]
fn export_error_from_init_failed_is_a_failure_carrying_its_display() {
    let expected = init_failure().to_string();
    match ExportError::from(init_failure()) {
        ExportError::FormatError(m) => assert_eq!(m, expected),
        other => panic!("expected ExportError::FormatError, got {other:?}"),
    }
}

#[test]
fn tess_error_from_unknown_handle_is_invalid_handle() {
    match TessError::from(unknown_handle()) {
        TessError::InvalidHandle(id) => assert_eq!(id, GeometryHandleId(7)),
        other => panic!("expected TessError::InvalidHandle(7), got {other:?}"),
    }
}

#[test]
fn tess_error_from_operation_failed_keeps_the_cause_verbatim() {
    let cause = corrupted_handle_cause();
    match TessError::from(GeometryError::OperationFailed(cause.clone())) {
        TessError::TessellationFailed(m) => assert_eq!(m, cause),
        other => panic!("expected TessError::TessellationFailed(cause), got {other:?}"),
    }
}

#[test]
fn tess_error_from_init_failed_is_a_failure_carrying_its_display() {
    let expected = init_failure().to_string();
    match TessError::from(init_failure()) {
        TessError::TessellationFailed(m) => assert_eq!(m, expected),
        other => panic!("expected TessError::TessellationFailed, got {other:?}"),
    }
}

const FFI_OP: &str = "make_pipe_with_history";
const SWEEP_DETAIL: &str = "profile could not be swept along the spine";

fn corrupt_handle() -> GeometryError {
    GeometryError::CorruptHandle(GeometryHandleId(3))
}

fn contract_violation() -> GeometryError {
    GeometryError::ContractViolation {
        detail: SWEEP_DETAIL.into(),
    }
}

fn kernel_failure() -> GeometryError {
    GeometryError::KernelFailure {
        op: FFI_OP.into(),
        detail: SWEEP_DETAIL.into(),
    }
}

fn corrupt_handle_fault() -> KernelFault {
    KernelFault::CorruptHandle(GeometryHandleId(3))
}

fn contract_violation_fault() -> KernelFault {
    KernelFault::ContractViolation {
        detail: SWEEP_DETAIL.into(),
    }
}

fn kernel_failure_fault() -> KernelFault {
    KernelFault::KernelFailure {
        op: FFI_OP.into(),
        detail: SWEEP_DETAIL.into(),
    }
}

fn kernel_faults() -> [KernelFault; 3] {
    [
        corrupt_handle_fault(),
        contract_violation_fault(),
        kernel_failure_fault(),
    ]
}

fn geometry_errors_with_their_kernel_faults() -> [(GeometryError, KernelFault); 3] {
    [
        (corrupt_handle(), corrupt_handle_fault()),
        (contract_violation(), contract_violation_fault()),
        (kernel_failure(), kernel_failure_fault()),
    ]
}

#[test]
fn geometry_error_from_kernel_fault_is_the_namesake_flat_variant() {
    fn is_corrupt_handle(e: &GeometryError) -> bool {
        matches!(e, GeometryError::CorruptHandle(id) if *id == GeometryHandleId(3))
    }
    fn is_contract_violation(e: &GeometryError) -> bool {
        matches!(e, GeometryError::ContractViolation { detail } if detail == SWEEP_DETAIL)
    }
    fn is_kernel_failure(e: &GeometryError) -> bool {
        matches!(
            e,
            GeometryError::KernelFailure { op, detail } if op == FFI_OP && detail == SWEEP_DETAIL
        )
    }

    let corrupt = GeometryError::from(corrupt_handle_fault());
    assert!(is_corrupt_handle(&corrupt), "got {corrupt:?}");
    let violation = GeometryError::from(contract_violation_fault());
    assert!(is_contract_violation(&violation), "got {violation:?}");
    let failure = GeometryError::from(kernel_failure_fault());
    assert!(is_kernel_failure(&failure), "got {failure:?}");
}

#[test]
fn kernel_fault_round_trips_through_geometry_error() {
    for fault in kernel_faults() {
        match KernelFault::try_from(GeometryError::from(fault.clone())) {
            Ok(back) => assert_eq!(back, fault),
            Err(e) => panic!("expected Ok({fault:?}), got Err({e:?})"),
        }
    }
}

#[test]
fn kernel_fault_try_from_hands_back_non_fault_errors_unchanged() {
    match KernelFault::try_from(unknown_handle()) {
        Err(GeometryError::InvalidReference(id)) => assert_eq!(id, GeometryHandleId(7)),
        other => panic!("expected Err(InvalidReference(7)), got {other:?}"),
    }

    let cause = corrupted_handle_cause();
    match KernelFault::try_from(GeometryError::OperationFailed(cause.clone())) {
        Err(GeometryError::OperationFailed(m)) => assert_eq!(m, cause),
        other => panic!("expected Err(OperationFailed(cause)), got {other:?}"),
    }
}

#[test]
fn kernel_fault_display_is_the_flat_geometry_error_display() {
    for fault in kernel_faults() {
        assert_eq!(
            fault.to_string(),
            GeometryError::from(fault.clone()).to_string()
        );
    }
    let debug = format!("{:?}", kernel_failure_fault());
    assert!(debug.contains(FFI_OP), "Debug must keep the op: {debug}");
}

#[test]
fn each_target_names_its_own_site_in_a_kernel_fault_display() {
    for (error, fault) in geometry_errors_with_their_kernel_faults() {
        let site_less = fault.to_string();
        let query = QueryError::from(error.clone()).to_string();
        let export = ExportError::from(error.clone()).to_string();
        let tess = TessError::from(error).to_string();
        for rendered in [&query, &export, &tess] {
            assert_ne!(*rendered, site_less, "the target must add its site");
        }
        assert_ne!(query, export, "query and export sites must differ");
        assert_ne!(query, tess, "query and tessellation sites must differ");
        assert_ne!(export, tess, "export and tessellation sites must differ");
    }
}

fn assert_kernel_failure_display_is_detail_not_op(rendered: String) {
    assert!(
        rendered.contains(SWEEP_DETAIL),
        "Display must carry the detail: {rendered}"
    );
    assert!(
        !rendered.contains(FFI_OP),
        "Display must not show the kernel-side op: {rendered}"
    );
}

fn assert_contract_violation_display_carries_detail(rendered: String) {
    assert!(
        rendered.contains(SWEEP_DETAIL),
        "Display must carry the detail: {rendered}"
    );
}

fn assert_corrupt_handle_display_names_the_handle_not_as_unknown(
    rendered: String,
    unknown_handle_rendered: String,
) {
    assert!(
        rendered.contains(&format!("{:?}", GeometryHandleId(3))),
        "Display must name the handle: {rendered}"
    );
    assert_ne!(
        rendered, unknown_handle_rendered,
        "a corrupt handle must not read as an unknown one"
    );
}

#[test]
fn query_error_from_a_kernel_fault_is_kernel_with_the_same_fault() {
    for (error, expected) in geometry_errors_with_their_kernel_faults() {
        match QueryError::from(error) {
            QueryError::Kernel(fault) => assert_eq!(fault, expected),
            other => panic!("expected QueryError::Kernel(..), got {other:?}"),
        }
    }
}

#[test]
fn query_error_kernel_failure_display_is_detail_not_op() {
    assert_kernel_failure_display_is_detail_not_op(QueryError::from(kernel_failure()).to_string());
}

#[test]
fn query_error_contract_violation_display_carries_detail() {
    assert_contract_violation_display_carries_detail(
        QueryError::from(contract_violation()).to_string(),
    );
}

#[test]
fn query_error_corrupt_handle_display_names_the_handle_not_as_unknown() {
    assert_corrupt_handle_display_names_the_handle_not_as_unknown(
        QueryError::from(corrupt_handle()).to_string(),
        QueryError::InvalidHandle(GeometryHandleId(3)).to_string(),
    );
}

#[test]
fn export_error_from_a_kernel_fault_is_kernel_with_the_same_fault() {
    for (error, expected) in geometry_errors_with_their_kernel_faults() {
        match ExportError::from(error) {
            ExportError::Kernel(fault) => assert_eq!(fault, expected),
            other => panic!("expected ExportError::Kernel(..), got {other:?}"),
        }
    }
}

#[test]
fn export_error_kernel_failure_display_is_detail_not_op() {
    assert_kernel_failure_display_is_detail_not_op(ExportError::from(kernel_failure()).to_string());
}

#[test]
fn export_error_contract_violation_display_carries_detail() {
    assert_contract_violation_display_carries_detail(
        ExportError::from(contract_violation()).to_string(),
    );
}

#[test]
fn export_error_corrupt_handle_display_names_the_handle_not_as_unknown() {
    assert_corrupt_handle_display_names_the_handle_not_as_unknown(
        ExportError::from(corrupt_handle()).to_string(),
        ExportError::InvalidHandle(GeometryHandleId(3)).to_string(),
    );
}

#[test]
fn tess_error_from_a_kernel_fault_is_kernel_with_the_same_fault() {
    for (error, expected) in geometry_errors_with_their_kernel_faults() {
        match TessError::from(error) {
            TessError::Kernel(fault) => assert_eq!(fault, expected),
            other => panic!("expected TessError::Kernel(..), got {other:?}"),
        }
    }
}

#[test]
fn tess_error_kernel_failure_display_is_detail_not_op() {
    assert_kernel_failure_display_is_detail_not_op(TessError::from(kernel_failure()).to_string());
}

#[test]
fn tess_error_contract_violation_display_carries_detail() {
    assert_contract_violation_display_carries_detail(
        TessError::from(contract_violation()).to_string(),
    );
}

#[test]
fn tess_error_corrupt_handle_display_names_the_handle_not_as_unknown() {
    assert_corrupt_handle_display_names_the_handle_not_as_unknown(
        TessError::from(corrupt_handle()).to_string(),
        TessError::InvalidHandle(GeometryHandleId(3)).to_string(),
    );
}

#[test]
fn query_error_from_kernel_fault_is_kernel_with_that_fault() {
    for fault in kernel_faults() {
        match QueryError::from(fault.clone()) {
            QueryError::Kernel(nested) => assert_eq!(nested, fault),
            other => panic!("expected QueryError::Kernel({fault:?}), got {other:?}"),
        }
    }
}

#[test]
fn export_error_from_kernel_fault_is_kernel_with_that_fault() {
    for fault in kernel_faults() {
        match ExportError::from(fault.clone()) {
            ExportError::Kernel(nested) => assert_eq!(nested, fault),
            other => panic!("expected ExportError::Kernel({fault:?}), got {other:?}"),
        }
    }
}

#[test]
fn tess_error_from_kernel_fault_is_kernel_with_that_fault() {
    for fault in kernel_faults() {
        match TessError::from(fault.clone()) {
            TessError::Kernel(nested) => assert_eq!(nested, fault),
            other => panic!("expected TessError::Kernel({fault:?}), got {other:?}"),
        }
    }
}

fn tessellation_failure() -> TessError {
    TessError::TessellationFailed("mesher produced no triangles".into())
}

#[test]
fn query_error_from_tess_error_keeps_handle_and_kernel_structure() {
    match QueryError::from(TessError::InvalidHandle(GeometryHandleId(7))) {
        QueryError::InvalidHandle(id) => assert_eq!(id, GeometryHandleId(7)),
        other => panic!("expected QueryError::InvalidHandle(7), got {other:?}"),
    }
    for fault in kernel_faults() {
        match QueryError::from(TessError::Kernel(fault.clone())) {
            QueryError::Kernel(nested) => assert_eq!(nested, fault),
            other => panic!("expected QueryError::Kernel({fault:?}), got {other:?}"),
        }
    }
}

#[test]
fn query_error_from_tessellation_failed_carries_the_tess_display() {
    let expected = tessellation_failure().to_string();
    match QueryError::from(tessellation_failure()) {
        QueryError::QueryFailed(m) => assert_eq!(m, expected),
        other => panic!("expected QueryError::QueryFailed(tess display), got {other:?}"),
    }
}

#[test]
fn export_error_from_tess_error_keeps_handle_and_kernel_structure() {
    match ExportError::from(TessError::InvalidHandle(GeometryHandleId(7))) {
        ExportError::InvalidHandle(id) => assert_eq!(id, GeometryHandleId(7)),
        other => panic!("expected ExportError::InvalidHandle(7), got {other:?}"),
    }
    for fault in kernel_faults() {
        match ExportError::from(TessError::Kernel(fault.clone())) {
            ExportError::Kernel(nested) => assert_eq!(nested, fault),
            other => panic!("expected ExportError::Kernel({fault:?}), got {other:?}"),
        }
    }
}

#[test]
fn export_error_from_tessellation_failed_carries_the_tess_display() {
    let expected = tessellation_failure().to_string();
    match ExportError::from(tessellation_failure()) {
        ExportError::FormatError(m) => assert_eq!(m, expected),
        other => panic!("expected ExportError::FormatError(tess display), got {other:?}"),
    }
}

#[test]
fn export_error_from_io_error_is_io_error_carrying_its_display() {
    let sink_refused = || std::io::Error::other("sink refused");
    let expected = sink_refused().to_string();
    match ExportError::from(sink_refused()) {
        ExportError::IoError(m) => assert_eq!(m, expected),
        other => panic!("expected ExportError::IoError(io display), got {other:?}"),
    }
}
