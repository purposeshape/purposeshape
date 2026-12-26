//! INV-PD-1's check of a trampoline's options value against its C1
//! declaration (`reify_ir::honored_set`): the defaults are the stdlib's own
//! zero-arg ctor, and a param left unhonored fails through
//! [`InputDecodeError::into_failed`].

use reify_core::Diagnostic;
use reify_ir::Value;
use reify_ir::honored_set::{HonoredSetDeclaration, ParamNotApplicable};

use super::{DecodeFailure, InputDecodeError, structure_fields};
use crate::ComputeOutcome;

/// The stdlib's zero-arg `structure()`: every field at its `.ri`-declared
/// default, a defaultless one absent.
///
/// # Panics
/// If the stdlib's own ctor does not evaluate, an invariant breach every
/// declaration's tests exercise.
pub(crate) fn declared_default_value(structure: &'static str) -> Value {
    crate::stdlib_defaults::declared_default_instance(structure).unwrap_or_else(|err| {
        panic!("INV-PD-1 C3: the stdlib's zero-arg {structure}() did not evaluate: {err}")
    })
}

/// C2/C3 of `decl` on the options `value`: the first ignored param set off
/// its declared default is a `NotHonored` error; otherwise each
/// not-applicable one so set is a coded warning for the Completed outcome.
///
/// An all-honored declaration has nothing to fire, so once `value` reads as
/// a structure it is silent without evaluating the stdlib's defaults.
pub(crate) fn check_honored_set(
    value: &Value,
    decl: &HonoredSetDeclaration,
) -> Result<Vec<Diagnostic>, InputDecodeError> {
    let actual = structure_fields(value, decl.structure)?;
    if decl.ignored.is_empty() && decl.not_applicable.is_empty() {
        return Ok(Vec::new());
    }
    let defaults = declared_default_value(decl.structure);
    let defaults = structure_fields(&defaults, decl.structure)?;
    match decl.check(actual, defaults) {
        Ok(warnings) => Ok(warnings
            .iter()
            .map(ParamNotApplicable::to_warning)
            .collect()),
        Err(not_honored) => Err(InputDecodeError::new(
            decl.structure,
            Some(not_honored.param),
            DecodeFailure::NotHonored(not_honored),
        )),
    }
}

