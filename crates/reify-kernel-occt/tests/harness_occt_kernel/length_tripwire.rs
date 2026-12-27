//! The C4 kernel LENGTH tripwire through the real OCCT path: bare LENGTH inputs are
//! reported (and, when armed, panic in debug), dimensioned ones are not, and the
//! deliberately-ungated fields stay ungated.

use crate::support::{assert_ungated_fields_are_bare, make_box_20_10_5};
use reify_ir::{GeometryHandleId, GeometryOp, Value};
use reify_kernel_occt::OcctKernel;
use reify_test_support::quantities::metres;

// ── C4 kernel LENGTH tripwire (task #5751) ───────────────────────────────
//
// Boundary rows 13/14 of `docs/prds/v0_6/units-length-gate-completion.md`
// through the real OCCT path. The tripwire is a DETECTOR, never a gate.
//
// Every kernel here is built with `OcctKernel::new()` on the TEST THREAD
// (as `make_box_20_10_5` already does) rather than through
// `OcctKernelHandle`, whose worker thread would not see the thread-local
// arm.

/// A `LinearPattern2D` of `target`, whose two spacings are still `Value`s. The
/// arm resolves `target` before it extracts them, so `target` must be a real
/// handle.
fn linear_pattern_2d_spaced(target: GeometryHandleId, spacings: [Value; 2]) -> GeometryOp {
    let [spacing1, spacing2] = spacings;
    GeometryOp::LinearPattern2D {
        target,
        direction1: [1.0, 0.0, 0.0],
        count1: 2,
        spacing1,
        direction2: [0.0, 1.0, 0.0],
        count2: 2,
        spacing2,
    }
}

/// End-to-end wiring proof through `OcctKernel::execute`: one diagnostic
/// per bare LinearPattern2D spacing, naming the op kind and that field.
#[test]
fn occt_execute_linear_pattern_2d_bare_spacings_emits_tripwire_diagnostics() {
    reify_test_support::prime_tracing_callsite_cache();

    let mut kernel = OcctKernel::new();
    let target = make_box_20_10_5(&mut kernel);
    let op = linear_pattern_2d_spaced(target, [Value::Real(40.0), Value::Real(20.0)]);
    let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
    let result = tracing::subscriber::with_default(subscriber, || kernel.execute(&op));

    capture.assert_count_and_any_message_contains(2, "LinearPattern2D");
    capture.assert_any_event_field_contains("field", "spacing1");
    capture.assert_any_event_field_contains("field", "spacing2");
    assert!(
        result.is_ok(),
        "the tripwire is a detector, not a gate: {result:?}"
    );
}

/// Negative control: dimensioned LENGTH inputs emit ZERO diagnostics.
#[test]
fn occt_execute_dimensioned_linear_pattern_2d_emits_no_tripwire_diagnostic() {
    reify_test_support::prime_tracing_callsite_cache();

    let mut kernel = OcctKernel::new();
    let target = make_box_20_10_5(&mut kernel);
    let op = linear_pattern_2d_spaced(target, [Value::length(40.0), Value::length(20.0)]);
    let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
    let result = tracing::subscriber::with_default(subscriber, || kernel.execute(&op));

    capture.assert_count(0);
    assert!(result.is_ok(), "{result:?}");
}

/// Boundary row 13 through the real OCCT path, half 1 (op kind).
///
/// `#[cfg(debug_assertions)]` is mandatory on a `#[should_panic]` test for
/// a debug-only assertion — see the rule documented at
/// `crates/reify-kernel-occt/src/lib.rs` `mod tests` (the three
/// `"must be a parent_handle key"` tests).
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "LinearPattern2D")]
fn occt_armed_bare_length_panics_naming_the_op_kind() {
    let mut kernel = OcctKernel::new();
    let target = make_box_20_10_5(&mut kernel);
    let _g = reify_ir::arm_length_tripwire_assert();
    let _ = kernel.execute(&linear_pattern_2d_spaced(
        target,
        [Value::Real(40.0), Value::Real(20.0)],
    ));
}

