//! Shared contract-test assertions for `GeometryKernel` implementations.
//!
//! # Purpose
//!
//! [`assert_kernel_contract!`](crate::assert_kernel_contract!) generates a
//! kernel's shared contract suite as independently-named `#[test]`
//! functions, so each concern is reported separately by the test runner.
//! Its single suite source is the public `assert_*` helper fns of the child
//! modules, which a test may also call directly. The suite has three
//! orthogonal dimensions, one module each:
//!
//! - [`core`]: the representation-neutral checks every kernel passes:
//!   `Send + Sync`, a dangling handle is `Err`, the `query_many`
//!   length invariant on a probe query, and `extract_*` determinism.
//! - [`modes`]: the error taxonomy, either `strict_taxonomy` (each method's
//!   own invalid-handle variant) or `unsupported(substr)` (a kernel that
//!   refuses every operation, naming itself).
//! - [`brep`]: the B-rep extension, `extract_*` succeeding on a live handle.
//!
//! [`reset`] holds a helper that is not part of the macro suite:
//! [`reset::assert_reset_frees_every_handle`], which a kernel's contract test
//! calls with a mint fit for that kernel.

pub mod brep;
pub mod core;
pub mod modes;
pub mod reset;
#[cfg(test)]
mod self_tests;

/// Assert the shared `GeometryKernel` contract by generating a set of
/// independently-named `#[test]` functions from a single suite source. A
/// consumer instantiates one arm per dimension it claims.
///
/// `$factory` is always a callable expression producing a fresh kernel
/// (e.g. `OcctKernelHandle::spawn`); every generated test calls it once.
/// Each arm's test names carry its own prefix, so different arms can share
/// a module, while the same arm instantiated twice needs a module each.
///
/// # Arms
///
/// - `core; $factory, fixture = $fixture, probe = $probe` — the
///   representation-neutral core on a live handle. `$fixture` is a closure
///   `FnOnce(&mut K) -> Result<GeometryHandle, GeometryError>` minting it
///   (through `execute` or `ingest_mesh`), and `$probe` a
///   `fn(GeometryHandleId) -> GeometryQuery` naming a query the kernel
///   answers on it (a tuple-variant constructor). Generates
///   `kernel_contract_core_{send_sync_and_box_upcast, dangling_handle_is_err,
///   fixture_answers_probe, query_many_length_invariant,
///   extract_determinism}`.
///
///   ```ignore
///   reify_test_support::assert_kernel_contract!(core;
///       ManifoldKernel::new,
///       fixture = |k| reify_ir::MeshIngest::ingest_mesh(
///           k,
///           &reify_test_support::validated(reify_test_support::mesh_fixtures::unit_cube_mesh()),
///       ),
///       probe = reify_ir::GeometryQuery::SurfaceArea,
///   );
///   ```
///
/// - `core; $factory, fixture = none, probe = $probe` — the core for a
///   kernel that answers no probe query on any handle it can mint, a kernel
///   that mints none included: the probe and extract checks run on
///   [`DANGLING_HANDLE`](crate::kernel_assertions::core::DANGLING_HANDLE),
///   and no fixture-answers-probe test is generated.
///
///   ```ignore
///   reify_test_support::assert_kernel_contract!(core;
///       GmshKernel::new,
///       fixture = none,
///       probe = reify_ir::GeometryQuery::Volume,
///   );
///   ```
///
/// - `strict_taxonomy; $factory` — `execute`/`query`/`export`/`tessellate`
///   on a dangling handle each report their own invalid-handle variant
///   ([`modes::assert_dangling_reference_taxonomy`]). Generates
///   `kernel_contract_strict_taxonomy_dangling_reference`.
///
///   ```ignore
///   reify_test_support::assert_kernel_contract!(strict_taxonomy; FidgetKernel::new);
///   ```
///
/// - `unsupported($substr); $factory` — every method refuses with its
///   generic variant, the message naming `$substr`
///   ([`modes::assert_all_error_taxonomy`]). Generates
///   `kernel_contract_unsupported_all_error_taxonomy`.
///
///   ```ignore
///   reify_test_support::assert_kernel_contract!(unsupported("Gmsh"); GmshKernel::new);
///   ```
///
/// - `real; $factory, valid_op = $op` — a B-rep kernel that only fails on
///   invalid input: `core` with the fixture "execute `$op`" and the probe
///   `Volume`, plus `strict_taxonomy`, plus the `brep` extension
///   ([`brep::assert_extract_succeeds`]) on the same fixture. Generates
///   `kernel_contract_real_{send_sync_and_box_upcast,
///   dangling_handle_is_err, valid_op_executes_ok (the core's
///   fixture-answers-probe test), query_many_length_invariant,
///   extract_determinism, dangling_reference_taxonomy, extract_succeeds}`.
///
///   ```ignore
///   reify_test_support::assert_kernel_contract!(real;
///       OcctKernelHandle::spawn,
///       valid_op = reify_ir::GeometryOp::Box {
///           size_x: reify_test_support::quantities::metres(10.0),
///           size_y: reify_test_support::quantities::metres(10.0),
///           size_z: reify_test_support::quantities::metres(10.0),
///       },
///   );
///   ```
#[macro_export]
macro_rules! assert_kernel_contract {
    (core; $factory:expr, fixture = none, probe = $probe:expr $(,)?) => {
        $crate::__kernel_contract_core_suite!(
            factory = $factory,
            fixture = (none),
            probe = $probe,
            send_sync_and_box_upcast = kernel_contract_core_send_sync_and_box_upcast,
            dangling_handle_is_err = kernel_contract_core_dangling_handle_is_err,
            query_many_length_invariant = kernel_contract_core_query_many_length_invariant,
            extract_determinism = kernel_contract_core_extract_determinism,
        );
    };
    (core; $factory:expr, fixture = $fixture:expr, probe = $probe:expr $(,)?) => {
        $crate::__kernel_contract_core_suite!(
            factory = $factory,
            fixture = ("fixture", $fixture),
            probe = $probe,
            send_sync_and_box_upcast = kernel_contract_core_send_sync_and_box_upcast,
            dangling_handle_is_err = kernel_contract_core_dangling_handle_is_err,
            fixture_answers_probe = kernel_contract_core_fixture_answers_probe,
            query_many_length_invariant = kernel_contract_core_query_many_length_invariant,
            extract_determinism = kernel_contract_core_extract_determinism,
        );
    };
    (strict_taxonomy; $factory:expr $(,)?) => {
        $crate::__kernel_contract_strict_taxonomy_test!(
            kernel_contract_strict_taxonomy_dangling_reference,
            $factory
        );
    };
    (unsupported($substr:expr); $factory:expr $(,)?) => {
        $crate::__kernel_contract_unsupported_test!(
            kernel_contract_unsupported_all_error_taxonomy,
            $factory,
            $substr
        );
    };
    (real; $factory:expr, valid_op = $op:expr $(,)?) => {
        $crate::assert_kernel_contract!(
            @real $factory,
            ("valid_op", |kernel| ::reify_ir::GeometryKernel::execute(kernel, &($op)))
        );
    };
    (@real $factory:expr, $fixture:tt) => {
        $crate::__kernel_contract_core_suite!(
            factory = $factory,
            fixture = $fixture,
            probe = ::reify_ir::GeometryQuery::Volume,
            send_sync_and_box_upcast = kernel_contract_real_send_sync_and_box_upcast,
            dangling_handle_is_err = kernel_contract_real_dangling_handle_is_err,
            fixture_answers_probe = kernel_contract_real_valid_op_executes_ok,
            query_many_length_invariant = kernel_contract_real_query_many_length_invariant,
            extract_determinism = kernel_contract_real_extract_determinism,
        );

        $crate::__kernel_contract_strict_taxonomy_test!(
            kernel_contract_real_dangling_reference_taxonomy,
            $factory
        );

        $crate::__kernel_contract_extract_succeeds_test!(
            kernel_contract_real_extract_succeeds,
            $factory,
            $fixture
        );
    };
}
