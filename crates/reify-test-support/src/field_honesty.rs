#[cfg(test)]
mod tests {
    use super::*;
    use reify_ir::field_disposition::{
        AllowlistedField, DegradedField, FieldDispositionDeclaration,
    };
    use reify_ir::{StructureInstanceData, Value};

    #[rustfmt::skip]
    const DECL: FieldDispositionDeclaration = FieldDispositionDeclaration {
        producer: "test::producer",
        structure: "Res",
        populated: &["a"],
        degraded: &[
            DegradedField { field: "b", reason: "no b on this path", upgrade: None },
        ],
        allowlisted: &[
            AllowlistedField { field: "c", owner: 1234 },
        ],
    };

    /// A registry-free `structure` instance writing exactly `fields`.
    fn instance(structure: &str, fields: &[(&str, Value)]) -> Value {
        Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
            structure,
            fields
                .iter()
                .map(|(name, value)| (name.to_string(), value.clone()))
                .collect(),
        )))
    }

    /// A registry-free `Res` instance writing exactly `fields`.
    fn res(fields: &[(&str, Value)]) -> Value {
        instance("Res", fields)
    }

    /// A `Res` whose populated `a` holds `a` and whose degraded `b` holds `b`.
    fn res_with(a: Value, b: Value) -> Value {
        res(&[("a", a), ("b", b), ("c", Value::Real(7.0))])
    }

    /// The witness the hermetic tests hold `a` to: a finite `Real` above zero.
    fn finite_positive(value: &Value) -> bool {
        matches!(value, Value::Real(x) if x.is_finite() && *x > 0.0)
    }

    fn a_is_finite_positive() -> Witness<'static> {
        Witness {
            field: "a",
            holds: &finite_positive,
        }
    }

    fn offender(field: &'static str, value: &str) -> (&'static str, String) {
        (field, value.to_string())
    }

    #[test]
    fn a_degraded_field_written_undef_passes() {
        assert_eq!(
            degraded_fields_are_undef(&DECL, &res_with(Value::Real(1.0), Value::Undef)),
            Ok(())
        );
    }

    #[test]
    fn a_degraded_field_written_real_zero_is_not_undef() {
        let violation =
            degraded_fields_are_undef(&DECL, &res_with(Value::Real(1.0), Value::Real(0.0)))
                .expect_err("a zero masquerading as a measured value must be reported");
        assert_eq!(violation.not_undef, [offender("b", "Real(0.0)")]);
        assert!(violation.unwritten.is_empty(), "{violation:?}");
    }

    #[test]
    fn a_degraded_field_written_an_empty_list_is_not_undef() {
        let violation =
            degraded_fields_are_undef(&DECL, &res_with(Value::Real(1.0), Value::List(vec![])))
                .expect_err("an empty list standing in for an uncomputed one must be reported");
        assert_eq!(violation.not_undef, [offender("b", "List([])")]);
    }

    #[test]
    fn an_absent_degraded_field_is_unwritten() {
        let violation = degraded_fields_are_undef(
            &DECL,
            &res(&[("a", Value::Real(1.0)), ("c", Value::Undef)]),
        )
        .expect_err("a degraded field the value does not write must be reported");
        assert_eq!(violation.unwritten, ["b"]);
        assert!(violation.not_undef.is_empty(), "{violation:?}");
    }

    #[test]
    fn an_allowlisted_field_holding_a_fake_is_not_checked() {
        let value = res(&[
            ("a", Value::Real(1.0)),
            ("b", Value::Undef),
            ("c", Value::Real(0.0)),
        ]);
        assert_eq!(degraded_fields_are_undef(&DECL, &value), Ok(()));
        assert_eq!(
            populated_fields_are_witnessed(&DECL, &value, &[a_is_finite_positive()]),
            Ok(())
        );
    }

    #[test]
    fn a_populated_field_meeting_its_witness_passes() {
        assert_eq!(
            populated_fields_are_witnessed(
                &DECL,
                &res_with(Value::Real(2.5), Value::Undef),
                &[a_is_finite_positive()]
            ),
            Ok(())
        );
    }

    #[test]
    fn a_populated_field_with_no_witness_is_unwitnessed() {
        let violation =
            populated_fields_are_witnessed(&DECL, &res_with(Value::Real(2.5), Value::Undef), &[])
                .expect_err("every populated field must be witnessed");
        assert_eq!(violation.unwitnessed, ["a"]);
        assert!(violation.failed_witness.is_empty(), "{violation:?}");
    }

    #[test]
    fn a_witness_for_a_non_populated_field_is_stale() {
        let violation = populated_fields_are_witnessed(
            &DECL,
            &res_with(Value::Real(2.5), Value::Undef),
            &[
                a_is_finite_positive(),
                Witness {
                    field: "b",
                    holds: &finite_positive,
                },
            ],
        )
        .expect_err("a witness for a degraded field must be reported stale");
        assert_eq!(violation.stale_witnesses, ["b"]);
        assert!(violation.unwitnessed.is_empty(), "{violation:?}");
    }

    #[test]
    fn a_second_witness_for_one_field_is_stale() {
        let violation = populated_fields_are_witnessed(
            &DECL,
            &res_with(Value::Real(2.5), Value::Undef),
            &[a_is_finite_positive(), a_is_finite_positive()],
        )
        .expect_err("a field has exactly one witness");
        assert_eq!(violation.stale_witnesses, ["a"]);
        assert!(violation.failed_witness.is_empty(), "{violation:?}");
    }

    #[test]
    fn a_real_zero_failing_its_witness_is_reported_with_its_value() {
        let violation = populated_fields_are_witnessed(
            &DECL,
            &res_with(Value::Real(0.0), Value::Undef),
            &[a_is_finite_positive()],
        )
        .expect_err("a zero norm must fail a finite-and-positive witness");
        assert_eq!(violation.failed_witness, [offender("a", "Real(0.0)")]);
    }

    #[test]
    fn an_undef_populated_field_fails_a_witness_rejecting_undef() {
        let violation = populated_fields_are_witnessed(
            &DECL,
            &res_with(Value::Undef, Value::Undef),
            &[a_is_finite_positive()],
        )
        .expect_err("an Undef populated field must fail a witness that rejects Undef");
        assert_eq!(violation.failed_witness, [offender("a", "Undef")]);
    }

    #[test]
    fn an_absent_populated_field_is_unwritten() {
        let violation = populated_fields_are_witnessed(
            &DECL,
            &res(&[("b", Value::Undef), ("c", Value::Undef)]),
            &[a_is_finite_positive()],
        )
        .expect_err("a populated field the value does not write must be reported");
        assert_eq!(violation.unwritten, ["a"]);
        assert!(violation.failed_witness.is_empty(), "{violation:?}");
    }

    #[test]
    fn the_display_names_producer_structure_and_each_offender() {
        let violation = populated_fields_are_witnessed(
            &DECL,
            &res_with(Value::Real(0.0), Value::Undef),
            &[
                a_is_finite_positive(),
                Witness {
                    field: "b",
                    holds: &finite_positive,
                },
            ],
        )
        .expect_err("a failed and a stale witness must be reported");
        let rendered = violation.to_string();
        for needle in ["test::producer", "Res", "a = Real(0.0)", "stale", "b"] {
            assert!(
                rendered.contains(needle),
                "{rendered:?} must name {needle:?}"
            );
        }
    }

    #[test]
    #[should_panic(
        expected = "test::producer's declaration is for Res, but the value checked is a Other instance"
    )]
    fn a_value_of_another_structure_panics_naming_both() {
        let _ = degraded_fields_are_undef(&DECL, &instance("Other", &[]));
    }

    #[test]
    #[should_panic(
        expected = "test::producer's declaration is for Res, but the value checked is Real(1.0)"
    )]
    fn a_non_structure_value_panics_naming_it() {
        let _ = populated_fields_are_witnessed(&DECL, &Value::Real(1.0), &[]);
    }
}
