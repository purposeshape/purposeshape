#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{StructureInstanceData, Value};
    use reify_core::{DiagnosticCode, DimensionVector, Severity};

    const DECL: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "solver::opts_target",
        structure: "Opts",
        honored: &["a"],
        ignored: &[
            IgnoredParam { param: "b", owner: 1234 },
            IgnoredParam { param: "c", owner: 5678 },
        ],
        not_applicable: &[
            InapplicableParam { param: "d", reason: "meaningless in a lumped model" },
        ],
    };

    fn opts(fields: &[(&str, Value)]) -> StructureInstanceData {
        StructureInstanceData::registry_free(
            "Opts",
            fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        )
    }

    const DEFAULT_FIELDS: [(&str, Value); 4] = [
        ("a", Value::Int(1)),
        ("b", Value::Int(1)),
        ("c", Value::Bool(false)),
        ("d", Value::Real(0.5)),
    ];

    fn defaults() -> StructureInstanceData {
        opts(&DEFAULT_FIELDS)
    }

    /// The defaults instance with `overrides` replacing (or adding) fields.
    fn actual(overrides: &[(&str, Value)]) -> StructureInstanceData {
        let mut data = defaults();
        for (k, v) in overrides {
            data.fields.insert(k.to_string(), v.clone());
        }
        data
    }

    fn without(field: &str) -> StructureInstanceData {
        let mut data = defaults();
        data.fields.remove(&field.to_string());
        data
    }

    fn scalar(si_value: f64, dimension: DimensionVector) -> Value {
        Value::Scalar { si_value, dimension }
    }

    fn some(v: Value) -> Value {
        Value::Option(Some(Box::new(v)))
    }

    fn b_fires(actual_b: Value, default_b: Value) -> bool {
        let defaults = actual(&[("b", default_b)]);
        DECL.check(&actual_with_b(actual_b), &defaults).is_err()
    }

    fn actual_with_b(b: Value) -> StructureInstanceData {
        actual(&[("b", b)])
    }

    // ── check() ──────────────────────────────────────────────────────────

    #[test]
    fn every_param_at_its_default_is_silent() {
        assert_eq!(DECL.check(&defaults(), &defaults()), Ok(vec![]));
    }

    #[test]
    fn an_ignored_param_off_its_default_is_not_honored() {
        let err = DECL
            .check(&actual(&[("b", Value::Int(7))]), &defaults())
            .unwrap_err();
        assert_eq!(
            err,
            ParamNotHonored {
                trampoline: DECL.trampoline,
                structure: "Opts",
                param: "b",
                value: Value::Int(7),
                default: Some(Value::Int(1)),
                owner: 1234,
            }
        );
    }

    #[test]
    fn the_first_departing_ignored_param_in_declaration_order_is_reported() {
        let both = actual(&[("c", Value::Bool(true)), ("b", Value::Int(7))]);
        assert_eq!(DECL.check(&both, &defaults()).unwrap_err().param, "b");
    }

    #[test]
    fn an_inapplicable_param_off_its_default_warns() {
        let warnings = DECL
            .check(&actual(&[("d", Value::Real(2.0))]), &defaults())
            .unwrap();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].param, "d");
        assert_eq!(warnings[0].value, Value::Real(2.0));
        assert_eq!(warnings[0].reason, "meaningless in a lumped model");
    }

    #[test]
    fn numeric_spellings_of_the_default_are_silent_but_a_dimension_change_fires() {
        assert!(!b_fires(Value::Int(1), Value::Real(1.0)));
        assert!(!b_fires(Value::Int(1), scalar(1.0, DimensionVector::DIMENSIONLESS)));
        assert!(b_fires(scalar(1.0, DimensionVector::LENGTH), Value::Int(1)));
    }

    #[test]
    fn option_some_compares_its_payload() {
        assert!(!b_fires(some(Value::Int(1)), some(Value::Real(1.0))));
        assert!(b_fires(some(Value::Int(1)), Value::Option(None)));
    }

    #[test]
    fn an_absent_or_undef_field_is_silent() {
        assert_eq!(DECL.check(&without("b"), &defaults()), Ok(vec![]));
        assert_eq!(DECL.check(&actual_with_b(Value::Undef), &defaults()), Ok(vec![]));
    }

    #[test]
    fn a_defaultless_param_fires_on_presence() {
        let err = DECL.check(&defaults(), &without("b")).unwrap_err();
        assert_eq!(err.param, "b");
        assert_eq!(err.default, None);
    }

    #[test]
    fn an_honored_param_off_its_default_never_fires() {
        assert_eq!(DECL.check(&actual(&[("a", Value::Int(99))]), &defaults()), Ok(vec![]));
    }

    // ── diagnostics ──────────────────────────────────────────────────────

    #[test]
    fn not_honored_is_a_coded_error_naming_struct_param_value_trampoline_and_owner() {
        let err = DECL
            .check(&actual(&[("b", Value::Int(7))]), &defaults())
            .unwrap_err();
        let d = err.to_error();
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code, Some(DiagnosticCode::ParamNotHonored));
        for needle in ["E_PARAM_NOT_HONORED", "Opts.b = 7", DECL.trampoline, "#1234"] {
            assert!(d.message.contains(needle), "{needle:?} missing from {:?}", d.message);
        }
        assert_eq!(err.to_string(), d.message);
    }

    #[test]
    fn not_honored_for_a_defaultless_param_says_it_declares_none() {
        let d = DECL.check(&defaults(), &without("b")).unwrap_err().to_error();
        assert!(d.message.contains("it declares no default"), "{:?}", d.message);
    }

    #[test]
    fn not_applicable_is_a_coded_warning_naming_struct_param_trampoline_and_reason() {
        let warnings = DECL
            .check(&actual(&[("d", Value::Real(2.0))]), &defaults())
            .unwrap();
        let d = warnings[0].to_warning();
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.code, Some(DiagnosticCode::ParamNotApplicable));
        for needle in [
            "W_PARAM_NOT_APPLICABLE",
            "Opts.d = 2",
            DECL.trampoline,
            "meaningless in a lumped model",
        ] {
            assert!(d.message.contains(needle), "{needle:?} missing from {:?}", d.message);
        }
    }

    // ── check_partition() ────────────────────────────────────────────────

    #[test]
    fn a_declaration_covering_exactly_the_params_partitions_them() {
        assert_eq!(DECL.check_partition(&["a", "b", "c", "d"]), Ok(()));
        assert_eq!(DECL.check_partition(&["d", "c", "b", "a"]), Ok(()));
    }

    #[test]
    fn an_undeclared_structure_param_is_missing() {
        let err = DECL.check_partition(&["a", "b", "c", "d", "e"]).unwrap_err();
        assert_eq!(err.missing, vec!["e".to_string()]);
        assert!(err.overlapping.is_empty() && err.stale.is_empty(), "{err:?}");
    }

    #[test]
    fn a_declared_param_the_structure_lacks_is_stale() {
        let err = DECL.check_partition(&["a", "b", "d"]).unwrap_err();
        assert_eq!(err.stale, vec!["c".to_string()]);
        assert!(err.overlapping.is_empty() && err.missing.is_empty(), "{err:?}");
    }

    #[test]
    fn a_param_in_two_sets_is_overlapping() {
        const TWICE: HonoredSetDeclaration = HonoredSetDeclaration {
            honored: &["a"],
            ignored: &[IgnoredParam { param: "a", owner: 1 }],
            not_applicable: &[],
            ..DECL
        };
        let err = TWICE.check_partition(&["a"]).unwrap_err();
        assert_eq!(err.overlapping, vec!["a".to_string()]);
    }

    #[test]
    fn the_partition_error_names_every_offending_param() {
        const BROKEN: HonoredSetDeclaration = HonoredSetDeclaration {
            honored: &["twice_p", "kept_p"],
            ignored: &[
                IgnoredParam { param: "twice_p", owner: 1 },
                IgnoredParam { param: "stale_p", owner: 2 },
            ],
            not_applicable: &[],
            ..DECL
        };
        let err = BROKEN.check_partition(&["twice_p", "kept_p", "missing_p"]).unwrap_err();
        let shown = err.to_string();
        for needle in ["twice_p", "missing_p", "stale_p", "Opts"] {
            assert!(shown.contains(needle), "{needle:?} missing from {shown:?}");
        }
    }
}
