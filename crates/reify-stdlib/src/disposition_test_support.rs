//! Test-only check shared by reify-stdlib's INV-PD-2 C1′ field-disposition
//! declarations (`docs/prds/v0_6/result-field-vacuity-closure.md` §4).
//!
//! A reify-stdlib producer is an `eval_builtin`, which has no compute-dispatch
//! entry to look up, so a declaration's producer is proven real by running it:
//! the caller obtains the value through `crate::eval_builtin(decl.producer, ..)`
//! and hands the instance it checks to [`assert_builtin_declaration_holds`].

mod tests {
    use reify_ir::field_disposition::FieldDispositionDeclaration;

    use super::assert_builtin_declaration_holds;
    use crate::dynamics::mass_props::MassProperties;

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
}
