//! `From<GeometryError>` for the query, export and tessellation error types.
//!
//! A kernel resolves every operand through one `GeometryError`-returning
//! lookup and propagates it with `?`. These conversions decide what the
//! caller sees: an unknown handle (`InvalidReference`) becomes the target's
//! `InvalidHandle`, `CorruptHandle` / `ContractViolation` / `KernelFailure`
//! keep their class, and every other `GeometryError` becomes the target's
//! failure variant carrying its cause.

use reify_ir::{ExportError, GeometryError, GeometryHandleId, QueryError, TessError};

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
fn query_error_from_corrupt_handle_keeps_the_class() {
    match QueryError::from(corrupt_handle()) {
        QueryError::CorruptHandle(id) => assert_eq!(id, GeometryHandleId(3)),
        other => panic!("expected QueryError::CorruptHandle(3), got {other:?}"),
    }
}

#[test]
fn query_error_from_contract_violation_keeps_the_class() {
    match QueryError::from(contract_violation()) {
        QueryError::ContractViolation { detail } => assert_eq!(detail, SWEEP_DETAIL),
        other => panic!("expected QueryError::ContractViolation, got {other:?}"),
    }
}

#[test]
fn query_error_from_kernel_failure_keeps_op_and_detail() {
    match QueryError::from(kernel_failure()) {
        QueryError::KernelFailure { op, detail } => {
            assert_eq!(op, FFI_OP);
            assert_eq!(detail, SWEEP_DETAIL);
        }
        other => panic!("expected QueryError::KernelFailure, got {other:?}"),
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
fn export_error_from_corrupt_handle_keeps_the_class() {
    match ExportError::from(corrupt_handle()) {
        ExportError::CorruptHandle(id) => assert_eq!(id, GeometryHandleId(3)),
        other => panic!("expected ExportError::CorruptHandle(3), got {other:?}"),
    }
}

#[test]
fn export_error_from_contract_violation_keeps_the_class() {
    match ExportError::from(contract_violation()) {
        ExportError::ContractViolation { detail } => assert_eq!(detail, SWEEP_DETAIL),
        other => panic!("expected ExportError::ContractViolation, got {other:?}"),
    }
}

#[test]
fn export_error_from_kernel_failure_keeps_op_and_detail() {
    match ExportError::from(kernel_failure()) {
        ExportError::KernelFailure { op, detail } => {
            assert_eq!(op, FFI_OP);
            assert_eq!(detail, SWEEP_DETAIL);
        }
        other => panic!("expected ExportError::KernelFailure, got {other:?}"),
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
fn tess_error_from_corrupt_handle_keeps_the_class() {
    match TessError::from(corrupt_handle()) {
        TessError::CorruptHandle(id) => assert_eq!(id, GeometryHandleId(3)),
        other => panic!("expected TessError::CorruptHandle(3), got {other:?}"),
    }
}

#[test]
fn tess_error_from_contract_violation_keeps_the_class() {
    match TessError::from(contract_violation()) {
        TessError::ContractViolation { detail } => assert_eq!(detail, SWEEP_DETAIL),
        other => panic!("expected TessError::ContractViolation, got {other:?}"),
    }
}

#[test]
fn tess_error_from_kernel_failure_keeps_op_and_detail() {
    match TessError::from(kernel_failure()) {
        TessError::KernelFailure { op, detail } => {
            assert_eq!(op, FFI_OP);
            assert_eq!(detail, SWEEP_DETAIL);
        }
        other => panic!("expected TessError::KernelFailure, got {other:?}"),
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