/// Boundary row 13 through the real OCCT path, half 2 (field name).
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "spacing1")]
fn occt_armed_bare_length_panics_naming_the_field() {
    let mut kernel = OcctKernel::new();
    let target = make_box_20_10_5(&mut kernel);
    let _g = reify_ir::arm_length_tripwire_assert();
    let _ = kernel.execute(&linear_pattern_2d_spaced(
        target,
        [Value::Real(40.0), Value::Real(20.0)],
    ));
}

/// Regression teeth: a migration that retypes `CircularPattern.angle` to
/// a dimensioned `Value` (task 5781's exact shape) must red here instead
/// of leaving `occt_non_length_fields_stay_ungated` green with its
/// premise silently gone.
#[test]
#[should_panic(expected = "CircularPattern.angle")]
fn ungated_fixture_guard_reds_on_a_dimensioned_circular_pattern_angle() {
    assert_ungated_fields_are_bare(&GeometryOp::CircularPattern {
        target: GeometryHandleId(1),
        axis_origin: [0.0; 3],
        axis_dir: [0.0, 0.0, 1.0],
        count: 2,
        angle: Value::angle(std::f64::consts::PI),
    });
}

/// Closes the guard's own vacuity hole: an op kind it does not
/// recognise must fail loudly rather than silently assert nothing.
#[test]
#[should_panic(expected = "no deliberately-ungated field")]
fn ungated_fixture_guard_reds_on_an_op_with_no_ungated_field() {
    assert_ungated_fields_are_bare(&GeometryOp::CircleProfile {
        radius: metres(1.0),
    });
}

/// The anti-over-reach control: the ONE deliberately ungated OCCT field.
///
/// `execute()` reads 4 fields from a `Value`, split 4 = 3 + 1. The 1 is
/// `CircularPattern.angle` — ANGLE, which is PRD 3's surface, not this one —
/// and it must stay on the plain, context-free `extract_f64`.
///
/// Without this control a blanket conversion of all 4 sites would pass
/// every other test in this module.
///
/// Bareness of the fixture below is ENFORCED by
/// `assert_ungated_fields_are_bare`, not merely asserted in a comment:
/// the control cannot pass vacuously if the fixture is later dimensioned.
#[test]
fn occt_non_length_fields_stay_ungated() {
    reify_test_support::prime_tracing_callsite_cache();

    /// Assert no captured WARN names `field` in its message or its
    /// structured `field` value.
    fn assert_no_warn_for_field(capture: &reify_test_support::WarnCapture, field: &str) {
        for fields in capture.fields_by_event() {
            assert_ne!(
                fields.get("field").map(String::as_str),
                Some(field),
                "{field} must stay on the ungated extract_f64; captured: {:?}",
                capture.messages()
            );
        }
    }

    // A bare `Value::Real`: had the field been converted, a
    // `field = "angle"` warn would appear.
    let mut kernel = OcctKernel::new();
    let target = make_box_20_10_5(&mut kernel);
    let circular_pattern = GeometryOp::CircularPattern {
        target,
        axis_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        count: 2,
        // Stays bare deliberately — task 5777. ε (5781) migrates
        // `circular_pattern` angles, but NOT this one: it is a control
        // for the ungated-field split, not a corpus fixture, and bareness
        // is enforced below by
        // `assert_ungated_fields_are_bare`. See
        // docs/notes/angle-literal-migration-ledger.md §1.2.1.
        angle: Value::Real(std::f64::consts::PI),
    };
    assert_ungated_fields_are_bare(&circular_pattern);
    let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
    tracing::subscriber::with_default(subscriber, || {
        let _ = kernel.execute(&circular_pattern);
    });
    assert_no_warn_for_field(&capture, "angle");
}

