//! End-to-end tests for `thicken_asymmetric(surface, above, below) -> Solid`
//! (task #4194, PRD task κ — `docs/prds/geometry-modify-sweep-completion.md`),
//! spanning the full pipeline:
//!
//!   `parse → compile → Engine (real OCCT) → build`
//!
//! * **COMPILE-LEVEL** (always runs) — the call compiles with no error
//!   diagnostics and lowers to a
//!   `CompiledGeometryOp::Modify { kind: ModifyKind::ThickenAsymmetric, .. }` op.
//!
//! * **OCCT-BACKED RUNTIME** — `thicken_asymmetric(rectangle(20mm, 10mm), 1mm,
//!   2mm)` realizes to a right prism of the planar face, so its bounding box
//!   spans exactly z ∈ [−2mm, +1mm] and its volume is area·(above+below) =
//!   600 mm³. A solid target is refused by name, not prismed whole.

use reify_constraints::SimpleConstraintChecker;
use reify_core::{DimensionVector, ValueCellId};
use reify_ir::{ExportFormat, Value};
use reify_test_support::{errors_only, parse_and_compile_with_stdlib, scalar_si};

// rectangle(20mm, 10mm) is a planar face in the XY plane at z=0 with +Z
// normal (task #4160), so the slab spans z ∈ [−below, +above].
const THICKEN_ASYMMETRIC_SOURCE: &str = r#"
structure def ThickenAsymmetricE2e {
    let s = thicken_asymmetric(rectangle(20mm, 10mm), 1mm, 2mm)
    let bb = bounding_box(s)
    let v = volume(s)
}
"#;

const THICKEN_ASYMMETRIC_OF_SOLID_SOURCE: &str = r#"
structure def ThickenAsymmetricOfSolid {
    let s = thicken_asymmetric(box(10mm, 10mm, 10mm), 1mm, 2mm)
    let bb = bounding_box(s)
}
"#;

/// The stable clause of the kernel's refusal of a multi-face input.
const ONE_FACE_CLAUSE: &str = "needs exactly one face";

fn lowers_to_thicken_asymmetric(compiled: &reify_compiler::CompiledModule) -> bool {
    compiled.templates.iter().any(|t| {
        t.realizations.iter().any(|r| {
            r.operations.iter().any(|op| {
                matches!(
                    op,
                    reify_compiler::CompiledGeometryOp::Modify {
                        kind: reify_compiler::ModifyKind::ThickenAsymmetric,
                        ..
                    }
                )
            })
        })
    })
}

/// Compile `source` (asserting no error-severity diagnostics and the
/// ThickenAsymmetric lowering), then build it through a real-OCCT `Engine`.
/// Returns `None` when OCCT is unavailable.
fn compile_and_build_occt(source: &str) -> Option<reify_eval::BuildResult> {
    let compiled = parse_and_compile_with_stdlib(source);
    assert!(
        errors_only(&compiled).is_empty(),
        "thicken_asymmetric fixture should compile with no error-severity diagnostics, got:\n{:#?}",
        errors_only(&compiled)
    );
    assert!(
        lowers_to_thicken_asymmetric(&compiled),
        "thicken_asymmetric fixture should lower to a Modify(ThickenAsymmetric) op"
    );

    if !reify_kernel_occt::OCCT_AVAILABLE {
        eprintln!("skipping real-OCCT assertions: OCCT not available");
        return None;
    }

    let mut planner = reify_geometry::SingleKernelHolder::new();
    planner.register_kernel(Box::new(reify_kernel_occt::OcctKernelHandle::spawn()));
    let mut engine = reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        Some(Box::new(planner)),
    );
    Some(engine.build(&compiled, ExportFormat::Step))
}

fn build_errors(result: &reify_eval::BuildResult) -> Vec<&reify_core::Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|d| d.severity == reify_core::Severity::Error)
        .collect()
}

fn point3_si(value: &Value, what: &str) -> [f64; 3] {
    match value {
        Value::Point(components) if components.len() == 3 => {
            let mut out = [0.0_f64; 3];
            for (i, comp) in components.iter().enumerate() {
                out[i] = scalar_si(comp, &format!("{what}: component {i}"));
            }
            out
        }
        other => panic!("{what}: expected Point3 of 3 components, got {other:?}"),
    }
}

