//! Per-op argument decode and validation shared by `OcctKernel::execute` and
//! the `*_with_history` primitives.

use reify_ir::{GeometryError, GeometryOp, QueryError, Value};

use crate::ffi::ffi::Point3;
use crate::floor_constants::{RUST_ANGLE_ABS_MIN, RUST_AXIS_MAG_SQ_MIN};

/// Extract an f64 from a Value (Int, Real, or Scalar → SI value).
///
/// Length-semantic fields go through [`extract_length_f64`] instead. This
/// context-free form now serves only the TWO deliberately ungated OCCT fields,
/// `CircularPattern.angle` and `Draft.angle` (ANGLE, PRD 3's surface), each
/// explained by a comment at its call site in `execute.rs`. `HalfSpace`'s
/// normal is no longer one of them: kernel-interface θ₁ types it as plain
/// `f64` components of a decoded `Direction`, so nothing is extracted.
pub(crate) fn extract_f64(v: &Value) -> Result<f64, GeometryError> {
    v.as_f64()
        .ok_or_else(|| GeometryError::OperationFailed("expected numeric value".into()))
}

/// Length-semantic numeric extraction + the C4 kernel LENGTH tripwire.
///
/// Identical accept/reject disposition and `Ok` payload to [`extract_f64`];
/// the only differences are (a) a `tracing::warn!` naming op kind and field
/// when a non-LENGTH value arrives, (b) the opt-in debug assertion, and (c) an
/// `Err` string that names op kind and field instead of the bare
/// `"expected numeric value"`.
///
/// **A tripwire, not a gate** (PRD D5 / ratified decision 4): a violation is
/// *reported* and execution proceeds exactly as before. A fired tripwire means
/// a hole in the eval-layer gate
/// (`reify_eval::geometry_ops::args::named::required_length_value`), not a
/// kernel bug. Canonical rationale, plus the C2 corollary about `GeometryOp`
/// construction routes, lives with the shared classifier in
/// `crates/reify-ir/src/kernel_validation.rs`. Contract:
/// `docs/prds/v0_6/units-length-gate-completion.md` C4/D5, boundary rows 13-14.
///
/// It is the SECOND, INDEPENDENT detection layer: the first is the closure
/// guard, which has landed (leaf ι, #5752:
/// `crates/reify-eval/tests/harness_geometry/units_length_closure_guard.rs`).
/// The closure guard reasons about
/// where a value came from; this observes what actually arrived at the kernel
/// boundary. Neither subsumes the other, so this one keeps working if the
/// first is bypassed or has a hole.
///
/// `OcctKernel::execute` has 13 `Value` extraction sites, split 13 = 11 + 2:
/// the 11 LENGTH-semantic ones (the pattern spacings, the sweep magnitudes and
/// the profile dimensions) come here, while `CircularPattern.angle` and
/// `Draft.angle` (ANGLE — PRD 3's surface) stay on the context-free
/// [`extract_f64`]. The primitive and modify families' LENGTH fields are typed
/// `Length` and read through `.metres()`, and `HalfSpace`'s normal components
/// are plain `f64`, so none of them is extracted.
///
/// The warn is emitted HERE rather than from `reify-ir` because the house
/// pattern for a kernel diagnostic is a `tracing::warn!` whose `target:` names
/// the emitting crate (`reify_kernel_gmsh::repair`,
/// `reify_kernel_manifold::kernel`), and because it keeps `reify-ir` — a
/// dependency of 13+ crates — free of a `tracing` edge. The message string
/// still comes from the single `kernel_validation.rs` formatter, so the two
/// kernels cannot drift.
pub(crate) fn extract_length_f64(
    v: &Value,
    op: &GeometryOp,
    field: &'static str,
) -> Result<f64, GeometryError> {
    let op_kind = op.kind_name();
    if let Some(msg) = reify_ir::check_length_field(op_kind, field, v) {
        tracing::warn!(
            target: "reify_kernel_occt::length_tripwire",
            reason = "non_length_field",
            op_kind = op_kind,
            field = field,
            "{msg}"
        );
    }
    v.as_f64().ok_or_else(|| {
        GeometryError::OperationFailed(reify_ir::non_numeric_kernel_field_message(op_kind, field))
    })
}

