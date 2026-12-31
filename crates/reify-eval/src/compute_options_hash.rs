//! The cache-key hash of a compute call's options arguments, with
//! execution-profile fields removed.

use reify_core::ContentHash;
use reify_ir::{StructureInstanceData, Value};

use crate::compute_targets::stdlib_inputs::{DecodeStdlibInput, ElasticOptions, ExecutionParams};

/// An options structure whose execution-profile fields leave the cache key.
struct ExecutionProfile {
    structure: &'static str,
    /// Fields that change how a solve runs but not what it computes.
    fields: &'static [&'static str],
    /// Whether the dispatch's decoder accepts the instance. Only an accepted
    /// instance drops `fields`: a refused one keys on every field, so it always
    /// misses into the refusal a cold dispatch makes rather than sharing an
    /// entry a valid instance wrote.
    decodes: fn(&StructureInstanceData) -> bool,
}

/// Every other field is hashed, so a new field re-keys the cache with no edit
/// here. `deterministic` is deliberately absent: PRD
/// `docs/prds/v0_6/elastic-static-solver-performance.md` C9 / Q-H.
const EXECUTION_PROFILES: &[ExecutionProfile] = &[ExecutionProfile {
    structure: <ElasticOptions as DecodeStdlibInput>::STRUCTURE,
    fields: &[ExecutionParams::THREADS_FIELD],
    decodes: |data| ElasticOptions::decode_fields(data).is_ok(),
}];

/// `arg` as an options structure with a table row, paired with that row.
fn options_structure(arg: &Value) -> Option<(&StructureInstanceData, &'static ExecutionProfile)> {
    let Value::StructureInstance(data) = arg else {
        return None;
    };
    EXECUTION_PROFILES
        .iter()
        .find(|profile| profile.structure == data.type_name)
        .map(|profile| (&**data, profile))
}

/// The content hash `arg` contributes to a persistent cache key: an options
/// structure's hash without its execution-profile fields, any other value's
/// own content hash. An options structure its decoder refuses keeps every
/// field.
pub(crate) fn cacheable_arg_hash(arg: &Value) -> ContentHash {
    let Some((data, profile)) = options_structure(arg) else {
        return arg.content_hash();
    };
    let mut reduced = data.clone();
    let ignored: &[&str] = if (profile.decodes)(data) {
        profile.fields
    } else {
        &[]
    };
    for field in ignored {
        reduced.fields.remove(&(*field).to_string());
    }
    ContentHash::of_str(&format!("{}/cacheable", data.type_name))
        .combine(Value::StructureInstance(Box::new(reduced)).content_hash())
}

/// The `ComputeNodeData::options_hash` of a call with these evaluated args:
/// [`NO_OPTIONS`](crate::NO_OPTIONS) when no arg is a structure listed in
/// `EXECUTION_PROFILES`.
/// Only top-level args are read, since every persistable target takes its
/// options as a direct arg.
pub(crate) fn options_hash(arg_values: &[Value]) -> ContentHash {
    let options: Vec<ContentHash> = arg_values
        .iter()
        .filter(|arg| options_structure(arg).is_some())
        .map(cacheable_arg_hash)
        .collect();
    if options.is_empty() {
        crate::NO_OPTIONS
    } else {
        ContentHash::combine_all(options)
    }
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
            assert_ne!(
                changed,
                default_options(),
                "{ctor} must differ from ElasticOptions()"
            );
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

    /// A refused `threads` keys apart from the valid default, so a warm entry
    /// never answers a request the decoder refuses.
    #[test]
    fn a_refused_thread_count_does_not_hash_like_the_default() {
        let refused = with_fields(default_options(), &[("threads", some(Value::Int(0)))]);
        assert_ne!(
            cacheable_arg_hash(&refused),
            cacheable_arg_hash(&default_options())
        );
        assert_ne!(
            options_hash(&[Value::length(1.0), refused]),
            options_hash(&[Value::length(1.0), default_options()])
        );
    }

    /// A field the producer has never named still re-keys the hash, so a new
    /// result-affecting field (as `linear_solver` was) needs no edit here.
    #[test]
    fn a_field_the_producer_never_names_changes_the_hash() {
        let solver = |name: &str| {
            with_fields(
                default_options(),
                &[("linear_solver", Value::enum_unit("LinearSolver", name))],
            )
        };
        assert_ne!(
            cacheable_arg_hash(&solver("Iterative")),
            cacheable_arg_hash(&solver("Direct"))
        );
    }

    #[test]
    fn a_value_that_is_not_an_options_structure_hashes_as_itself() {
        for value in [
            Value::from_real_scalar(1000.0, DimensionVector::FORCE),
            stdlib_default_instance("BucklingOptions"),
        ] {
            assert_eq!(
                cacheable_arg_hash(&value),
                value.content_hash(),
                "{value:?}"
            );
        }
    }

    #[test]
    fn args_without_an_execution_profile_hash_to_no_options() {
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
