//! The representation-neutral core of the `GeometryKernel` contract: the
//! checks every kernel must pass, whatever it represents geometry as.

// Used by the public `assert_*` helper fns below. The exported macros
// (`assert_kernel_contract!`'s generators) use
// fully-qualified `::reify_ir::` paths instead, since macro-generated code
// expands in the caller's scope.
use reify_ir::{ExportFormat, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, QueryError};

/// Assert the `query_many` length invariant documented on
/// [`::reify_ir::GeometryKernel::query_many`]: the output length must
/// track the input length, and a single-element batch must agree with
/// the equivalent [`GeometryKernel::query`] call.
///
/// Panics with a descriptive message if any of the following fail:
/// - `query_many(&[])` returns `Ok(v)` with `v.is_empty()`.
/// - `query_many` on a homogeneous 2-element `Volume` batch, when `probe`
///   is a handle the per-element `Volume` query succeeds on, returns
///   `Ok(v)` with `v.len() == 2` — a conforming kernel's `query_many`
///   must not error on a batch it would accept element-by-element. The
///   batch intentionally repeats a single query kind (`Volume`) instead
///   of mixing in `SurfaceArea`, so this is exercised for any kernel that
///   supports at least one query kind, independent of whether it has
///   wired up `SurfaceArea`. `Err(_)` is only tolerated when `probe` is
///   itself invalid (e.g. a dangling probe on an all-error kernel, where
///   every query errors).
/// - `query_many` on a 1-element input is `Debug`-equal to the
///   corresponding single `query` call (both `Err` with the same debug
///   representation, or both `Ok` with the same single value). Debug
///   representations are compared rather than `==` because neither
///   `Value` nor `QueryError` derive `PartialEq` (both derive only
///   `Debug, Clone`, and `QueryError` is `#[non_exhaustive]`); this
///   relies on their derived `Debug` output being deterministic and
///   content-complete.
pub fn assert_query_many_length_invariant<K: GeometryKernel + ?Sized>(
    kernel: &K,
    probe: GeometryHandleId,
) {
    match kernel.query_many(&[]) {
        Ok(v) if v.is_empty() => {}
        other => panic!(
            "query_many(&[]) must return Ok(v) with v.is_empty(), got {:?}",
            other
        ),
    }

    // Determine whether `probe` is a handle this kernel considers valid
    // by observing the per-element `query` outcome for the query kind
    // used in the batch below. `volume_result` is also reused for the
    // single-vs-many agreement check further down, rather than issuing a
    // second, redundant `query` call for the same input.
    let volume_result = kernel.query(&GeometryQuery::Volume(probe));
    let probe_queries_succeed = volume_result.is_ok();

    // Homogeneous batch (both elements the same query kind) so the length
    // invariant is exercised for any kernel that supports at least
    // `Volume`, independent of `SurfaceArea` support — the invariant
    // itself has no dependency on batch heterogeneity.
    let two = [GeometryQuery::Volume(probe), GeometryQuery::Volume(probe)];
    match kernel.query_many(&two) {
        Ok(v) if v.len() == two.len() => {}
        // Only tolerated when the probe itself is invalid: callers always
        // pass a probe the kernel considers canonical for its mode (a
        // dangling id for an all-error kernel, a freshly-executed handle for
        // the REAL arm), so unconditionally accepting `Err(_)` here would let
        // a kernel that unexpectedly errors on a valid batch pass this
        // check unexercised.
        Err(_) if !probe_queries_succeed => {}
        other => panic!(
            "query_many on {} queries must return {}, got {:?}",
            two.len(),
            if probe_queries_succeed {
                "Ok(v) with v.len() == queries.len(), since the per-element Volume query on probe succeeds"
            } else {
                "Err(_) or Ok(v) with v.len() == queries.len()"
            },
            other
        ),
    }

    let many_result = kernel.query_many(&[GeometryQuery::Volume(probe)]);
    let many_desc = match &many_result {
        Ok(v) if v.len() == 1 => format!("Ok({:?})", v[0]),
        Ok(v) => format!("Ok(<wrong length {}>: {:?})", v.len(), v),
        Err(e) => format!("Err({:?})", e),
    };
    let single_desc = match &volume_result {
        Ok(v) => format!("Ok({:?})", v),
        Err(e) => format!("Err({:?})", e),
    };
    assert_eq!(
        many_desc, single_desc,
        "query_many(&[q]) must agree with query(&q): query_many gave {:?}, query gave {:?}",
        many_result, volume_result
    );
}