fn assert_bbox_min_max(value: Option<&Value>, what: &str) -> ([f64; 3], [f64; 3]) {
    match value {
        Some(Value::BoundingBox { min, max }) => (
            point3_si(min, &format!("{what} min")),
            point3_si(max, &format!("{what} max")),
        ),
        other => panic!(
            "{what}: expected a non-Undef Value::BoundingBox (thicken_asymmetric result should \
             be a realized Solid), got {other:?}"
        ),
    }
}

#[test]
fn thicken_asymmetric_compiles_clean_and_lowers_to_modify_thicken_asymmetric() {
    let compiled = parse_and_compile_with_stdlib(THICKEN_ASYMMETRIC_SOURCE);
    assert!(
        errors_only(&compiled).is_empty(),
        "thicken_asymmetric should compile with no error-severity diagnostics, got:\n{:#?}",
        errors_only(&compiled)
    );
    assert!(
        lowers_to_thicken_asymmetric(&compiled),
        "thicken_asymmetric should lower to a Modify(ThickenAsymmetric) op"
    );
}

#[test]
fn thicken_asymmetric_rectangle_slab_spans_minus_2mm_to_plus_1mm_e2e() {
    let Some(result) = compile_and_build_occt(THICKEN_ASYMMETRIC_SOURCE) else {
        return;
    };

    let errors = build_errors(&result);
    assert!(errors.is_empty(), "build errors: {errors:?}");

    let what = "thicken_asymmetric(rectangle(20mm,10mm), 1mm, 2mm)";
    let (min, max) = assert_bbox_min_max(
        result
            .values
            .get(&ValueCellId::new("ThickenAsymmetricE2e", "bb")),
        what,
    );
    let tol = 1e-4_f64;
    let expectations = [
        ("min.z", min[2], -0.002),
        ("max.z", max[2], 0.001),
        ("x-extent", max[0] - min[0], 0.020),
        ("y-extent", max[1] - min[1], 0.010),
    ];
    for (label, got, expected) in expectations {
        assert!(
            (got - expected).abs() <= tol,
            "{what}: bbox {label} should be ≈{expected}m (tol {tol}m), got {got}m"
        );
    }

    let expected_volume = 0.020 * 0.010 * (0.001 + 0.002);
    match result
        .values
        .get(&ValueCellId::new("ThickenAsymmetricE2e", "v"))
    {
        Some(Value::Scalar {
            si_value,
            dimension,
        }) => {
            assert_eq!(
                *dimension,
                DimensionVector::VOLUME,
                "{what}: volume must carry the VOLUME dimension"
            );
            let rel_err = (si_value - expected_volume).abs() / expected_volume;
            assert!(
                rel_err < 0.03,
                "{what}: volume should be ≈{expected_volume:e} m³ within 3%, got {si_value:e} m³ \
                 (rel_err={rel_err:.4})"
            );
        }
        other => panic!("{what}: expected a VOLUME Value::Scalar, got {other:?}"),
    }

    assert!(
        result
            .geometry_output
            .as_ref()
            .is_some_and(|bytes| !bytes.is_empty()),
        "{what}: STEP export should yield non-empty bytes"
    );
}

#[test]
fn thicken_asymmetric_of_a_solid_is_rejected_e2e() {
    let Some(result) = compile_and_build_occt(THICKEN_ASYMMETRIC_OF_SOLID_SOURCE) else {
        return;
    };

    let errors = build_errors(&result);
    assert!(
        errors.iter().any(|d| d.message.contains(ONE_FACE_CLAUSE)),
        "thicken_asymmetric of a box must report an Error containing {ONE_FACE_CLAUSE:?}, got: \
         {errors:#?}"
    );
    let bb = result
        .values
        .get(&ValueCellId::new("ThickenAsymmetricOfSolid", "bb"));
    assert!(
        !matches!(bb, Some(Value::BoundingBox { .. })),
        "a refused thicken_asymmetric must not yield a bounding box, got {bb:?}"
    );
}
