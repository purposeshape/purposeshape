//! The taxonomy modes of the `GeometryKernel` contract: which error variant
//! a kernel reports, either the strict invalid-handle variants or a
//! kernel-named unsupported error.

use reify_ir::{
    ExportError, ExportFormat, GeometryError, GeometryHandleId, GeometryKernel, GeometryOp,
    GeometryQuery, QueryError, TessError,
};

use super::core::extract_all;

/// Assert the unsupported taxonomy of a kernel that refuses every
/// operation: every method returns a specific, kernel-identifying error
/// variant, `extract_edges`/`extract_faces`/`extract_vertices` included.
///
/// | Method | Required variant | `substr` check |
/// |--------|-------------------|----------------|
/// | `execute` (Union/Difference/Intersection) | `GeometryError::OperationFailed` | yes |
/// | `query` (Volume) | `QueryError::QueryFailed` | yes |
/// | `export` (Step) | `ExportError::FormatError` | yes |
/// | `tessellate` | `TessError::TessellationFailed` | yes |
/// | `extract_edges`/`extract_faces`/`extract_vertices` | `QueryError::QueryFailed` | no |
///
/// `extract_*` is checked for variant only, not `substr`: the
/// [`GeometryKernel::extract_edges`] trait default, which a kernel without
/// topology extraction keeps, returns a fixed, kernel-agnostic message
/// ("topology extraction not supported by this kernel") rather than one
/// naming the kernel, so requiring `substr` there would fail every
/// conforming kernel that keeps the default.
///
/// Panics naming the offending method on a wrong variant or (for the
/// `substr`-checked methods) a message missing `substr`.
pub fn assert_all_error_taxonomy<K: GeometryKernel + ?Sized>(kernel: &mut K, substr: &str) {
    let ops = [
        GeometryOp::Union {
            left: GeometryHandleId(1),
            right: GeometryHandleId(2),
        },
        GeometryOp::Difference {
            left: GeometryHandleId(1),
            right: GeometryHandleId(2),
        },
        GeometryOp::Intersection {
            left: GeometryHandleId(1),
            right: GeometryHandleId(2),
        },
    ];
    for op in &ops {
        match kernel.execute(op) {
            Err(GeometryError::OperationFailed(msg)) => {
                assert!(
                    msg.contains(substr),
                    "execute error message must contain {:?} for op {:?}, got: {:?}",
                    substr,
                    op,
                    msg
                );
            }
            other => panic!(
                "expected Err(GeometryError::OperationFailed(_)) for op {:?}, got {:?}",
                op, other
            ),
        }
    }

    match kernel.query(&GeometryQuery::Volume(GeometryHandleId(1))) {
        Err(QueryError::QueryFailed(msg)) => {
            assert!(
                msg.contains(substr),
                "query error message must contain {:?}, got: {:?}",
                substr,
                msg
            );
        }
        other => panic!(
            "expected Err(QueryError::QueryFailed(_)) from query, got {:?}",
            other
        ),
    }

    match kernel.export(GeometryHandleId(1), ExportFormat::Step, &mut Vec::new()) {
        Err(ExportError::FormatError(msg)) => {
            assert!(
                msg.contains(substr),
                "export error message must contain {:?}, got: {:?}",
                substr,
                msg
            );
        }
        other => panic!(
            "expected Err(ExportError::FormatError(_)) from export, got {:?}",
            other
        ),
    }

    match kernel.tessellate(GeometryHandleId(1), 0.1) {
        Err(TessError::TessellationFailed(msg)) => {
            assert!(
                msg.contains(substr),
                "tessellate error message must contain {:?}, got: {:?}",
                substr,
                msg
            );
        }
        other => panic!(
            "expected Err(TessError::TessellationFailed(_)) from tessellate, got {:?}",
            other
        ),
    }

    for (name, result) in extract_all(kernel, GeometryHandleId(1)) {
        match result {
            Err(QueryError::QueryFailed(_)) => {}
            other => panic!(
                "expected Err(QueryError::QueryFailed(_)) from {}, got {:?}",
                name, other
            ),
        }
    }
}

/// Assert the strict dangling-handle taxonomy: each of the four
/// handle-taking methods reports its own error enum's invalid-handle
/// variant for a handle the kernel never minted — `execute` (on a `Union`
/// operand) `GeometryError::InvalidReference`, `query`
/// `QueryError::InvalidHandle`, `export` `ExportError::InvalidHandle` and
/// `tessellate` `TessError::InvalidHandle`. Only the variant is matched,
/// not the id it carries. See [`assert_all_error_taxonomy`] for the
/// unsupported-mode counterpart.
///
/// Panics naming the method, the required variant, `dangling` and the
/// observed value on mismatch.
pub fn assert_dangling_reference_taxonomy<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    dangling: GeometryHandleId,
) {
    match kernel.execute(&GeometryOp::Union {
        left: dangling,
        right: dangling,
    }) {
        Err(GeometryError::InvalidReference(_)) => {}
        other => panic!(
            "expected Err(GeometryError::InvalidReference(_)) from execute on a dangling handle {dangling:?}, got {other:?}"
        ),
    }

    match kernel.query(&GeometryQuery::Volume(dangling)) {
        Err(QueryError::InvalidHandle(_)) => {}
        other => panic!(
            "expected Err(QueryError::InvalidHandle(_)) from query on a dangling handle {dangling:?}, got {other:?}"
        ),
    }

    match kernel.export(dangling, ExportFormat::Step, &mut Vec::new()) {
        Err(ExportError::InvalidHandle(_)) => {}
        other => panic!(
            "expected Err(ExportError::InvalidHandle(_)) from export on a dangling handle {dangling:?}, got {other:?}"
        ),
    }

    match kernel.tessellate(dangling, 0.1) {
        Err(TessError::InvalidHandle(_)) => {}
        other => panic!(
            "expected Err(TessError::InvalidHandle(_)) from tessellate on a dangling handle {dangling:?}, got {other:?}"
        ),
    }
}

/// Body of [`crate::assert_kernel_contract!`]'s strict-taxonomy test,
/// parameterised by the generated fn's name. Not part of the public API;
/// use [`crate::assert_kernel_contract!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! __kernel_contract_strict_taxonomy_test {
    ($test_name:ident, $factory:expr) => {
        /// See [`$crate::kernel_assertions::modes::assert_dangling_reference_taxonomy`].
        #[test]
        fn $test_name() {
            let mut kernel = ($factory)();
            $crate::kernel_assertions::modes::assert_dangling_reference_taxonomy(
                &mut kernel,
                $crate::kernel_assertions::core::DANGLING_HANDLE,
            );
        }
    };
}

/// Body of [`crate::assert_kernel_contract!`]'s unsupported-taxonomy test,
/// parameterised by the generated fn's name. Not part of the public API;
/// use [`crate::assert_kernel_contract!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! __kernel_contract_unsupported_test {
    ($test_name:ident, $factory:expr, $substr:expr) => {
        /// See [`$crate::kernel_assertions::modes::assert_all_error_taxonomy`].
        #[test]
        fn $test_name() {
            let mut kernel = ($factory)();
            $crate::kernel_assertions::modes::assert_all_error_taxonomy(&mut kernel, $substr);
        }
    };
}