/// The outcome a trampoline returns once [`check_honored_set`] has passed:
/// the check's coded not-applicable warnings lead the outcome's own
/// diagnostics. A Completed or Failed outcome gets them spliced in front of
/// its `diagnostics`, everything else kept; Cancelled is returned unchanged.
pub(crate) fn with_honored_set_warnings(
    outcome: ComputeOutcome,
    warnings: Vec<Diagnostic>,
) -> ComputeOutcome {
    if warnings.is_empty() {
        return outcome;
    }
    let lead = |own: Vec<Diagnostic>| warnings.into_iter().chain(own).collect();
    match outcome {
        ComputeOutcome::Completed {
            result,
            new_warm_state,
            cost_per_byte,
            diagnostics,
            structured_detail,
        } => ComputeOutcome::Completed {
            result,
            new_warm_state,
            cost_per_byte,
            diagnostics: lead(diagnostics),
            structured_detail,
        },
        ComputeOutcome::Failed {
            diagnostics,
            structured_detail,
        } => ComputeOutcome::Failed {
            diagnostics: lead(diagnostics),
            structured_detail,
        },
        ComputeOutcome::Cancelled => ComputeOutcome::Cancelled,
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, DiagnosticCode, DimensionVector, Severity};
    use reify_ir::Value;
    use reify_ir::honored_set::{HonoredSetDeclaration, InapplicableParam};
    use reify_test_support::stdlib_defaults::{stdlib_default_instance, with_fields};

    use super::super::elastic_options::ELASTIC_STATIC_HONORED_SET;
    use super::super::test_support::assert_one_coded_error;
    use super::super::{DecodeFailure, InputDecodeError};
    use super::{check_honored_set, with_honored_set_warnings};
    use crate::compute_targets::scalar;
    use crate::{ComputeOutcome, FeaDetail, StructuredComputeDetail};

    const INPUT: &str = "ElasticOptions";

    fn defaults_with(overrides: &[(&str, Value)]) -> Value {
        with_fields(stdlib_default_instance(INPUT), overrides)
    }

    #[test]
    fn the_declared_defaults_are_silent() {
        let defaults = stdlib_default_instance(INPUT);
        let warnings = check_honored_set(&defaults, &ELASTIC_STATIC_HONORED_SET).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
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
        let warnings = check_honored_set(&options, &ELASTIC_STATIC_HONORED_SET).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn the_cg_limits_off_their_defaults_are_honored() {
        let options = defaults_with(&[
            ("max_iter", Value::Int(50)),
            ("cg_tolerance", Value::Real(0.01)),
        ]);
        let warnings = check_honored_set(&options, &ELASTIC_STATIC_HONORED_SET).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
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
    /// honored: the warning path a later declaration takes. Its trampoline id
    /// is a test-only one, so it never reads as a second declaration for
    /// `solver::elastic_static`.
    const FORCE_TET_NOT_APPLICABLE: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "test::force_tet_not_applicable",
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
    fn undef_options_are_unresolved() {
        let err = check_honored_set(&Value::Undef, &ELASTIC_STATIC_HONORED_SET).unwrap_err();
        assert!(err.is_unresolved(), "{err:?}");
        assert_eq!(err.input, INPUT);
    }

    /// An all-honored declaration over a structure the stdlib does not
    /// define, so `declared_default_value` would panic on it. Its trampoline
    /// id is a test-only one, like `FORCE_TET_NOT_APPLICABLE`'s.
    const ALL_HONORED_WITHOUT_A_STDLIB_CTOR: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "test::all_honored_without_a_stdlib_ctor",
        structure: "NoSuchStdlibStructure",
        honored: &["force_tet"],
        ignored: &[],
        not_applicable: &[],
    };

    #[test]
    fn an_all_honored_declaration_is_silent_without_evaluating_the_defaults() {
        let options = defaults_with(&[("force_tet", Value::Bool(true))]);
        let warnings = check_honored_set(&options, &ALL_HONORED_WITHOUT_A_STDLIB_CTOR).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn an_all_honored_declaration_still_refuses_an_unresolved_value() {
        let err = check_honored_set(&Value::Undef, &ALL_HONORED_WITHOUT_A_STDLIB_CTOR).unwrap_err();
        assert!(err.is_unresolved(), "{err:?}");
        assert_eq!(err.input, "NoSuchStdlibStructure");
    }

    /// The one real W_PARAM_NOT_APPLICABLE warning `FORCE_TET_NOT_APPLICABLE`
    /// draws for `force_tet: true`.
    fn one_not_applicable_warning() -> Vec<Diagnostic> {
        let options = defaults_with(&[("force_tet", Value::Bool(true))]);
        let warnings = check_honored_set(&options, &FORCE_TET_NOT_APPLICABLE).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        warnings
    }

    /// What tells two diagnostics apart here: `Diagnostic` has no `PartialEq`.
    fn keys(diagnostics: &[Diagnostic]) -> Vec<(Severity, Option<DiagnosticCode>, String)> {
        diagnostics
            .iter()
            .map(|d| (d.severity, d.code, d.message.clone()))
            .collect()
    }

    #[test]
    fn a_completed_outcome_leads_with_the_check_warnings() {
        let warnings = one_not_applicable_warning();
        let own = Diagnostic::info("the solve's own note");
        let expected = keys(&[warnings[0].clone(), own.clone()]);
        let outcome = with_honored_set_warnings(
            ComputeOutcome::completed(Value::Real(4.0), vec![own]),
            warnings,
        );
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            ..
        } = outcome
        else {
            panic!("expected Completed, got {outcome:?}");
        };
        assert_eq!(result, Value::Real(4.0));
        assert_eq!(keys(&diagnostics), expected);
    }

    #[test]
    fn a_failed_outcome_leads_with_the_check_warnings_and_keeps_its_detail() {
        let warnings = one_not_applicable_warning();
        let err = Diagnostic::error("the solve failed");
        let expected = keys(&[warnings[0].clone(), err.clone()]);
        let detail = StructuredComputeDetail::Fea(FeaDetail::UnresolvedSelector {
            selector_path: "top".to_owned(),
        });
        let failed = ComputeOutcome::Failed {
            diagnostics: vec![err],
            structured_detail: vec![detail.clone()],
        };
        let outcome = with_honored_set_warnings(failed, warnings);
        let ComputeOutcome::Failed {
            diagnostics,
            structured_detail,
        } = outcome
        else {
            panic!("expected Failed, got {outcome:?}");
        };
        assert_eq!(keys(&diagnostics), expected);
        assert_eq!(structured_detail, vec![detail]);
    }

    #[test]
    fn a_cancelled_outcome_passes_through() {
        let outcome =
            with_honored_set_warnings(ComputeOutcome::Cancelled, one_not_applicable_warning());
        assert!(matches!(outcome, ComputeOutcome::Cancelled), "{outcome:?}");
    }

    #[test]
    fn no_warnings_leave_a_completed_outcome_as_it_was() {
        let own = vec![Diagnostic::warning("w"), Diagnostic::info("i")];
        let expected = keys(&own);
        let outcome = with_honored_set_warnings(
            ComputeOutcome::completed(Value::Bool(true), own),
            Vec::new(),
        );
        let ComputeOutcome::Completed { diagnostics, .. } = outcome else {
            panic!("expected Completed, got {outcome:?}");
        };
        assert_eq!(keys(&diagnostics), expected);
    }
}
