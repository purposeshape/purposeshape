//! The cache-key hash of a compute call's options arguments, with
//! execution-profile fields removed.

use reify_core::ContentHash;
use reify_ir::Value;

/// The content hash `arg` contributes to a persistent cache key.
pub(crate) fn cacheable_arg_hash(arg: &Value) -> ContentHash {
    arg.content_hash()
}

/// The `ComputeNodeData::options_hash` of a call with these evaluated args.
pub(crate) fn options_hash(_arg_values: &[Value]) -> ContentHash {
    crate::NO_OPTIONS
}

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_ir::Value;
    use reify_test_support::stdlib_defaults::{
        stdlib_default_instance, stdlib_instance, with_fields,
    };

    use super::{cacheable_arg_hash, options_hash};
    use crate::NO_OPTIONS;

    fn default_options() -> Value {
        stdlib_default_instance("ElasticOptions")
    }

    fn some(value: Value) -> Value {
        Value::Option(Some(Box::new(value)))
    }

    #[test]
    fn every_result_affecting_option_changes_the_hash() {
        let base = cacheable_arg_hash(&default_options());
        for ctor in [
            "ElasticOptions(element_order: ElementOrder.P2)",
            "ElasticOptions(shell_force: ShellForce.On)",
            "ElasticOptions(deterministic: true)",
            "ElasticOptions(shell_threshold: 0.3)",
        ] {
            let changed = stdlib_instance(ctor);
            assert_ne!(changed, default_options(), "{ctor} must differ from ElasticOptions()");
            assert_ne!(cacheable_arg_hash(&changed), base, "{ctor}");
        }
    }

    #[test]
    fn threads_does_not_change_the_hash() {
        let with_threads = with_fields(default_options(), &[("threads", some(Value::Int(4)))]);
        assert_ne!(with_threads, default_options());
        assert_eq!(
            cacheable_arg_hash(&with_threads),
            cacheable_arg_hash(&default_options())
        );
    }

    /// A field the producer has never named still re-keys the hash, so a new
    /// result-affecting field (here `linear_solver`, #8374) needs no edit here.
    #[test]
    fn a_field_the_producer_never_names_changes_the_hash() {
        let solver = |name: &str| {
            with_fields(
                default_options(),
                &[("linear_solver", Value::enum_unit("LinearSolver", name))],
            )
        };
        assert_ne!(
            cacheable_arg_hash(&solver("Cg")),
            cacheable_arg_hash(&solver("Direct"))
        );
    }

    #[test]
    fn a_value_that_is_not_an_options_structure_hashes_as_itself() {
        for value in [
            Value::from_real_scalar(1000.0, DimensionVector::FORCE),
            stdlib_default_instance("BucklingOptions"),
        ] {
            assert_eq!(cacheable_arg_hash(&value), value.content_hash(), "{value:?}");
        }
    }

    #[test]
    fn args_without_options_hash_to_no_options() {
        assert_eq!(options_hash(&[]), NO_OPTIONS);
        assert_eq!(
            options_hash(&[
                Value::length(1.0),
                stdlib_default_instance("BucklingOptions"),
            ]),
            NO_OPTIONS
        );
    }

    #[test]
    fn default_options_never_alias_no_options() {
        assert_ne!(
            options_hash(&[Value::length(1.0), default_options()]),
            NO_OPTIONS
        );
    }

    #[test]
    fn options_hash_ignores_threads_and_keeps_deterministic() {
        let args = |options: Value| vec![Value::length(1.0), options];
        let base = options_hash(&args(default_options()));
        let threaded = options_hash(&args(with_fields(
            default_options(),
            &[("threads", some(Value::Int(4)))],
        )));
        let deterministic = options_hash(&args(stdlib_instance(
            "ElasticOptions(deterministic: true)",
        )));
        assert_eq!(threaded, base);
        assert_ne!(deterministic, base);
    }
}
