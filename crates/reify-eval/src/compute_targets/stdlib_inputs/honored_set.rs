#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, DimensionVector, Severity};
    use reify_ir::Value;
    use reify_ir::honored_set::{HonoredSetDeclaration, InapplicableParam};
    use reify_test_support::stdlib_defaults::{stdlib_default_instance, with_fields};

    use super::super::elastic_options::ELASTIC_STATIC_HONORED_SET;
    use super::super::test_support::assert_one_coded_error;
    use super::super::{DecodeFailure, InputDecodeError};
    use super::check_honored_set;
    use crate::compute_targets::scalar;

    const INPUT: &str = "ElasticOptions";

    fn defaults_with(overrides: &[(&str, Value)]) -> Value {
        with_fields(stdlib_default_instance(INPUT), overrides)
    }

    #[test]
    fn the_declared_defaults_are_silent() {
        let defaults = stdlib_default_instance(INPUT);
        assert_eq!(
            check_honored_set(&defaults, &ELASTIC_STATIC_HONORED_SET),
            Ok(vec![])
        );
    }

    #[test]
    fn an_ignored_param_off_its_default_fails_the_solve_naming_its_owner() {
        let options = defaults_with(&[("force_tet", Value::Bool(true))]);
        let err = check_honored_set(&options, &ELASTIC_STATIC_HONORED_SET).unwrap_err();
        assert!(
            matches!(
                &err,
                InputDecodeError {
                    input: INPUT,
                    field: Some("force_tet"),
                    failure: DecodeFailure::NotHonored(_),
                }
            ),
            "{err:?}"
        );
        let outcome = err.into_failed("solver::elastic_static");
        let diagnostic = assert_one_coded_error(
            &outcome,
            DiagnosticCode::ParamNotHonored,
            "ElasticOptions.force_tet",
        );
        for needle in ["E_PARAM_NOT_HONORED", "= true", "#4746"] {
            assert!(
                diagnostic.message.contains(needle),
                "{needle:?}: {:?}",
                diagnostic.message
            );
        }
    }

    #[test]
    fn an_ignored_param_spelled_at_its_default_is_silent() {
        let options = defaults_with(&[("force_tet", Value::Bool(false))]);
        assert_eq!(
            check_honored_set(&options, &ELASTIC_STATIC_HONORED_SET),
            Ok(vec![])
        );
    }

    #[test]
    fn a_some_mesh_size_names_its_owner() {
        let mesh_size = Value::Option(Some(Box::new(scalar(2.0e-3, DimensionVector::LENGTH))));
        let options = defaults_with(&[("mesh_size", mesh_size)]);
        let err = check_honored_set(&options, &ELASTIC_STATIC_HONORED_SET).unwrap_err();
        assert_eq!(err.field, Some("mesh_size"));
        assert!(err.to_string().contains("#7074"), "{err}");
    }

    /// `force_tet` marked not-applicable, every other `ElasticOptions` param
    /// honored: the warning path a later declaration takes.
    const FORCE_TET_NOT_APPLICABLE: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "solver::elastic_static",
        structure: "ElasticOptions",
        honored: &[
            "element_order",
            "mesh_size",
            "max_iter",
            "cg_tolerance",
            "threads",
            "shell_threshold",
            "shell_voxel_size",
            "shell_branch_prune_ratio",
            "shell_force",
            "require_hex_wedge",
            "deterministic",
            "target_accuracy",
            "max_refinement_iterations",
            "max_dofs",
            "target_quantity_of_interest",
            "adaptive",
        ],
        ignored: &[],
        not_applicable: &[InapplicableParam {
            param: "force_tet",
            reason: "test reason",
        }],
    };

    #[test]
    fn a_not_applicable_param_off_its_default_is_a_coded_warning() {
        let options = defaults_with(&[("force_tet", Value::Bool(true))]);
        let warnings = check_honored_set(&options, &FORCE_TET_NOT_APPLICABLE).unwrap();
        let [warning] = warnings.as_slice() else {
            panic!("expected one warning, got {warnings:?}");
        };
        assert_eq!(warning.severity, Severity::Warning);
        assert_eq!(warning.code, Some(DiagnosticCode::ParamNotApplicable));
        for needle in [
            "W_PARAM_NOT_APPLICABLE",
            "ElasticOptions.force_tet",
            "test reason",
        ] {
            assert!(
                warning.message.contains(needle),
                "{needle:?}: {:?}",
                warning.message
            );
        }
    }

    #[test]
    fn a_decoder_s_declared_default_is_its_zero_arg_ctor_decoded() {
        use super::super::{DecodeStdlibInput, ElasticOptions};
        assert_eq!(
            ElasticOptions::declared_default(),
            ElasticOptions::decode(&stdlib_default_instance(INPUT)).unwrap()
        );
    }

    #[test]
    fn undef_options_are_unresolved() {
        let err = check_honored_set(&Value::Undef, &ELASTIC_STATIC_HONORED_SET).unwrap_err();
        assert!(err.is_unresolved(), "{err:?}");
        assert_eq!(err.input, INPUT);
    }
}
