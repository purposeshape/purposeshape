//! Test-only check shared by reify-stdlib's INV-PD-2 C1′ field-disposition
//! declarations (`docs/prds/v0_6/result-field-vacuity-closure.md` §4).
//!
//! A reify-stdlib producer is an `eval_builtin`, which has no compute-dispatch
//! entry to look up, so a declaration's producer is proven real by running it:
//! the caller obtains the value through `crate::eval_builtin(decl.producer, ..)`
//! and hands the instance it checks to [`assert_builtin_declaration_holds`].
//!
//! One producer is a `.ri` fn rather than a builtin: `flexure_compliance`,
//! whose body calls the builtin `__flexure_compliance_get`. Its test proves the
//! name against the compiled prelude instead
//! (`reify_test_support::stdlib_prelude::function(decl.producer)`), checks the
//! fn returns `decl.structure`, and runs the builtin that fn's body calls.

use reify_ir::Value;
use reify_ir::field_disposition::FieldDispositionDeclaration;
use reify_test_support::result_parity::{prelude_disposition_partition, prelude_key_set_parity};

/// Asserts `decl` holds (INV-PD-2 C1′) against `produced`, an instance its
/// producer wrote: `decl` partitions the fields its structure declares in the
/// compiled prelude, and `produced` is a `decl.structure` instance writing
/// exactly those fields.
///
/// # Panics
///
/// Naming the declaration, when any of the three fails.
pub(crate) fn assert_builtin_declaration_holds(
    decl: &FieldDispositionDeclaration,
    produced: &Value,
) {
    let name = format!("the {} declaration for {}", decl.producer, decl.structure);
    assert_eq!(prelude_disposition_partition(decl), Ok(()), "{name}");
    match produced {
        Value::StructureInstance(data) => assert_eq!(
            data.type_name, decl.structure,
            "{name}: its producer wrote another structure"
        ),
        other => panic!("{name}: its producer wrote no structure instance: {other:?}"),
    }
    assert_eq!(
        prelude_key_set_parity(produced, &[]),
        Ok(()),
        "{name}: the written fields"
    );
}

// Redundant for the compiler (lib.rs reaches this file only through
// `#[cfg(test)] mod disposition_test_support;`), but the reify-audit PVAC/PDROP
// declaration scope reads each file on its own, so this gate is what keeps
// the fixture declarations below from reading as production ones.
#[cfg(test)]
mod tests {
    use reify_ir::field_disposition::FieldDispositionDeclaration;
    use reify_ir::{PersistentMap, StructureInstanceData, Value};

    use super::assert_builtin_declaration_holds;
    use crate::dynamics::mass_props::MassProperties;

    /// A `MassProperties` declaration that partitions the structure, so only
    /// the checks on the produced value can fail.
    const PARTITIONING: FieldDispositionDeclaration = FieldDispositionDeclaration {
        producer: "point_mass",
        structure: "MassProperties",
        populated: &["mass", "com", "inertia"],
        degraded: &[],
        allowlisted: &[],
    };

    /// A `MassProperties` declaration that leaves `inertia` out of every set.
    const MISSING_INERTIA: FieldDispositionDeclaration = FieldDispositionDeclaration {
        producer: "point_mass",
        structure: "MassProperties",
        populated: &["mass", "com"],
        degraded: &[],
        allowlisted: &[],
    };

    /// The helper reds on a declaration that fails to partition its structure,
    /// even when the produced instance writes exactly the declared fields.
    #[test]
    #[should_panic(expected = "the point_mass declaration for MassProperties")]
    fn assert_builtin_declaration_holds_rejects_a_declaration_missing_a_field() {
        let produced = MassProperties {
            mass: 1.0,
            com: [0.0; 3],
            inertia: [[0.0; 3]; 3],
        }
        .to_value();
        assert_builtin_declaration_holds(&MISSING_INERTIA, &produced);
    }

    /// The helper reds when the produced instance is of another structure than
    /// the one the declaration names, even though the declaration partitions.
    #[test]
    #[should_panic(
        expected = "the point_mass declaration for MassProperties: its producer wrote another structure"
    )]
    fn assert_builtin_declaration_holds_rejects_an_instance_of_another_structure() {
        let fields: PersistentMap<String, Value> = [
            ("mass".to_string(), Value::Real(1.0)),
            ("com".to_string(), Value::Undef),
            ("inertia".to_string(), Value::Undef),
        ]
        .into_iter()
        .collect();
        let produced = Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
            "StressInvariants",
            fields,
        )));
        assert_builtin_declaration_holds(&PARTITIONING, &produced);
    }

    /// The helper reds when the producer wrote no structure instance at all.
    #[test]
    #[should_panic(
        expected = "the point_mass declaration for MassProperties: its producer wrote no structure instance"
    )]
    fn assert_builtin_declaration_holds_rejects_a_non_instance() {
        assert_builtin_declaration_holds(&PARTITIONING, &Value::Undef);
    }
}