/// Validate that `value` is a finite, strictly positive number.
///
/// Returns an `OperationFailed` error with the message
/// `"{label} must be a finite positive value"` if the check fails. `label`
/// is intended to be a specific dimension name (e.g. `"tube outer radius"`,
/// `"pipe radius"`) so the caller does not need to construct bespoke error
/// strings for each dimension.
pub(crate) fn validate_positive_finite(value: f64, label: &str) -> Result<(), GeometryError> {
    if !is_positive_finite(value) {
        return Err(GeometryError::OperationFailed(format!(
            "{label} must be a finite positive value"
        )));
    }
    Ok(())
}

/// Validate that every one of `values` is a finite, strictly positive number.
///
/// For checks whose message is a combined or cross-kernel constant rather
/// than a per-dimension label: returns `OperationFailed(message)` unless every
/// value passes.
pub(crate) fn validate_all_positive_finite(
    values: &[f64],
    message: &str,
) -> Result<(), GeometryError> {
    if !values.iter().all(|&v| is_positive_finite(v)) {
        return Err(GeometryError::OperationFailed(message.into()));
    }
    Ok(())
}

fn is_positive_finite(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// `values` as a validation message prints them: one value bare (`NaN`),
/// several as `[a, b, c]`, each by `f64` Display.
fn render(values: &[f64]) -> String {
    match values {
        [one] => one.to_string(),
        many => format!(
            "[{}]",
            many.iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Validate that every one of `values` is finite (not NaN, not ±Inf).
///
/// Returns `OperationFailed("{label} must be finite: {values}")` otherwise.
/// `label` is `"{op} {field}"` (e.g. `"translate offset"`).
pub(crate) fn validate_finite(values: &[f64], label: &str) -> Result<(), GeometryError> {
    if !values.iter().all(|v| v.is_finite()) {
        return Err(GeometryError::OperationFailed(format!(
            "{label} must be finite: {}",
            render(values)
        )));
    }
    Ok(())
}

/// Validate an axis, direction or plane normal: every component finite
/// ([`validate_finite`]), then not zero-length ([`RUST_AXIS_MAG_SQ_MIN`]):
/// `OperationFailed("{label} must not be zero-length: {axis}")`.
pub(crate) fn validate_axis(axis: [f64; 3], label: &str) -> Result<(), GeometryError> {
    validate_finite(&axis, label)?;
    let mag_sq = axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2];
    if mag_sq < RUST_AXIS_MAG_SQ_MIN {
        return Err(GeometryError::OperationFailed(format!(
            "{label} must not be zero-length: {}",
            render(&axis)
        )));
    }
    Ok(())
}

/// Validate that `value` is finite and `>= 0`:
/// `OperationFailed("{label} must be finite and non-negative: {value}")`.
pub(crate) fn validate_non_negative_finite(value: f64, label: &str) -> Result<(), GeometryError> {
    if !(value.is_finite() && value >= 0.0) {
        return Err(GeometryError::OperationFailed(format!(
            "{label} must be finite and non-negative: {}",
            render(&[value])
        )));
    }
    Ok(())
}

/// Validate that every one of `values` is finite and non-zero:
/// `OperationFailed("{label} must be finite and non-zero: {values}")`.
pub(crate) fn validate_non_zero_finite(values: &[f64], label: &str) -> Result<(), GeometryError> {
    if !values.iter().all(|v| v.is_finite() && *v != 0.0) {
        return Err(GeometryError::OperationFailed(format!(
            "{label} must be finite and non-zero: {}",
            render(values)
        )));
    }
    Ok(())
}

/// Validate an extrude distance: finite ([`validate_finite`]), then non-zero.
/// `op_label` names the op in the message (`"extrude"`, `"extrude_symmetric"`).
pub(crate) fn validate_extrude_distance(
    distance: f64,
    op_label: &str,
) -> Result<(), GeometryError> {
    validate_finite(&[distance], &format!("{op_label} distance"))?;
    if distance == 0.0 {
        return Err(GeometryError::OperationFailed(format!(
            "{op_label} distance must not be zero"
        )));
    }
    Ok(())
}

/// Validate a datum plane's normal through [`validate_axis`]: every component
/// finite, then not zero-length. `op_label` names the op in the message
/// (`"mirror"`, `"draft"`).
pub(crate) fn validate_plane_normal(normal: [f64; 3], op_label: &str) -> Result<(), GeometryError> {
    validate_axis(normal, &format!("{op_label} plane normal"))
}

/// Validate revolve parameters, in order: origin finite, axis finite, angle
/// finite, angle non-zero ([`RUST_ANGLE_ABS_MIN`]), axis non-zero-length
/// ([`RUST_AXIS_MAG_SQ_MIN`]).
///
/// Defense in depth: this Rust layer's floors are at least as tight as the C++
/// FFI layer's (the `CPP_*` partners in `floor_constants.rs`, order-asserted
/// there) and its messages name the parameter and its value. The C++ checks
/// stay as a safety net for any path that calls the FFI directly.
pub(crate) fn validate_revolve_params(
    axis_origin: [f64; 3],
    axis_dir: [f64; 3],
    angle_rad: f64,
) -> Result<(), GeometryError> {
    validate_finite(&axis_origin, "revolve axis_origin")?;
    validate_finite(&axis_dir, "revolve axis_dir")?;
    validate_finite(&[angle_rad], "revolve angle")?;
    if angle_rad.abs() < RUST_ANGLE_ABS_MIN {
        return Err(GeometryError::OperationFailed(format!(
            "revolve angle must not be zero, got {}",
            angle_rad
        )));
    }
    validate_axis(axis_dir, "revolve axis_dir")
}

/// Validate that a loft has at least two profile sections.
pub(crate) fn validate_loft_profile_count(count: usize) -> Result<(), GeometryError> {
    if count < 2 {
        return Err(GeometryError::OperationFailed(
            "Loft requires at least 2 profiles".into(),
        ));
    }
    Ok(())
}

/// Validate that `u` and `v` are both finite (not NaN and not ±Inf).
///
/// This is the shared NaN/Inf rejection idiom for surface differential FFI
/// primitives (`surface_normal_at`, `curvature_at`). The check runs at the
/// Rust FFI boundary so the C++ wrapper never receives non-finite parametric
/// inputs — OCCT may silently produce nonsensical output for NaN/Inf inputs
/// rather than reporting a structured error, so we reject upfront.
///
/// Returns `QueryError::NonFiniteParameter { u, v }` if either component
/// is non-finite (NaN or ±Infinity). The variant echoes the bad inputs
/// so callers can surface structured diagnostics without inspecting a
/// message string.
pub(crate) fn validate_uv_finite(u: f64, v: f64) -> Result<(), QueryError> {
    if !u.is_finite() || !v.is_finite() {
        return Err(QueryError::NonFiniteParameter { u, v });
    }
    Ok(())
}

/// Validate that a pipe start-tangent is all-finite (defense-in-depth for `gp_Dir`).
///
/// Refuses through [`validate_finite`] if any component is non-finite (NaN or
/// ±Infinity).
///
/// # Rationale
///
/// The tangent is fed into OCCT's `gp_Dir` (via the oriented-circle profile
/// construction) to align the circular profile with the path's start frame, and
/// `gp_Dir` requires a finite, non-degenerate vector. `BRepAdaptor_CompCurve::D1`
/// already yields a normalized tangent, so a non-finite component here signals a
/// malformed wire or an FFI contract violation; this Rust-side guard rejects it
/// explicitly rather than passing NaN/∞ across the FFI boundary.
///
/// Any finite orientation is accepted: `gp_Ax2(point, dir)` builds a valid
/// orthonormal frame for ANY unit normal (including −Z), so pipes are no longer
/// restricted to a +Z start-tangent.
pub(crate) fn validate_pipe_start_tangent(t: Point3) -> Result<(), GeometryError> {
    validate_finite(&[t.x, t.y, t.z], "pipe start_tangent")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi;
    use reify_ir::GeometryHandleId;

    // --- validate_pipe_start_tangent helper unit tests ---

    #[test]
    fn validate_pipe_start_tangent_rejects_non_finite_components() {
        // Calls the pure helper directly with NaN / Infinity inputs and
        // asserts each non-finite component produces the shared
        // `validate_finite` refusal, "pipe start_tangent must be finite".
        let non_finite_cases = [
            ffi::ffi::Point3 {
                x: f64::NAN,
                y: 0.0,
                z: 1.0,
            },
            ffi::ffi::Point3 {
                x: 0.0,
                y: f64::INFINITY,
                z: 1.0,
            },
            ffi::ffi::Point3 {
                x: 0.0,
                y: 0.0,
                z: f64::NEG_INFINITY,
            },
        ];
        for t in non_finite_cases {
            let coords = (t.x, t.y, t.z);
            let result = validate_pipe_start_tangent(t);
            match result {
                Err(GeometryError::OperationFailed(msg)) => {
                    assert!(
                        msg.contains("pipe start_tangent must be finite"),
                        "expected the shared finite refusal for {coords:?}, got: {msg}"
                    );
                }
                Ok(()) => panic!("expected Err for non-finite tangent ({coords:?}), got Ok"),
                Err(other) => panic!(
                    "expected OperationFailed for non-finite tangent ({coords:?}), got {:?}",
                    other
                ),
            }
        }
    }

    #[test]
    fn validate_pipe_start_tangent_accepts_finite_non_z_tangents() {
        // Once the +Z-only restriction is lifted, the narrowed guard accepts
        // ANY finite tangent (the vector still feeds gp_Dir, so only the
        // finite/NaN check remains). Exercises +X, +Y, -Z, and a normalized
        // diagonal — all finite unit vectors — asserting each returns Ok(()).
        // Fails against the pre-task +Z guard, which rejects every non-+Z case.
        let inv_sqrt3 = 1.0 / 3.0_f64.sqrt();
        let cases = [
            (
                "+X",
                ffi::ffi::Point3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
            ),
            (
                "+Y",
                ffi::ffi::Point3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
            ),
            (
                "-Z",
                ffi::ffi::Point3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
            ),
            (
                "normalized diagonal",
                ffi::ffi::Point3 {
                    x: inv_sqrt3,
                    y: inv_sqrt3,
                    z: inv_sqrt3,
                },
            ),
        ];
        for (label, t) in cases {
            let coords = (t.x, t.y, t.z);
            let result = validate_pipe_start_tangent(t);
            assert!(
                result.is_ok(),
                "expected Ok(()) for finite {label} tangent {coords:?}, got {result:?}"
            );
        }
    }

    #[test]
    fn validate_pipe_start_tangent_rejects_nan_magnitude() {
        // Exercises the non-finite guard with NaN inputs: any NaN component is
        // caught by `validate_finite`, whose refusal names every component.
        // Covers the NaN-in-y case ({0, NaN, 0}) which is absent from
        // validate_pipe_start_tangent_rejects_non_finite_components.
        let nan_cases = [
            ffi::ffi::Point3 {
                x: f64::NAN,
                y: 0.0,
                z: 1.0,
            },
            ffi::ffi::Point3 {
                x: 0.0,
                y: f64::NAN,
                z: 0.0,
            },
        ];
        for t in nan_cases {
            let coords = (t.x, t.y, t.z);
            let values = format!("[{}, {}, {}]", t.x, t.y, t.z);
            let result = validate_pipe_start_tangent(t);
            match result {
                Err(GeometryError::OperationFailed(msg)) => {
                    assert!(
                        msg.contains("pipe start_tangent must be finite") && msg.contains(&values),
                        "expected the shared finite refusal naming {values} for NaN tangent \
                         {coords:?}, got: {msg}"
                    );
                }
                Ok(()) => panic!("expected Err for NaN tangent ({coords:?}), got Ok"),
                Err(other) => panic!(
                    "expected OperationFailed for NaN tangent ({coords:?}), got {:?}",
                    other
                ),
            }
        }
    }

    // ── C4 kernel LENGTH tripwire (task #5751) ───────────────────────────────
    //
    // Boundary rows 13/14 of `docs/prds/v0_6/units-length-gate-completion.md`
    // through the real OCCT path. The tripwire is a DETECTOR, never a gate.

    /// An op whose length field is still a `Value`, as the context
    /// `extract_length_f64` names in its message.
    fn linear_pattern_spaced(spacing: Value) -> GeometryOp {
        GeometryOp::LinearPattern {
            target: GeometryHandleId(1),
            direction: [1.0, 0.0, 0.0],
            count: 2,
            spacing,
        }
    }

    /// A bare length is attributable: the diagnostic names op kind and field.
    ///
    /// Calling `extract_length_f64` directly means no OCCT execution happens
    /// at all, so the assertion cannot be perturbed by a downstream OCCT
    /// failure.
    #[test]
    fn occt_extract_length_f64_bare_value_names_op_kind_and_field() {
        reify_test_support::prime_tracing_callsite_cache();

        let op = linear_pattern_spaced(Value::Real(1.0));
        let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
        let got = tracing::subscriber::with_default(subscriber, || {
            extract_length_f64(&Value::Real(1.0), &op, "spacing")
        });

        capture.assert_count(1);
        let msg = &capture.messages()[0];
        assert!(msg.contains("LinearPattern"), "{msg}");
        assert!(msg.contains("spacing"), "{msg}");
        capture.assert_any_event_field_contains("op_kind", "LinearPattern");
        capture.assert_any_event_field_contains("field", "spacing");

        // Detector, not gate: the extraction still succeeds with the same
        // payload `extract_f64` would have produced.
        assert_eq!(got.expect("a bare Real still extracts"), 1.0);
    }

    /// **C4 accept/reject parity (step-9A).**
    ///
    /// For every `Value` shape, `extract_length_f64` and `extract_f64` agree on
    /// the accept/reject DISPOSITION, and where both accept, on the `f64`
    /// payload bit-for-bit.
    ///
    /// Error STRINGS are deliberately excluded from the parity claim: C4 itself
    /// requires the length-field error to change from the bare
    /// `"expected numeric value"` to one naming op kind and field. An error
    /// message is not accept/reject behaviour — the same inputs are still
    /// `Err`, only the string improves — so this asserts the upgrade instead.
    #[test]
    fn occt_length_tripwire_never_changes_accept_reject() {
        let op = linear_pattern_spaced(Value::Real(2.0));
        let cases = vec![
            Value::Int(2),
            Value::Real(2.0),
            Value::length(2.0),
            Value::Scalar {
                si_value: 2.0,
                dimension: reify_core::DimensionVector::MASS,
            },
            Value::String("x".into()),
            Value::Undef,
        ];
        for v in cases {
            let gated = extract_length_f64(&v, &op, "spacing");
            let plain = extract_f64(&v);
            assert_eq!(
                gated.is_ok(),
                plain.is_ok(),
                "disposition diverged for {v:?}"
            );
            match (gated, plain) {
                (Ok(a), Ok(b)) => assert_eq!(a.to_bits(), b.to_bits(), "payload diverged for {v:?}"),
                (Err(GeometryError::OperationFailed(s)), Err(_)) => {
                    assert!(s.contains("LinearPattern"), "{v:?}: {s}");
                    assert!(s.contains("spacing"), "{v:?}: {s}");
                    assert!(
                        !s.contains("expected numeric value"),
                        "{v:?}: still the bare legacy string: {s}"
                    );
                }
                (g, p) => panic!("unexpected pairing for {v:?}: {g:?} vs {p:?}"),
            }
        }
    }

    // --- shared finite / axis / non-negative / non-zero validators ---

    /// The `OperationFailed` message of `result`, or a panic naming `case`.
    fn refusal(result: Result<(), GeometryError>, case: &str) -> String {
        match result {
            Err(GeometryError::OperationFailed(m)) => m,
            other => panic!("{case}: expected OperationFailed, got {other:?}"),
        }
    }

    fn assert_refusal_names(result: Result<(), GeometryError>, case: &str, fragments: &[&str]) {
        let m = refusal(result, case);
        for fragment in fragments {
            assert!(
                m.contains(fragment),
                "{case}: expected {fragment:?} in {m:?}"
            );
        }
    }

    #[test]
    fn validate_finite_names_the_label_and_every_value() {
        assert!(validate_finite(&[0.0, -1.5, 1e300], "translate offset").is_ok());
        assert!(validate_finite(&[], "empty").is_ok());

        assert_refusal_names(
            validate_finite(&[f64::NAN, 0.0, 1.0], "translate offset"),
            "NaN component",
            &["translate offset must be finite", "[NaN, 0, 1]"],
        );
        assert_refusal_names(
            validate_finite(&[0.0, f64::INFINITY, 0.0], "rotate_around point"),
            "+Inf component",
            &["rotate_around point must be finite", "[0, inf, 0]"],
        );
        assert_refusal_names(
            validate_finite(&[f64::NEG_INFINITY], "rotate angle_rad"),
            "-Inf scalar",
            &["rotate angle_rad must be finite: -inf"],
        );
        // A single value renders bare, never as a one-element list.
        let m = refusal(validate_finite(&[f64::NAN], "revolve angle"), "NaN scalar");
        assert_eq!(m, "revolve angle must be finite: NaN");
    }

    #[test]
    fn validate_axis_refuses_non_finite_then_zero_length() {
        assert!(validate_axis([0.0, 0.0, 1.0], "rotate axis").is_ok());
        assert!(validate_axis([0.0, 0.0, RUST_AXIS_MAG_SQ_MIN.sqrt()], "rotate axis").is_ok());

        assert_refusal_names(
            validate_axis([f64::NAN, 0.0, 1.0], "arc axis"),
            "NaN axis",
            &["arc axis must be finite", "[NaN, 0, 1]"],
        );
        assert_refusal_names(
            validate_axis([0.0, f64::INFINITY, 0.0], "arc axis"),
            "Inf axis",
            &["arc axis must be finite", "[0, inf, 0]"],
        );

        let tiny = (0.9 * RUST_AXIS_MAG_SQ_MIN).sqrt();
        assert_refusal_names(
            validate_axis([0.0, 0.0, tiny], "extrude_infinite axis"),
            "axis just inside the floor",
            &[
                "extrude_infinite axis must not be zero-length",
                &format!("[0, 0, {tiny}]"),
            ],
        );
        assert_refusal_names(
            validate_axis([0.0, 0.0, 0.0], "rotate axis"),
            "exact zero axis",
            &["rotate axis must not be zero-length", "[0, 0, 0]"],
        );
    }

    #[test]
    fn validate_non_negative_finite_admits_zero_and_names_the_value() {
        assert!(validate_non_negative_finite(0.0, "cone top_radius").is_ok());
        assert!(validate_non_negative_finite(1.0, "cone top_radius").is_ok());

        assert_refusal_names(
            validate_non_negative_finite(-0.001, "cone bottom_radius"),
            "negative",
            &[
                "cone bottom_radius must be finite and non-negative",
                "-0.001",
            ],
        );
        assert_refusal_names(
            validate_non_negative_finite(f64::NAN, "wedge top_width"),
            "NaN",
            &["wedge top_width must be finite and non-negative", "NaN"],
        );
        assert_refusal_names(
            validate_non_negative_finite(f64::INFINITY, "wedge top_width"),
            "Inf",
            &["wedge top_width must be finite and non-negative", "inf"],
        );
    }

    #[test]
    fn validate_non_zero_finite_refuses_any_zero_or_non_finite_component() {
        assert!(validate_non_zero_finite(&[1.0, -2.0, 3.0], "scale_non_uniform factors").is_ok());

        assert_refusal_names(
            validate_non_zero_finite(&[1.0, 0.0, 1.0], "scale_non_uniform factors"),
            "zero component",
            &[
                "scale_non_uniform factors must be finite and non-zero",
                "[1, 0, 1]",
            ],
        );
        assert_refusal_names(
            validate_non_zero_finite(&[1.0, 2.0, f64::NAN], "scale_non_uniform factors"),
            "NaN component",
            &[
                "scale_non_uniform factors must be finite and non-zero",
                "[1, 2, NaN]",
            ],
        );
        assert_refusal_names(
            validate_non_zero_finite(&[0.0], "scale factor"),
            "zero scalar",
            &["scale factor must be finite and non-zero: 0"],
        );
        assert_refusal_names(
            validate_non_zero_finite(&[f64::NEG_INFINITY], "scale factor"),
            "-Inf scalar",
            &["scale factor must be finite and non-zero: -inf"],
        );
    }

    #[test]
    fn validate_extrude_distance_names_the_value_it_refuses() {
        assert!(validate_extrude_distance(5.0, "extrude").is_ok());
        assert!(validate_extrude_distance(-5.0, "extrude_symmetric").is_ok());

        let m = refusal(
            validate_extrude_distance(f64::NAN, "extrude"),
            "NaN distance",
        );
        assert_eq!(m, "extrude distance must be finite: NaN");
        let m = refusal(
            validate_extrude_distance(f64::INFINITY, "extrude_symmetric"),
            "+Inf distance",
        );
        assert_eq!(m, "extrude_symmetric distance must be finite: inf");
        assert_refusal_names(
            validate_extrude_distance(0.0, "extrude"),
            "zero distance",
            &["extrude distance must not be zero"],
        );
    }

    /// The shared revolve validator refuses, with its own message, inputs
    /// just inside each C++ revolve floor, so a user never sees the C++ text.
    #[test]
    fn revolve_rust_layer_rejects_what_the_cpp_floors_reject() {
        use crate::floor_constants::{CPP_ANGLE_ABS_MIN, CPP_AXIS_MAG_SQ_MIN};

        let tiny_axis = [0.0, 0.0, (0.99 * CPP_AXIS_MAG_SQ_MIN).sqrt()];
        match validate_revolve_params([0.0; 3], tiny_axis, 1.0) {
            Err(GeometryError::OperationFailed(m)) => assert!(
                m.contains("revolve axis_dir must not be zero-length"),
                "axis inside the C++ floor: {m}"
            ),
            other => panic!("axis inside the C++ floor: expected OperationFailed, got {other:?}"),
        }

        let tiny_angle = 0.99 * CPP_ANGLE_ABS_MIN;
        match validate_revolve_params([0.0; 3], [0.0, 0.0, 1.0], tiny_angle) {
            Err(GeometryError::OperationFailed(m)) => assert!(
                m.contains("revolve angle must not be zero"),
                "angle inside the C++ floor: {m}"
            ),
            other => panic!("angle inside the C++ floor: expected OperationFailed, got {other:?}"),
        }
    }
}
