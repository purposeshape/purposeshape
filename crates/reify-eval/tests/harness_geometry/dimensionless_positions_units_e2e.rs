//! Dimensionless positions are dimension-checked: PRD
//! `docs/prds/v0_6/kernel-interface-typed-seam.md` leaf θ₅.
//!
//! A `scale` factor (each component of a per-axis `vec3` too) and a pattern
//! count accept `Real`, `Int` and a dimensionless `Scalar`. A unit on one is a
//! `Severity::Error` carrying `DimensionedArgRejected`, and the op is dropped,
//! so `scale(g, 2mm)` no longer scales by 0.002.
//!
//! The strict `bootstrap_parse_and_compile` is the right compile helper here: neither
//! slot has a compile-layer type, so every source below compiles clean and an
//! absent op can only mean the eval gate dropped it. Each rejection row is
//! paired with a bare-and-ratio control so that "no op reached the kernel"
//! cannot pass vacuously.

use reify_compiler::{CompiledGeometryOp, GeomRef, TransformKind};
use reify_core::{Diagnostic, DiagnosticCode, DimensionVector, Severity, Type};
use reify_ir::{CompiledExpr, GeometryHandleId, GeometryOp, Value};
use reify_test_support::{build_against_mock_kernel, bootstrap_parse_and_compile};

/// Build `source` against a mock kernel, returning the build diagnostics and
/// every `GeometryOp` that reached the kernel.
#[track_caller]
fn build_capturing_ops(source: &str) -> (Vec<Diagnostic>, Vec<GeometryOp>) {
    build_against_mock_kernel(bootstrap_parse_and_compile(source))
}

fn coded_rejections(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::DimensionedArgRejected))
        .collect()
}

fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn structure_with(call: &str) -> String {
    format!("structure def S {{\n    let s = {call}\n}}\n")
}

fn scale_factors(ops: &[GeometryOp]) -> Vec<f64> {
    ops.iter()
        .filter_map(|op| match op {
            GeometryOp::Scale { factor, .. } => Some(*factor),
            _ => None,
        })
        .collect()
}

fn non_uniform_scales(ops: &[GeometryOp]) -> Vec<[f64; 3]> {
    ops.iter()
        .filter_map(|op| match op {
            GeometryOp::ScaleNonUniform { sx, sy, sz, .. } => Some([*sx, *sy, *sz]),
            _ => None,
        })
        .collect()
}

#[test]
fn dimensioned_scale_factor_drops_the_op_with_a_coded_error() {
    let (diagnostics, ops) =
        build_capturing_ops(&structure_with("scale(box(10mm, 10mm, 10mm), 2mm)"));

    let coded = coded_rejections(&diagnostics);
    assert_eq!(
        coded.len(),
        1,
        "exactly one DimensionedArgRejected expected; got: {diagnostics:?}"
    );
    assert_eq!(coded[0].severity, Severity::Error, "got: {:?}", coded[0]);
    for needle in ["scale", "factor argument expects"] {
        assert!(
            coded[0].message.contains(needle),
            "the rejection must contain {needle:?}; got: {:?}",
            coded[0].message
        );
    }

    assert!(
        scale_factors(&ops).is_empty(),
        "a dimensioned factor must drop the Scale op; got: {ops:?}"
    );
    assert!(
        ops.iter().any(|op| matches!(op, GeometryOp::Box { .. })),
        "the Box target must still reach the kernel; got: {ops:?}"
    );
}

#[test]
fn bare_and_ratio_scale_factors_build_unchanged() {
    for factor in ["2", "2.0", "20mm / 10mm"] {
        let (diagnostics, ops) = build_capturing_ops(&structure_with(&format!(
            "scale(box(10mm, 10mm, 10mm), {factor})"
        )));
        assert!(
            errors(&diagnostics).is_empty(),
            "factor {factor}: no Error expected; got: {diagnostics:?}"
        );
        let factors = scale_factors(&ops);
        assert_eq!(
            factors.len(),
            1,
            "factor {factor}: one Scale op; got: {ops:?}"
        );
        assert!(
            (factors[0] - 2.0).abs() < 1e-12,
            "factor {factor}: expected 2.0, got {}",
            factors[0]
        );
    }
}

