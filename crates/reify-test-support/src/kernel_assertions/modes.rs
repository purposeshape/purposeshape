//! The taxonomy modes of the `GeometryKernel` contract: which error variant
//! a kernel reports, either the strict invalid-handle variants or a
//! kernel-named unsupported error.

use reify_ir::{
    ExportError, ExportFormat, GeometryError, GeometryHandleId, GeometryKernel, GeometryOp,
    GeometryQuery, QueryError, TessError,
};

use super::core::extract_all;

/// Assert the error taxonomy of an all-error kernel: every method returns a
/// specific, kernel-identifying error variant, `extract_edges`/
/// `extract_faces`/`extract_vertices` included.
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
/// [`GeometryKernel::extract_edges`] trait default (inherited by every
/// stub that doesn't implement topology extraction) returns a fixed,
/// kernel-agnostic message ("topology extraction not supported by this
/// kernel") rather than one parameterized by the kernel's identity, so
/// requiring `substr` there would fail every conforming stub that relies
/// on the default.
///
/// Panics naming the offending method on a wrong variant or (for the
/// `substr`-checked methods) a message missing `substr`.
// G-allow: kept for the unsupported mode of assert_kernel_contract! (δ₁ #8959 / δ₂ #8960)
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

/// Assert the REAL-arm dangling-handle taxonomy (the mode-dependent axis
/// for a genuine kernel): the two verified `reify-kernel-occt` mappings —
/// `execute` on an operand it never produced returns
/// `GeometryError::InvalidReference`, and `query` on a handle it never
/// produced returns `QueryError::InvalidHandle`.
///
/// Only these two mappings are asserted (not `export`/`tessellate`
/// variants): θ cannot depend on a kernel crate to observe real OCCT, so
/// pinning unverified variants here risks red-ing ι's real instantiation.
/// See [`assert_all_error_taxonomy`] for the all-error counterpart.
///
/// Panics with the observed variant on mismatch.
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
            "expected Err(GeometryError::InvalidReference(_)) from execute on a dangling handle, got {:?}",
            other
        ),
    }

    match kernel.query(&GeometryQuery::Volume(dangling)) {
        Err(QueryError::InvalidHandle(_)) => {}
        other => panic!(
            "expected Err(QueryError::InvalidHandle(_)) from query on a dangling handle, got {:?}",
            other
        ),
    }
}