/// **Full enumeration of the `Value`-typed LENGTH fields (step-9B).**
///
/// The completeness check for the LENGTH sites of `execute()` that still read
/// a `Value`, proved by OBSERVATION rather than by asserting a table against
/// itself: every one of those LENGTH-semantic `(op, field)` pairs is driven through
/// `OcctKernel::execute` with a bare `Value::Real` in the field under test
/// and a properly dimensioned value in every other length field of the same
/// op, so exactly ONE diagnostic is expected and it must name that exact op
/// kind and field.
///
/// Assertions are on the emitted WARN only, never on the `Result`: the
/// tripwire fires before the OCCT call, so a downstream geometric failure
/// cannot invalidate the assertion — and asserting on `Result` would make
/// this test hostage to OCCT behaviour.
///
/// A site left on the plain context-free `extract_f64` fails here.
#[test]
fn occt_every_length_field_is_gated() {
    reify_test_support::prime_tracing_callsite_cache();

    let mut kernel = OcctKernel::new();
    // Both arms resolve their target BEFORE extraction, so it must be a valid
    // handle.
    let target = make_box_20_10_5(&mut kernel);

    let cases: Vec<(GeometryOp, &str, &str)> = vec![
        (
            GeometryOp::LinearPattern {
                    target,
                    direction: [1.0, 0.0, 0.0],
                    count: 2,
                    spacing: Value::Real(1.0),
            },
            "LinearPattern",
            "spacing",
        ),
        (
            GeometryOp::LinearPattern2D {
                    target,
                    direction1: [1.0, 0.0, 0.0],
                    count1: 2,
                    direction2: [0.0, 1.0, 0.0],
                    count2: 2,
                    spacing1: Value::Real(1.0),
                    spacing2: Value::length(2.0),
            },
            "LinearPattern2D",
            "spacing1",
        ),
        (
            GeometryOp::LinearPattern2D {
                    target,
                    direction1: [1.0, 0.0, 0.0],
                    count1: 2,
                    direction2: [0.0, 1.0, 0.0],
                    count2: 2,
                    spacing1: Value::length(1.0),
                    spacing2: Value::Real(2.0),
            },
            "LinearPattern2D",
            "spacing2",
        ),
    ];
    assert_eq!(
        cases.len(),
        3,
        "execute()'s LENGTH-semantic (op, field) pairs still read from a `Value`: \
         the pattern spacings"
    );

    for (op, op_kind, field) in cases {
        let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
        tracing::subscriber::with_default(subscriber, || {
            let _ = kernel.execute(&op);
        });
        capture.assert_count_and_any_message_contains(1, op_kind);
        capture.assert_any_event_field_contains("op_kind", op_kind);
        capture.assert_any_event_field_contains("field", field);
        // Step-9D's per-kernel half: the kernel emits the SHARED formatter's
        // string verbatim, never a re-rolled literal.
        assert_eq!(
            capture.messages()[0],
            reify_ir::check_length_field(op_kind, field, &Value::Real(1.0))
                .expect("a bare Real is a violation"),
            "{op_kind}.{field}: message drifted from the shared formatter"
        );
    }
}

/// **Release contract, boundary row 14 (step-9C).**
///
/// In a release build the assertion is compiled out entirely, so even with
/// the arm held a bare-`Value::Real` `execute` must (i) not panic,
/// (ii) still emit the diagnostic naming op kind and field, and (iii) return
/// the SAME disposition as the dimensioned control.
///
/// This is the half a debug-only test cannot reach. It executes for real on
/// the merge gate, which forces `--profile both` (`scripts/verify.sh`,
/// `DF_VERIFY_ROLE=merge`).
#[cfg(not(debug_assertions))]
#[test]
fn occt_release_armed_bare_length_reports_without_panicking() {
    reify_test_support::prime_tracing_callsite_cache();

    let _g = reify_ir::arm_length_tripwire_assert();
    assert!(reify_ir::length_tripwire_assert_armed());

    let mut kernel = OcctKernel::new();
    let target = make_box_20_10_5(&mut kernel);
    let bare_op = linear_pattern_2d_spaced(target, [Value::Real(40.0), Value::Real(20.0)]);
    let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
    let bare = tracing::subscriber::with_default(subscriber, || kernel.execute(&bare_op));

    capture.assert_count_and_any_message_contains(2, "LinearPattern2D");
    capture.assert_any_event_field_contains("field", "spacing1");

    // Same SI magnitudes, properly dimensioned: the disposition must match.
    let control = kernel.execute(&linear_pattern_2d_spaced(
        target,
        [Value::length(40.0), Value::length(20.0)],
    ));
    assert_eq!(
        bare.is_ok(),
        control.is_ok(),
        "armed release build changed the accept/reject disposition: \
         bare={bare:?} control={control:?}"
    );
}