#[test]
fn dimensioned_scale_non_uniform_factors_drop_the_op_with_coded_errors() {
    let (diagnostics, ops) = build_capturing_ops(&structure_with(
        "scale(box(10mm, 10mm, 10mm), vec3(2mm, 2mm, 2mm))",
    ));

    let coded = coded_rejections(&diagnostics);
    assert_eq!(
        coded.len(),
        3,
        "one DimensionedArgRejected per component expected; got: {diagnostics:?}"
    );
    for (rejection, component) in coded.iter().zip(["factors.x", "factors.y", "factors.z"]) {
        assert_eq!(rejection.severity, Severity::Error, "got: {rejection:?}");
        assert!(
            rejection.message.contains(component),
            "expected a rejection naming {component:?}; got: {:?}",
            rejection.message
        );
    }

    assert!(
        non_uniform_scales(&ops).is_empty(),
        "dimensioned factors must drop the ScaleNonUniform op; got: {ops:?}"
    );
}

#[test]
fn int_scale_non_uniform_factors_are_accepted() {
    let (diagnostics, ops) = build_capturing_ops(&structure_with(
        "scale(box(10mm, 10mm, 10mm), vec3(2, 1, 1))",
    ));

    assert!(
        errors(&diagnostics).is_empty(),
        "Int factors must be accepted; got: {diagnostics:?}"
    );
    assert_eq!(
        non_uniform_scales(&ops),
        vec![[2.0, 1.0, 1.0]],
        "one ScaleNonUniform with the Int factors expected; got: {ops:?}"
    );
}

/// Compile one `scale(<step 0>, factor)` op whose factor is the literal
/// `value`, returning the op result and the diagnostics it pushed.
fn probe_scale_factor(value: Value) -> (Result<GeometryOp, String>, Vec<Diagnostic>) {
    let op = CompiledGeometryOp::Transform {
        kind: TransformKind::Scale,
        target: GeomRef::Step(0),
        args: vec![(
            "factor".to_string(),
            CompiledExpr::literal(value, Type::dimensionless_scalar()),
        )],
    };
    let meta_map: std::collections::HashMap<String, std::collections::HashMap<String, String>> =
        std::collections::HashMap::new();
    let named_steps: std::collections::HashMap<String, reify_ir::KernelHandle> =
        std::collections::HashMap::new();
    let mut diagnostics = Vec::new();
    let result = reify_eval::geometry_op_characterization_probe::compile_geometry_op_probe(
        &op,
        &reify_ir::ValueMap::new(),
        &[GeometryHandleId(0)],
        &[],
        &meta_map,
        &named_steps,
        &mut diagnostics,
    );
    (result, diagnostics)
}

#[test]
fn unresolved_non_numeric_and_non_finite_factors_take_their_own_arms() {
    let (result, diagnostics) = probe_scale_factor(Value::Undef);
    let err = result.expect_err("an Undef factor must not build");
    assert!(
        err.contains("unresolved (Undef)"),
        "Undef: expected the unresolved wording; got {err:?}"
    );
    assert!(
        diagnostics.is_empty(),
        "Undef is transient state and must push no diagnostic; got: {diagnostics:?}"
    );

    let (result, diagnostics) = probe_scale_factor(Value::Bool(true));
    assert!(result.is_err(), "a Bool factor must not build");
    assert_eq!(diagnostics.len(), 1, "Bool: got: {diagnostics:?}");
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert_eq!(
        diagnostics[0].code,
        Some(DiagnosticCode::DimensionedArgRejected)
    );
    assert!(
        diagnostics[0].message.contains("factor"),
        "Bool: the rejection must name the factor; got: {:?}",
        diagnostics[0].message
    );

    let (result, diagnostics) = probe_scale_factor(Value::Real(f64::NAN));
    assert!(result.is_err(), "a NaN factor must not build");
    assert_eq!(diagnostics.len(), 1, "NaN: got: {diagnostics:?}");
    assert_eq!(diagnostics[0].severity, Severity::Warning);
    assert_eq!(
        diagnostics[0].code, None,
        "a non-finite value is a value-domain verdict, not a dimension rejection"
    );
    for needle in ["non-finite number", "factor"] {
        assert!(
            diagnostics[0].message.contains(needle),
            "NaN: the Warning must contain {needle:?}; got: {:?}",
            diagnostics[0].message
        );
    }

    for value in [
        Value::Int(2),
        Value::Scalar {
            si_value: 2.0,
            dimension: DimensionVector::DIMENSIONLESS,
        },
    ] {
        let (result, diagnostics) = probe_scale_factor(value.clone());
        assert!(
            matches!(result, Ok(GeometryOp::Scale { factor, .. }) if factor == 2.0),
            "{value:?}: expected Scale with factor 2.0; got {result:?} with {diagnostics:?}"
        );
    }
}

