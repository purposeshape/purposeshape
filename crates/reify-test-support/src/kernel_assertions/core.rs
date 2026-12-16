//! The representation-neutral core of the `GeometryKernel` contract: the
//! checks every kernel must pass, whatever it represents geometry as.

// Used by the public `assert_*` helper fns below. The exported macros
// (`assert_kernel_contract!`'s generators) use
// fully-qualified `::reify_ir::` paths instead, since macro-generated code
// expands in the caller's scope.
use reify_ir::kernel_calls;
use reify_ir::{
    ExportFormat, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp,
    GeometryQuery, QueryError,
};

/// The one never-minted handle id every contract check passes as a
/// dangling handle, and the subject of a `fixture = none` core suite's
/// probe and extract checks.
pub const DANGLING_HANDLE: GeometryHandleId = GeometryHandleId(u64::MAX);

/// Run `fixture` on `kernel` and return the id of the handle it minted.
///
/// `label` names the fixture in the caller's own words (`"fixture"` for
/// the `core;` arm, `"valid_op"` for `real;`), so a failure names what the
/// caller wrote.
///
/// Panics if the fixture fails: every fixture-driven core check needs a
/// live handle, so a failing fixture is reported here rather than as a
/// confusing failure of whichever check ran first.
pub fn mint_fixture_handle<K: GeometryKernel + ?Sized>(
    kernel: &mut K,
    label: &str,
    fixture: impl FnOnce(&mut K) -> Result<GeometryHandle, GeometryError>,
) -> GeometryHandleId {
    match fixture(kernel) {
        Ok(handle) => handle.id,
        Err(e) => panic!("{label} must mint a live handle on a fresh kernel, got Err({e:?})"),
    }
}

/// Assert that `probe`, a query on a fixture-minted handle, answers `Ok`.
///
/// [`assert_query_many_length_invariant`] tolerates a batch `Err` when the
/// probe itself errs, so a probe the kernel does not answer would leave
/// that check vacuous. This makes "the kernel answers the probe" a checked
/// precondition of a fixture-driven suite.
pub fn assert_fixture_answers_probe<K: GeometryKernel + ?Sized>(kernel: &K, probe: &GeometryQuery) {
    if let Err(e) = kernel.query(probe) {
        panic!("probe query {probe:?} must answer Ok on the fixture handle, got Err({e:?})");
    }
}

/// Assert the `query_many` length invariant documented on
/// [`::reify_ir::GeometryKernel::query_many`]: the output length must
/// track the input length, and a single-element batch must agree with
/// the equivalent [`GeometryKernel::query`] call.
///
/// `probe` is the caller's probe query: one the kernel answers, built on a
/// fixture-minted handle, or one built on [`DANGLING_HANDLE`] for a kernel
/// with no fixture.
///
/// Panics with a descriptive message if any of the following fail:
/// - `query_many(&[])` returns `Ok(v)` with `v.is_empty()`.
/// - `query_many` on a 2-element batch repeating `probe`, when `probe`
///   itself answers `Ok`, returns `Ok(v)` with `v.len() == 2` — a
///   conforming kernel's `query_many` must not error on a batch it would
///   accept element-by-element. The batch repeats the one probe query, so
///   the check needs only the query kind the kernel answers. `Err(_)` is
///   only tolerated when `probe` itself errs (e.g. a dangling probe on an
///   all-error kernel, where every query errors).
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
    probe: &GeometryQuery,
) {
    match kernel.query_many(&[]) {
        Ok(v) if v.is_empty() => {}
        other => panic!(
            "query_many(&[]) must return Ok(v) with v.is_empty(), got {:?}",
            other
        ),
    }

    // Determine whether this kernel answers `probe` by observing its
    // per-element `query` outcome. `probe_result` is also reused for the
    // single-vs-many agreement check further down, rather than issuing a
    // second, redundant `query` call for the same input.
    let probe_result = kernel.query(probe);
    let probe_queries_succeed = probe_result.is_ok();

    let two = [probe.clone(), probe.clone()];
    match kernel.query_many(&two) {
        Ok(v) if v.len() == two.len() => {}
        // Only tolerated when the probe itself errs: callers pass either a
        // probe on a fixture-minted handle the kernel answers, or one on
        // `DANGLING_HANDLE` for a kernel with no fixture, so
        // unconditionally accepting `Err(_)` here would let
        // a kernel that unexpectedly errors on a valid batch pass this
        // check unexercised.
        Err(_) if !probe_queries_succeed => {}
        other => panic!(
            "query_many on {} queries must return {}, got {:?}",
            two.len(),
            if probe_queries_succeed {
                "Ok(v) with v.len() == queries.len(), since the per-element probe query succeeds"
            } else {
                "Err(_) or Ok(v) with v.len() == queries.len()"
            },
            other
        ),
    }

    let many_result = kernel.query_many(std::slice::from_ref(probe));
    let many_desc = match &many_result {
        Ok(v) if v.len() == 1 => format!("Ok({:?})", v[0]),
        Ok(v) => format!("Ok(<wrong length {}>: {:?})", v.len(), v),
        Err(e) => format!("Err({:?})", e),
    };
    let single_desc = match &probe_result {
        Ok(v) => format!("Ok({:?})", v),
        Err(e) => format!("Err({:?})", e),
    };
    assert_eq!(
        many_desc, single_desc,
        "query_many(&[q]) must agree with query(&q): query_many gave {:?}, query gave {:?}",
        many_result, probe_result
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
        ("extract_edges", kernel_calls::extract_edges(kernel, handle)),
        ("extract_faces", kernel_calls::extract_faces(kernel, handle)),
        (
            "extract_vertices",
            kernel_calls::extract_vertices(kernel, handle),
        ),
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
/// never minted.
///
/// This is the shared, mode-independent axis of the contract: a kernel
/// that refuses everything and one that only fails on invalid input must
/// both reject a dangling handle — the taxonomy modes differ only in which
/// error *variant* they require (see
/// [`super::modes::assert_all_error_taxonomy`] and
/// [`super::modes::assert_dangling_reference_taxonomy`]).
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
                $crate::kernel_assertions::core::DANGLING_HANDLE,
            );
        }
    };
}

