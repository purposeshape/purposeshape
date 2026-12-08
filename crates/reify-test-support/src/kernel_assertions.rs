//! Shared contract-test assertions for `GeometryKernel` implementations.
//!
//! # Purpose
//!
//! [`assert_kernel_contract!`] generates a kernel's shared contract suite —
//! the dangling-reference error taxonomy, the `query_many` length invariant,
//! and `extract_*` stability and success — as independently-named `#[test]`
//! functions, so each concern is reported separately by the test runner.
//! Its single suite source is the public `assert_*` helper fns of the
//! [`core`](self::core), [`modes`] and [`brep`] child modules, which a test
//! may also call directly.
//!
//! [`modes::assert_all_error_taxonomy`] pins the all-error taxonomy of a kernel that
//! refuses every operation.

pub mod brep;
pub mod core;
pub mod modes;
#[cfg(test)]
mod self_tests;

/// Assert the shared `GeometryKernel` contract — error taxonomy, the
/// `query_many` length invariant, and `extract_*` stability — by
/// generating a set of independently-named `#[test]` functions from a
/// single suite source. A consumer instantiates this once per kernel.
///
/// # Arms
///
/// - `assert_kernel_contract!(real; $factory, valid_op = $op);` — for a
///   kernel that only fails on invalid input. `$factory` is a callable
///   expression producing a fresh kernel (e.g. `OcctKernel::new`). `$op` is a
///   [`::reify_ir::GeometryOp`] expression that `$factory()` can execute
///   successfully; used to obtain a valid handle for the
///   `query_many`/`extract_*` checks. Runs
///   [`modes::assert_dangling_reference_taxonomy`],
///   [`self::core::assert_dangling_handle_is_err`], an `$op`-executes-`Ok`
///   check, [`self::core::assert_query_many_length_invariant`],
///   [`self::core::assert_extract_determinism`], and
///   [`brep::assert_extract_succeeds`] (the
///   positive-signal check that extraction actually works on a valid
///   handle, since determinism alone passes trivially for a kernel that
///   always errors).
///
/// The arm also generates a `Send + Sync` + `Box<dyn GeometryKernel>`
/// upcast test.
///
/// # Instantiation pattern (task ι, the OCCT-adoption leaf this suite
/// exists for)
///
/// ```ignore
/// #[cfg(test)]
/// mod tests {
///     #[cfg(has_occt)]
///     reify_test_support::assert_kernel_contract!(
///         real;
///         OcctKernel::new,
///         valid_op = ::reify_ir::GeometryOp::Box {
///             width: Value::Real(10.0),
///             height: Value::Real(10.0),
///             depth: Value::Real(10.0),
///         },
///     );
/// }
/// ```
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
            fixture = ($fixture),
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
    (real; $factory:expr, valid_op = $op:expr $(,)?) => {
        $crate::__kernel_contract_send_sync_and_box_upcast_test!(
            kernel_contract_real_send_sync_and_box_upcast,
            $factory
        );

        /// See [`$crate::kernel_assertions::modes::assert_dangling_reference_taxonomy`].
        #[test]
        fn kernel_contract_real_dangling_reference_taxonomy() {
            let mut kernel = ($factory)();
            $crate::kernel_assertions::modes::assert_dangling_reference_taxonomy(
                &mut kernel,
                $crate::kernel_assertions::core::DANGLING_HANDLE,
            );
        }

        $crate::__kernel_contract_dangling_handle_is_err_test!(
            kernel_contract_real_dangling_handle_is_err,
            $factory
        );

        /// `valid_op` must execute `Ok` on a fresh kernel from `$factory`.
        #[test]
        fn kernel_contract_real_valid_op_executes_ok() {
            let mut kernel = ($factory)();
            let result = ::reify_ir::GeometryKernel::execute(&mut kernel, &($op));
            assert!(
                result.is_ok(),
                "valid_op must execute Ok on a fresh kernel from $factory, got {:?}",
                result
            );
        }

        /// See [`$crate::kernel_assertions::core::assert_query_many_length_invariant`].
        #[test]
        fn kernel_contract_real_query_many_length_invariant() {
            let mut kernel = ($factory)();
            let handle = ::reify_ir::GeometryKernel::execute(&mut kernel, &($op))
                .expect("valid_op must execute Ok to produce a probe handle");
            $crate::kernel_assertions::core::assert_query_many_length_invariant(
                &kernel,
                &::reify_ir::GeometryQuery::Volume(handle.id),
            );
        }

        /// See [`$crate::kernel_assertions::core::assert_extract_determinism`].
        #[test]
        fn kernel_contract_real_extract_determinism() {
            let mut kernel = ($factory)();
            let handle = ::reify_ir::GeometryKernel::execute(&mut kernel, &($op))
                .expect("valid_op must execute Ok to produce a probe handle");
            $crate::kernel_assertions::core::assert_extract_determinism(&mut kernel, handle.id);
        }

        /// See [`$crate::kernel_assertions::brep::assert_extract_succeeds`].
        #[test]
        fn kernel_contract_real_extract_succeeds() {
            let mut kernel = ($factory)();
            let handle = ::reify_ir::GeometryKernel::execute(&mut kernel, &($op))
                .expect("valid_op must execute Ok to produce a probe handle");
            $crate::kernel_assertions::brep::assert_extract_succeeds(&mut kernel, handle.id);
        }
    };
}
