//! INV-PD-2's test-side value-honesty checks of a producer's output against its
//! C1′ field-disposition declaration (`docs/prds/v0_6/result-field-vacuity-closure.md`
//! §4 C2′, §5 V7/V8). Sibling of [`crate::result_parity`], which checks the
//! declared field SET.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;

use reify_ir::field_disposition::FieldDispositionDeclaration;
use reify_ir::{PersistentMap, Value};

/// A predicate a populated field's value must meet to count as the solve's own
/// value rather than a plausible fake.
pub struct Witness<'a> {
    pub field: &'static str,
    pub holds: &'a dyn Fn(&Value) -> bool,
}

/// How a producer's output breaks its declaration's value-honesty contract.
/// Each offender keeps its field and, where the field was written, its value's
/// `Debug` form; fields keep their declaration order, witnesses theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HonestyViolation {
    pub producer: &'static str,
    pub structure: &'static str,
    /// Degraded or populated fields the value does not write.
    pub unwritten: Vec<&'static str>,
    /// Degraded fields written as something other than `Undef`.
    pub not_undef: Vec<(&'static str, String)>,
    /// Populated fields no witness covers.
    pub unwitnessed: Vec<&'static str>,
    /// Witnesses naming a field outside the populated set, or a field an
    /// earlier witness already covers.
    pub stale_witnesses: Vec<&'static str>,
    /// Populated fields whose value fails their witness.
    pub failed_witness: Vec<(&'static str, String)>,
}

impl HonestyViolation {
    fn new(decl: &FieldDispositionDeclaration) -> Self {
        Self {
            producer: decl.producer,
            structure: decl.structure,
            unwritten: Vec::new(),
            not_undef: Vec::new(),
            unwitnessed: Vec::new(),
            stale_witnesses: Vec::new(),
            failed_witness: Vec::new(),
        }
    }

    fn into_result(self) -> Result<(), Box<Self>> {
        if self.unwritten.is_empty()
            && self.not_undef.is_empty()
            && self.unwitnessed.is_empty()
            && self.stale_witnesses.is_empty()
            && self.failed_witness.is_empty()
        {
            Ok(())
        } else {
            Err(Box::new(self))
        }
    }
}

impl fmt::Display for HonestyViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let valued = |offenders: &[(&str, String)]| {
            offenders
                .iter()
                .map(|(field, value)| format!("{field} = {value}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        write!(
            f,
            "{}'s {}: unwritten [{}], not undef [{}], unwitnessed [{}], \
             stale witnesses [{}], failed witness [{}]",
            self.producer,
            self.structure,
            self.unwritten.join(", "),
            valued(&self.not_undef),
            self.unwitnessed.join(", "),
            self.stale_witnesses.join(", "),
            valued(&self.failed_witness),
        )
    }
}

impl std::error::Error for HonestyViolation {}

/// V7 / C2′: every `decl.degraded` field is written, and written as
/// `Value::Undef`. Allowlisted fields are not checked: C1′ tolerates their value
/// under a live owner.
///
/// # Panics
///
/// When `value` is not a `decl.structure` instance: a broken test
/// precondition, not a violation.
pub fn degraded_fields_are_undef(
    decl: &FieldDispositionDeclaration,
    value: &Value,
) -> Result<(), Box<HonestyViolation>> {
    let fields = declared_instance_fields(decl, value);
    let mut violation = HonestyViolation::new(decl);
    for degraded in decl.degraded {
        match fields.get(degraded.field) {
            None => violation.unwritten.push(degraded.field),
            Some(Value::Undef) => {}
            Some(written) => violation
                .not_undef
                .push((degraded.field, format!("{written:?}"))),
        }
    }
    violation.into_result()
}

/// V8: every `decl.populated` field is written, has exactly one witness in
/// `witnesses` and satisfies it. A witness naming a field outside
/// `decl.populated`, or a field an earlier witness covers, is stale.
///
/// # Panics
///
/// When `value` is not a `decl.structure` instance: a broken test
/// precondition, not a violation.
pub fn populated_fields_are_witnessed(
    decl: &FieldDispositionDeclaration,
    value: &Value,
    witnesses: &[Witness],
) -> Result<(), Box<HonestyViolation>> {
    let fields = declared_instance_fields(decl, value);
    let mut violation = HonestyViolation::new(decl);
    let mut by_field: BTreeMap<&str, &Witness> = BTreeMap::new();
    for witness in witnesses {
        let populated = decl.populated.contains(&witness.field);
        match by_field.entry(witness.field) {
            Entry::Vacant(slot) if populated => {
                slot.insert(witness);
            }
            _ => violation.stale_witnesses.push(witness.field),
        }
    }
    for &field in decl.populated {
        let witness = by_field.get(field);
        if witness.is_none() {
            violation.unwitnessed.push(field);
        }
        match (fields.get(field), witness) {
            (None, _) => violation.unwritten.push(field),
            (Some(written), Some(witness)) if !(witness.holds)(written) => violation
                .failed_witness
                .push((field, format!("{written:?}"))),
            _ => {}
        }
    }
    violation.into_result()
}

/// The fields of `value`, which must be a `decl.structure` instance.
///
/// # Panics
///
/// When it is not, naming `decl`'s producer and structure and what `value` is.
fn declared_instance_fields<'v>(
    decl: &FieldDispositionDeclaration,
    value: &'v Value,
) -> &'v PersistentMap<String, Value> {
    let actual = match value {
        Value::StructureInstance(data) if data.type_name == decl.structure => {
            return &data.fields;
        }
        Value::StructureInstance(data) => format!("a {} instance", data.type_name),
        other => format!("{other:?}"),
    };
    panic!(
        "{}'s declaration is for {}, but the value checked is {actual}",
        decl.producer, decl.structure
    );
}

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
        let violation =
            degraded_fields_are_undef(&DECL, &res(&[("a", Value::Real(1.0)), ("c", Value::Undef)]))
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
        for needle in [
            "test::producer",
            "Res",
            "failed witness [a = Real(0.0)]",
            "stale witnesses [b]",
        ] {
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