fn is_linear_pattern(op: &GeometryOp) -> bool {
    matches!(op, GeometryOp::LinearPattern { .. })
}

fn is_linear_pattern_2d(op: &GeometryOp) -> bool {
    matches!(op, GeometryOp::LinearPattern2D { .. })
}

fn is_circular_pattern(op: &GeometryOp) -> bool {
    matches!(op, GeometryOp::CircularPattern { .. })
}

#[test]
fn dimensioned_pattern_counts_drop_the_op_with_a_coded_error() {
    struct Row {
        call: &'static str,
        builtin: &'static str,
        counts: &'static [&'static str],
        is_target: fn(&GeometryOp) -> bool,
    }
    let rows = [
        Row {
            call: "linear_pattern(box(10mm, 10mm, 10mm), dir(1, 0, 0), 3mm, 20mm)",
            builtin: "linear_pattern",
            counts: &["count"],
            is_target: is_linear_pattern,
        },
        Row {
            call: "linear_pattern_2d(box(10mm, 10mm, 10mm), dir(1, 0, 0), 2mm, 20mm, \
                   dir(0, 1, 0), 3mm, 20mm)",
            builtin: "linear_pattern_2d",
            counts: &["count1", "count2"],
            is_target: is_linear_pattern_2d,
        },
        Row {
            call: "circular_pattern(box(10mm, 10mm, 10mm), axis_z(point3(0mm, 0mm, 0mm)), \
                   4mm, 360deg)",
            builtin: "circular_pattern",
            counts: &["count"],
            is_target: is_circular_pattern,
        },
    ];

    for row in rows {
        let (diagnostics, ops) = build_capturing_ops(&structure_with(row.call));
        let coded = coded_rejections(&diagnostics);
        assert_eq!(
            coded.len(),
            row.counts.len(),
            "{}: one DimensionedArgRejected per dimensioned count expected; got: {diagnostics:?}",
            row.builtin
        );
        for (rejection, count) in coded.iter().zip(row.counts) {
            assert_eq!(rejection.severity, Severity::Error, "got: {rejection:?}");
            let anchored = format!("{count} argument expects");
            for needle in [row.builtin, anchored.as_str()] {
                assert!(
                    rejection.message.contains(needle),
                    "{}: the rejection must contain {needle:?}; got: {:?}",
                    row.builtin,
                    rejection.message
                );
            }
        }
        let built: Vec<_> = ops.iter().filter(|op| (row.is_target)(op)).collect();
        assert!(
            built.is_empty(),
            "{}: a dimensioned count must drop the op; got: {built:?}",
            row.builtin
        );
    }
}

#[test]
fn bare_and_ratio_pattern_counts_build_unchanged() {
    for count in ["3", "3.0", "30mm / 10mm"] {
        let (diagnostics, ops) = build_capturing_ops(&structure_with(&format!(
            "linear_pattern(box(10mm, 10mm, 10mm), dir(1, 0, 0), {count}, 20mm)"
        )));
        assert!(
            errors(&diagnostics).is_empty(),
            "count {count}: no Error expected; got: {diagnostics:?}"
        );
        let counts: Vec<usize> = ops
            .iter()
            .filter_map(|op| match op {
                GeometryOp::LinearPattern { count, .. } => Some(*count),
                _ => None,
            })
            .collect();
        assert_eq!(
            counts,
            vec![3],
            "count {count}: one LinearPattern of 3 expected; got: {ops:?}"
        );
    }

    let (diagnostics, ops) = build_capturing_ops(&structure_with(
        "circular_pattern(box(10mm, 10mm, 10mm), axis_z(point3(0mm, 0mm, 0mm)), 4, 360deg)",
    ));
    assert!(
        errors(&diagnostics).is_empty(),
        "circular count 4: no Error expected; got: {diagnostics:?}"
    );
    let counts: Vec<usize> = ops
        .iter()
        .filter_map(|op| match op {
            GeometryOp::CircularPattern { count, .. } => Some(*count),
            _ => None,
        })
        .collect();
    assert_eq!(
        counts,
        vec![4],
        "one CircularPattern of 4 expected; got: {ops:?}"
    );
}