/// A fresh kernel from `$factory` paired with the handle a core check
/// probes and extracts on: the one [`DANGLING_HANDLE`] for `(none)`, or
/// the handle a `($label, $fixture)` labelled closure mints. Not part of
/// the public API; use [`crate::assert_kernel_contract!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! __kernel_contract_core_subject {
    ($factory:expr, (none)) => {
        (
            ($factory)(),
            $crate::kernel_assertions::core::DANGLING_HANDLE,
        )
    };
    ($factory:expr, ($label:literal, $fixture:expr)) => {{
        let mut kernel = ($factory)();
        let handle =
            $crate::kernel_assertions::core::mint_fixture_handle(&mut kernel, $label, $fixture);
        (kernel, handle)
    }};
}

/// The core suite's test list, shared by the `core;` and `real;` arms of
/// [`crate::assert_kernel_contract!`], which pass the generated test names.
/// `fixture` is `(none)` or a `($label, $fixture)` labelled closure, and
/// the grammar pairs each with its own test list: a labelled closure
/// requires a `fixture_answers_probe` test (without it the
/// `query_many_length_invariant` check would go vacuous on a probe the
/// kernel never answers), and `(none)` admits none (a dangling handle
/// answers no probe). Either other pairing fails to compile. Not part of
/// the public API; use [`crate::assert_kernel_contract!`] instead.
#[doc(hidden)]
#[macro_export]
macro_rules! __kernel_contract_core_suite {
    (
        factory = $factory:expr,
        fixture = (none),
        probe = $probe:expr,
        send_sync_and_box_upcast = $send_sync:ident,
        dangling_handle_is_err = $dangling:ident,
        query_many_length_invariant = $query_many:ident,
        extract_determinism = $determinism:ident $(,)?
    ) => {
        $crate::__kernel_contract_core_suite!(
            @shared $factory, (none), $probe, $send_sync, $dangling, $query_many, $determinism
        );
    };
    (
        factory = $factory:expr,
        fixture = ($label:literal, $fixture:expr),
        probe = $probe:expr,
        send_sync_and_box_upcast = $send_sync:ident,
        dangling_handle_is_err = $dangling:ident,
        fixture_answers_probe = $answers:ident,
        query_many_length_invariant = $query_many:ident,
        extract_determinism = $determinism:ident $(,)?
    ) => {
        /// See [`$crate::kernel_assertions::core::assert_fixture_answers_probe`].
        #[test]
        fn $answers() {
            let (kernel, handle) =
                $crate::__kernel_contract_core_subject!($factory, ($label, $fixture));
            $crate::kernel_assertions::core::assert_fixture_answers_probe(
                &kernel,
                &($probe)(handle),
            );
        }

        $crate::__kernel_contract_core_suite!(
            @shared
            $factory,
            ($label, $fixture),
            $probe,
            $send_sync,
            $dangling,
            $query_many,
            $determinism
        );
    };
    (
        @shared
        $factory:expr,
        $fixture:tt,
        $probe:expr,
        $send_sync:ident,
        $dangling:ident,
        $query_many:ident,
        $determinism:ident
    ) => {
        $crate::__kernel_contract_send_sync_and_box_upcast_test!($send_sync, $factory);

        $crate::__kernel_contract_dangling_handle_is_err_test!($dangling, $factory);

        /// See [`$crate::kernel_assertions::core::assert_query_many_length_invariant`].
        #[test]
        fn $query_many() {
            let (kernel, handle) = $crate::__kernel_contract_core_subject!($factory, $fixture);
            $crate::kernel_assertions::core::assert_query_many_length_invariant(
                &kernel,
                &($probe)(handle),
            );
        }

        /// See [`$crate::kernel_assertions::core::assert_extract_determinism`].
        #[test]
        fn $determinism() {
            let (mut kernel, handle) = $crate::__kernel_contract_core_subject!($factory, $fixture);
            $crate::kernel_assertions::core::assert_extract_determinism(&mut kernel, handle);
        }
    };
}