/// Calls `extract_edges`/`extract_faces`/`extract_vertices` on `handle`
/// and pairs each result with a `&'static str` label. The single point of
/// edit for a fourth extractor: [`assert_extract_determinism`],
/// [`super::brep::assert_extract_succeeds`], and
/// [`super::modes::assert_all_error_taxonomy`] all iterate over this
/// instead of repeating a near-identical edges/faces/vertices block each.
pub(super) fn extract_all<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    handle: GeometryHandleId,
) -> [(&'static str, Result<Vec<GeometryHandleId>, QueryError>); 3] {
    [
        ("extract_edges", kernel.extract_edges(handle)),
        ("extract_faces", kernel.extract_faces(handle)),
        ("extract_vertices", kernel.extract_vertices(handle)),
    ]
}

/// Assert that `extract_edges`/`extract_faces`/`extract_vertices` are
/// idempotent per parent handle: calling the same extractor twice on the
/// same `handle` must yield the same observable result (both `Err` with
/// the same debug representation, or both `Ok` with the same id `Vec`).
///
/// This mirrors the real-OCCT contract (`reify-kernel-occt`'s
/// `extract_edges` doc: "a second call with the same `handle` returns the
/// same handle list as the first call"), which the v0.2 selector
/// vocabulary's `adjacent_to_face` relies on.
///
/// The two calls are compared via `format!("{:?}", _)` rather than `==`:
/// the `Ok` side (`Vec<GeometryHandleId>`) does implement `PartialEq`,
/// but `QueryError` derives only `Debug, Clone` (and is
/// `#[non_exhaustive]`), so `Result<Vec<GeometryHandleId>, QueryError>`
/// has no `PartialEq` impl as a whole. Debug-string equality compares
/// both arms uniformly, relying on the derived `Debug` output being
/// deterministic and content-complete.
///
/// Panics naming the offending method on divergence.
pub fn assert_extract_determinism<K: GeometryKernel + ?Sized>(kernel: &mut K, handle: GeometryHandleId) {
    let first = extract_all(kernel, handle);
    let second = extract_all(kernel, handle);
    for ((name, r1), (_, r2)) in first.into_iter().zip(second) {
        assert_eq!(
            format!("{:?}", r1),
            format!("{:?}", r2),
            "{} must be idempotent per handle: first call {:?}, second call {:?}",
            name,
            r1,
            r2
        );
    }
}

/// Assert that a never-created ("dangling") handle is rejected with an
/// `Err(_)` by every method that takes a handle as input — `execute`
/// (embedded as an operand), `query`, `export`, and `tessellate`. A
/// conforming kernel must never silently succeed (`Ok`) on a handle it
/// never produced via a prior `execute` call.
///
/// This is the shared, mode-independent axis of the contract: both a
/// STUB kernel (everything errors) and a REAL kernel (only invalid input
/// errors) must reject a dangling handle — they differ only in which
/// error *variant* they report (see [`super::modes::assert_all_error_taxonomy`] and
/// [`super::modes::assert_dangling_reference_taxonomy`] for the mode-specific variant
/// checks).
///
/// Panics naming the offending method if it returns `Ok` for `dangling`.
pub fn assert_dangling_handle_is_err<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    dangling: GeometryHandleId,
) {
    match kernel.execute(&GeometryOp::Union {
        left: dangling,
        right: dangling,
    }) {
        Err(_) => {}
        Ok(handle) => panic!(
            "execute on a dangling handle {:?} must return Err(_), got Ok({:?})",
            dangling, handle
        ),
    }

    match kernel.query(&GeometryQuery::Volume(dangling)) {
        Err(_) => {}
        Ok(value) => panic!(
            "query on a dangling handle {:?} must return Err(_), got Ok({:?})",
            dangling, value
        ),
    }

    match kernel.export(dangling, ExportFormat::Step, &mut Vec::new()) {
        Err(_) => {}
        Ok(()) => panic!(
            "export on a dangling handle {:?} must return Err(_), got Ok(())",
            dangling
        ),
    }

    match kernel.tessellate(dangling, 0.1) {
        Err(_) => {}
        Ok(mesh) => panic!(
            "tessellate on a dangling handle {:?} must return Err(_), got Ok({:?})",
            dangling, mesh
        ),
    }
}

/// Body of [`assert_kernel_contract!`]'s `Send + Sync` +
/// `Box<dyn GeometryKernel>` upcast test, parameterised by the generated
/// fn's name. Not part of the public API; use [`assert_kernel_contract!`]
/// instead.
#[doc(hidden)]
#[macro_export]
macro_rules! __kernel_contract_send_sync_and_box_upcast_test {
    ($test_name:ident, $factory:expr) => {
        /// Compile-time `Send + Sync` pin and `Box<dyn GeometryKernel>` upcast.
        #[test]
        fn $test_name() {
            fn assert_send_sync<T: ::core::marker::Send + ::core::marker::Sync>(_: &T) {}
            let kernel = ($factory)();
            assert_send_sync(&kernel);
            let _boxed: ::std::boxed::Box<dyn ::reify_ir::GeometryKernel> =
                ::std::boxed::Box::new(kernel);
        }
    };
}

/// Body of [`assert_kernel_contract!`]'s [`assert_dangling_handle_is_err`]
/// wiring, parameterised by the generated fn's name. Not part of the public
/// API; use [`assert_kernel_contract!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! __kernel_contract_dangling_handle_is_err_test {
    ($test_name:ident, $factory:expr) => {
        /// See [`$crate::kernel_assertions::core::assert_dangling_handle_is_err`].
        #[test]
        fn $test_name() {
            let mut kernel = ($factory)();
            $crate::kernel_assertions::core::assert_dangling_handle_is_err(
                &mut kernel,
                ::reify_ir::GeometryHandleId(u64::MAX),
            );
        }
    };
}
