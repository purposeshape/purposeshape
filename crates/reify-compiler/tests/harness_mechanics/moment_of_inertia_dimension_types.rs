//! Compiler-side dimension resolution tests for `MomentOfInertia`, re-dimensioned
//! to kg·m²/rad² by task #5844 under the #5825 ruling (Leo 2026-07-30).
//!
//! The positive test folds the compound literal through
//! `common::stdlib_param_si_value` and pins both the SI magnitude and the
//! dimension. The negative test pins that the mass second moment spelling
//! (kg·m², what a geometry kernel integrates) is NOT a rotational inertia.

use crate::common;

use reify_core::{DimensionVector, Severity};

/// Compile `structure def S { param x : <ty> = <literal> }` and return its
/// Error-severity diagnostics.
///
/// `common::stdlib_param_si_value` cannot be used for a negative test — it
/// asserts `errs.is_empty()` internally and would panic on the very diagnostic
/// these tests are looking for.
fn param_errors(param_type: &str, literal: &str) -> Vec<String> {
    let source = format!(
        "structure def S {{ param x : {} = {} }}",
        param_type, literal
    );
    common::compile_with_stdlib_helper(&source)
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

/// The rad = 1 erasure: `2.5kg*m^2/rad^2` keeps its SI magnitude exactly.
#[test]
fn moment_of_inertia_param_resolves_and_folds() {
    let (si, dim) = common::stdlib_param_si_value("MomentOfInertia", "2.5kg*m^2/rad^2");
    assert_eq!(si, 2.5, "2.5 kg·m²/rad² should fold to si_value 2.5");
    assert_eq!(
        dim,
        DimensionVector::MOMENT_OF_INERTIA,
        "dimension must equal MOMENT_OF_INERTIA (kg·m²·rad⁻²)"
    );
}

/// `1kg*m^2` is the mass second moment, not a rotational inertia — declaring
/// it as one must be an error. Asserts on Error presence, not wording.
#[test]
fn moment_of_inertia_param_rejects_the_mass_second_moment_spelling() {
    let errs = param_errors("MomentOfInertia", "1kg*m^2");
    assert!(
        !errs.is_empty(),
        "`param x : MomentOfInertia = 1kg*m^2` must be rejected: kg·m² is the mass \
         second moment, while a rotational inertia is kg·m²/rad², so that ½·I·ω² \
         closes on Energy and I·α on Torque. Task #5825, ruled 2026-07-30."
    );
}

/// The product idiom stays legal once it divides out the two radians.
#[test]
fn moment_of_inertia_param_accepts_the_hand_rolled_crossing() {
    let errs = param_errors("MomentOfInertia", "1kg * 1m * 1m / (1rad * 1rad)");
    assert!(
        errs.is_empty(),
        "`1kg * 1m * 1m / (1rad * 1rad)` is a MomentOfInertia and must be accepted; \
         got: {errs:?}"
    );
}
