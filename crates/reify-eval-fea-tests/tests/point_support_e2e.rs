//! End-to-end tests for coordinate-addressed `PointSupport`s (task 7189):
//! the static and modal solves constrain exactly the nodes the points name.
//!
//! Every bound is relational and first-principles (Euler–Bernoulli), with
//! both members of each comparison taken from one solve or one mesh; the
//! derivations live beside each assertion. Diagnostics are identified by
//! code first; message text is a secondary check. Semantics:
//! docs/notes/fea-point-supports.md.

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_eval::EvalResult;
use reify_ir::{FieldSourceKind, SampledField, Value};
use reify_test_support::{make_simple_engine, bootstrap_parse_and_compile_with_stdlib};

// ── harness ──────────────────────────────────────────────────────────────────

fn eval_source(source: &str) -> EvalResult {
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    // The shell route inserts an upstream shell-extract node (shell_solve_e2e.rs).
    reify_eval::register_shell_extract_compute_fns(&mut engine);
    engine.eval(&compiled)
}

fn cell<'a>(eval: &'a EvalResult, structure: &str, name: &str) -> &'a Value {
    eval.values
        .get(&ValueCellId::new(structure, name))
        .unwrap_or_else(|| panic!("cell {structure}.{name} not found"))
}

fn result_field<'a>(result: &'a Value, field: &str) -> Option<&'a Value> {
    match result {
        Value::StructureInstance(data) => data.fields.get(&field.to_string()),
        _ => None,
    }
}

fn errors(eval: &EvalResult) -> Vec<&Diagnostic> {
    eval.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn assert_no_errors(eval: &EvalResult) {
    assert!(
        errors(eval).is_empty(),
        "no Error expected: {:#?}",
        errors(eval)
    );
}

fn assert_converged(label: &str, result: &Value) {
    assert_eq!(
        result_field(result, "converged"),
        Some(&Value::Bool(true)),
        "{label}: the solve must converge"
    );
}

/// The resampled displacement of a static result. The grid nodes coincide
/// with the FE nodes; data is x-outer / z-inner with 3 contiguous components.
struct Displacement<'a>(&'a SampledField);

impl<'a> Displacement<'a> {
    fn of(result: &'a Value) -> Self {
        match result_field(result, "displacement") {
            Some(Value::Field {
                source: FieldSourceKind::Sampled,
                lambda,
                ..
            }) => match lambda.as_ref() {
                Value::SampledField(sf) => Displacement(sf),
                other => panic!("displacement lambda must be a SampledField, got {other:?}"),
            },
            other => panic!("result must carry a Sampled displacement Field, got {other:?}"),
        }
    }

    fn grid_index(&self, axis: usize, coordinate: f64) -> usize {
        let grid = &self.0.axis_grids[axis];
        let i = ((coordinate - self.0.bounds_min[axis]) / self.0.spacing[axis]).round() as usize;
        assert!(
            i < grid.len() && (grid[i] - coordinate).abs() < 1e-9,
            "coordinate {coordinate} on axis {axis} is not a grid node"
        );
        i
    }

    /// uz at the grid node `p` (SI metres).
    fn uz_at(&self, p: [f64; 3]) -> f64 {
        let [ix, iy, iz] = [0, 1, 2].map(|axis| self.grid_index(axis, p[axis]));
        let ny = self.0.axis_grids[1].len();
        let nz = self.0.axis_grids[2].len();
        self.0.data[((ix * ny + iy) * nz + iz) * 3 + 2]
    }

    fn max_abs_uz(&self) -> f64 {
        self.0
            .data
            .iter()
            .skip(2)
            .step_by(3)
            .fold(0.0, |m, uz| m.max(uz.abs()))
    }

    fn assert_pinned(&self, label: &str, points: &[[f64; 3]]) {
        let scale = self.max_abs_uz();
        assert!(scale > 0.0, "{label}: the beam must deflect");
        for &p in points {
            let uz = self.uz_at(p);
            assert!(
                uz.abs() < 1e-9 * scale,
                "{label}: uz at support {p:?} must be 0, got {uz:e} (max |uz| {scale:e})"
            );
        }
    }
}

// ── static: point-only and mixed support layouts ─────────────────────────────

const L: f64 = 0.2;
const W: f64 = 0.02;
const MID_Z: f64 = 0.005;
const BEAM: &str = "PointSupportBeamStatic";

fn neutral(x: f64) -> [f64; 3] {
    [x, 0.0, MID_Z]
}

fn both_edges(x: f64) -> [[f64; 3]; 2] {
    [[x, 0.0, MID_Z], [x, W, MID_Z]]
}

/// The three solves of point_support_beam_static.ri. ζ #8252 (C8) meshes
/// them on 120 × 12 × 6 (33,033 DOFs, `deterministic: true`) instead of the
/// pre-ζ 120 × 1 × 6; every support is still a node and the relational
/// bounds below are unchanged. Release `reify eval`, pre-ζ → ζ:
/// - inboard: 714 → 932 CG iterations, max von Mises 153.2 → 169.3 kPa;
/// - outboard: 723 → 961, 126.8 → 184.8 kPa;
/// - propped: 1310 → 1632, 187.4 → 302.3 kPa.
///
/// The peak stress sits at the point supports, a singularity that grows as
/// the finer y spacing resolves it, so it is never asserted.
fn beam_static() -> EvalResult {
    eval_source(include_str!("fixtures/point_support_beam_static.ri"))
}

/// The named static result of the beam fixture, checked converged.
fn beam_result<'a>(eval: &'a EvalResult, name: &str) -> &'a Value {
    let result = cell(eval, BEAM, name);
    assert_converged(name, result);
    result
}

#[test]
fn static_point_supports_solve_cleanly_without_under_constrained_advisories() {
    let eval = beam_static();
    assert_no_errors(&eval);
    let under_constrained: Vec<_> = eval
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeaUnderConstrained))
        .collect();
    assert!(
        under_constrained.is_empty(),
        "point supports are honoured, so no UnderConstrained advisory: {under_constrained:#?}"
    );
    for name in ["result_inboard", "result_outboard", "result_propped"] {
        beam_result(&eval, name);
    }
}

/// Euler–Bernoulli, UDL w, supports at aL from each end (span s = L(1−2a),
/// overhang c = aL): δ_mid = w s²(5s² − 24c²)/384EI and
/// tip_down = −c·w(s³/24 − c²s/4)/EI + w c⁴/8EI. In units of wL⁴/EI:
/// a = 0.05 ⇒ mid sags 8.4e-3 while the tip RISES 1.5e-3;
/// a = 0.40 ⇒ the tip sags 6.3e-3 while mid RISES 3.8e-4.
/// The ×2 margins below leave ×2.8 and ×8 headroom for P1/shear error.
#[test]
fn static_point_supports_place_the_sag_where_beam_theory_puts_it() {
    let eval = beam_static();
    let inboard = Displacement::of(beam_result(&eval, "result_inboard"));
    let outboard = Displacement::of(beam_result(&eval, "result_outboard"));

    let mid = inboard.uz_at(neutral(L / 2.0));
    let tip = inboard.uz_at(neutral(L));
    assert!(
        mid < 0.0,
        "inboard (a=0.05) span must sag, uz(L/2) = {mid:e}"
    );
    assert!(
        mid.abs() > 2.0 * tip.abs(),
        "inboard: span sag {mid:e} must dominate the overhang end {tip:e}"
    );

    let mid = outboard.uz_at(neutral(L / 2.0));
    let tip = outboard.uz_at(neutral(L));
    assert!(
        tip < 0.0,
        "outboard (a=0.40) overhang must sag, uz(L) = {tip:e}"
    );
    assert!(
        tip.abs() > 2.0 * mid.abs(),
        "outboard: overhang sag {tip:e} must dominate the span {mid:e}"
    );
}

#[test]
fn static_point_only_models_get_no_root_clamp() {
    let eval = beam_static();
    let outboard = Displacement::of(beam_result(&eval, "result_outboard"));
    let root = outboard.uz_at(neutral(0.0));
    let tip = outboard.uz_at(neutral(L));
    assert!(
        root < 0.0,
        "the x=0 overhang must sag (a root clamp pins it at 0): {root:e}"
    );
    assert!(
        root.abs() > 0.5 * tip.abs(),
        "the symmetric overhangs must sag alike: uz(0) = {root:e}, uz(L) = {tip:e}"
    );
}

#[test]
fn static_point_supports_pin_their_nodes() {
    let eval = beam_static();
    let inboard = Displacement::of(beam_result(&eval, "result_inboard"));
    let outboard = Displacement::of(beam_result(&eval, "result_outboard"));
    inboard.assert_pinned("inboard", &[both_edges(0.01), both_edges(0.19)].concat());
    outboard.assert_pinned("outboard", &[both_edges(0.08), both_edges(0.12)].concat());
}

#[test]
fn static_face_and_point_supports_add_into_a_propped_cantilever() {
    let eval = beam_static();
    let propped = Displacement::of(beam_result(&eval, "result_propped"));
    propped.assert_pinned(
        "propped",
        &[
            both_edges(0.0),
            [[0.0, 0.0, 0.0], [0.0, W, 0.01]],
            both_edges(L),
        ]
        .concat(),
    );
    let mid = propped.uz_at(neutral(L / 2.0));
    assert!(
        mid < 0.0,
        "propped cantilever span must sag, uz(L/2) = {mid:e}"
    );
}

// ── static: failure modes are coded Errors, never silent snaps or panics ────

/// `eval` holds an Error carrying `code` whose message names every one of
/// `needles`, and `structure`'s `result` cell carries no displacement Field.
fn assert_failed_with(eval: &EvalResult, structure: &str, code: DiagnosticCode, needles: &[&str]) {
    let coded: Vec<_> = errors(eval)
        .into_iter()
        .filter(|d| d.code == Some(code))
        .collect();
    assert!(
        !coded.is_empty(),
        "{structure}: expected an Error with code {code:?}, got {:#?}",
        eval.diagnostics
    );
    for needle in needles {
        assert!(
            coded.iter().any(|d| d.message.contains(needle)),
            "{structure}: the {code:?} Error must name {needle:?}: {coded:#?}"
        );
    }
    let result = eval.values.get(&ValueCellId::new(structure, "result"));
    assert!(
        !matches!(
            result.and_then(|r| result_field(r, "displacement")),
            Some(Value::Field { .. })
        ),
        "{structure}: a failed solve must not yield a displacement Field"
    );
}

/// The nearest-node distance is read on the C8 grid (ζ #8252): 120 × 12 × 6
/// has a node at (100, 10, 10) mm, 0.490000 m below the point. On the pre-ζ
/// 120 × 1 × 6 grid the nearest node sat on a y edge, 0.490102 m away.
#[test]
fn static_off_body_point_support_is_an_error() {
    let eval = eval_source(include_str!("fixtures/point_support_off_body.ri"));
    assert_failed_with(
        &eval,
        "PointSupportOffBody",
        DiagnosticCode::FeaPointOffBody,
        &["PointSupport", "[0.1, 0.01, 0.5]", "0.490000"],
    );
}

#[test]
fn static_collinear_point_supports_are_an_error() {
    let eval = eval_source(include_str!("fixtures/point_support_collinear.ri"));
    assert_failed_with(
        &eval,
        "PointSupportCollinear",
        DiagnosticCode::FeaPointSupportsUnderRestrained,
        &["1 rigid-body"],
    );
}

/// A placement field that cannot place the support fails the solve with
/// `FeaPointTargetFieldInvalid`, naming the kind, the item's 0-based list
/// index and the field; the decoder refuses a negative radius (the stdlib
/// declares no radius constraint).
#[test]
fn static_negative_radius_point_support_is_a_field_error() {
    let eval = eval_source(
        r#"
structure PointSupportNegativeRadius {
    param length : Length = 200mm
    let width  = 20mm
    let height = 10mm
    let supports = [
        PointSupport(at: point3(10mm, 0mm, 5mm)),
        PointSupport(at: point3(190mm, 0mm, 5mm), radius: -1mm)
    ]
    let result = solve_elastic_static(
        Steel_AISI_1045(), length, width, height, [Gravity()], supports,
        ElasticOptions(deterministic: true)
    )
}
"#,
    );
    assert_failed_with(
        &eval,
        "PointSupportNegativeRadius",
        DiagnosticCode::FeaPointTargetFieldInvalid,
        &["PointSupport #1: radius", "-0.001"],
    );
}

/// `.ri` source cannot hand the decoder a non-finite `at`: `+`, `-` and `*`
/// give undef for a non-finite result, so a Length product that overflows is
/// undef, the support's `at` is undef, and the solve stays unresolved with no
/// error and no displacement. The non-finite `at` field error, like a
/// wrong-arity `at` (the compiler's type check refuses a `Point2` or
/// `Vector3` for `at : Point3<Length>`), is covered by the decoder's unit
/// tests only.
#[test]
fn static_overflowing_at_point_support_stays_unresolved() {
    let eval = eval_source(
        r#"
structure PointSupportOverflowingAt {
    param length : Length = 200mm
    let width  = 20mm
    let height = 10mm
    let overflow = 1e300mm * 1e300
    let supports = [
        PointSupport(at: point3(10mm, 0mm, 5mm)),
        PointSupport(at: point3(overflow, 0mm, 5mm))
    ]
    let result = solve_elastic_static(
        Steel_AISI_1045(), length, width, height, [Gravity()], supports,
        ElasticOptions(deterministic: true)
    )
}
"#,
    );
    assert_eq!(
        cell(&eval, "PointSupportOverflowingAt", "overflow"),
        &Value::Undef,
        "an overflowing Length product is undef"
    );
    assert_no_errors(&eval);
    let result = eval
        .values
        .get(&ValueCellId::new("PointSupportOverflowingAt", "result"));
    assert!(
        !matches!(
            result.and_then(|r| result_field(r, "displacement")),
            Some(Value::Field { .. })
        ),
        "a solve over an undef `at` must not yield a displacement Field: {result:?}"
    );
}

// ── static: the shell route never silently drops point supports ──────────────

/// A shell-classified steel plate (H / min(L, W) = 30 / 180 = 0.167 <
/// shell_threshold 0.2, so `Auto` routes it to the MITC3 shell path, which
/// realizes only a root-edge clamp) resting on four mid-thickness points that
/// sit on synthetic grid nodes.
///
/// Re-baselined by ζ #8252. Before it the plate was 200 × 200 × 4 mm, meshed
/// on the one-element-wide 120 × 1 × 6 box (5,082 DOFs; converged in 1481 CG
/// iterations, max von Mises 258.9 kPa). C8 resolves y at the x spacing, so
/// that plate would request 120 × 120 × 6 (307,461 DOFs) and cap to 42 × 42 ×
/// 6, whose nodes miss the supports and whose ill-conditioned linear-tet
/// solve needs 7304 CG iterations. At 180 × 180 × 30 mm the C8 grid is
/// 36 × 36 × 6 (dx = dy = dz = 5 mm, 28,749 DOFs, uncapped), so the subject
/// (points on a shell-classified plate fall back to tets) keeps its supports
/// on nodes.
fn plate_on_points_source(options: &str) -> String {
    format!(
        r#"
structure PlateOnPoints {{
    param length : Length = 180mm
    let width  = 180mm
    let height = 30mm
    let supports = [
        PointSupport(at: point3(20mm, 0mm, 15mm)),
        PointSupport(at: point3(20mm, 180mm, 15mm)),
        PointSupport(at: point3(160mm, 0mm, 15mm)),
        PointSupport(at: point3(160mm, 180mm, 15mm))
    ]
    let result = solve_elastic_static(
        Steel_AISI_1045(), length, width, height, [Gravity()], supports, {options}
    )
}}
"#
    )
}

#[test]
fn static_point_supports_fall_back_from_the_auto_shell_route_to_tets() {
    let eval = eval_source(&plate_on_points_source(
        "ElasticOptions(deterministic: true)",
    ));
    assert_no_errors(&eval);
    let fallbacks: Vec<_> = eval
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeaPointTargetShellFallback))
        .collect();
    assert_eq!(
        fallbacks.len(),
        1,
        "the shell→tet fallback must be one visible Warning: {:#?}",
        eval.diagnostics
    );
    assert_eq!(fallbacks[0].severity, Severity::Warning);
    let result = cell(&eval, "PlateOnPoints", "result");
    // Release, pre-ζ 200 × 200 × 4 mm on 120 × 1 × 6: 1481 CG iterations;
    // ζ's 180 × 180 × 30 mm on 36 × 36 × 6: 618 (max von Mises 450.5 kPa).
    assert_converged("plate", result);
    Displacement::of(result).assert_pinned("plate", &[[0.02, 0.0, 0.015], [0.16, 0.18, 0.015]]);
}

#[test]
fn static_point_supports_on_a_forced_shell_route_are_an_error() {
    let eval = eval_source(&plate_on_points_source(
        "ElasticOptions(shell_force: ShellForce.On, deterministic: true)",
    ));
    assert!(
        errors(&eval)
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::FeaPointTargetRequiresTet)),
        "a forced shell solve cannot honour PointSupports: {:#?}",
        eval.diagnostics
    );
    assert!(
        !matches!(
            eval.values
                .get(&ValueCellId::new("PlateOnPoints", "result")),
            Some(Value::StructureInstance(_))
        ),
        "a failed solve must not yield an ElasticResult"
    );
}

/// A forced shell route on a body too thick for shells (H / min(L, W) =
/// 60 / 200 = 0.3 ≥ shell_threshold 0.2) fails for two reasons, and both
/// reach the user: the point supports need tets, and the body is too thick.
#[test]
fn static_point_supports_on_a_forced_shell_route_of_a_thick_body_report_both_errors() {
    let source = r#"
structure ThickBlockOnPoints {
    param length : Length = 200mm
    let width  = 200mm
    let height = 60mm
    let supports = [
        PointSupport(at: point3(20mm, 0mm, 30mm)),
        PointSupport(at: point3(20mm, 200mm, 30mm)),
        PointSupport(at: point3(180mm, 100mm, 30mm))
    ]
    let result = solve_elastic_static(
        Steel_AISI_1045(), length, width, height, [Gravity()], supports,
        ElasticOptions(shell_force: ShellForce.On)
    )
}
"#;
    let eval = eval_source(source);
    let error_codes: Vec<_> = errors(&eval).iter().map(|d| d.code).collect();
    for code in [
        DiagnosticCode::FeaPointTargetRequiresTet,
        DiagnosticCode::ShellTooThick,
    ] {
        assert!(
            error_codes.contains(&Some(code)),
            "{code:?} must reach the user: {:#?}",
            eval.diagnostics
        );
    }
    assert!(
        !matches!(
            eval.values
                .get(&ValueCellId::new("ThickBlockOnPoints", "result")),
            Some(Value::StructureInstance(_))
        ),
        "a failed solve must not yield an ElasticResult"
    );
}

// ── static: adaptive refinement declines visibly instead of re-clamping ──────

/// The `outboard` beam of point_support_beam_static.ri with `adaptive: true`.
/// `max_refinement_iterations: 0` only bounds the cost should the refinement
/// lanes run (they re-solve a root-clamped box); declining them is the subject.
const ADAPTIVE_OUTBOARD_SOURCE: &str = r#"
structure AdaptiveOutboard {
    param length : Length = 200mm
    let width  = 20mm
    let height = 10mm
    let supports = [
        PointSupport(at: point3(80mm, 0mm, 5mm)),
        PointSupport(at: point3(80mm, 20mm, 5mm)),
        PointSupport(at: point3(120mm, 0mm, 5mm)),
        PointSupport(at: point3(120mm, 20mm, 5mm))
    ]
    let result = solve_elastic_static(
        Steel_AISI_1045(), length, width, height, [Gravity()], supports,
        ElasticOptions(adaptive: true, max_refinement_iterations: 0, deterministic: true)
    )
}
"#;

/// The single-shot solve it returns meshes ζ's 120 × 12 × 6 grid: 723 → 961
/// CG iterations (release, pre-ζ → ζ), the outboard solve of the beam fixture.
#[test]
fn static_point_supports_decline_adaptive_refinement_with_a_warning() {
    let eval = eval_source(ADAPTIVE_OUTBOARD_SOURCE);
    assert_no_errors(&eval);
    let declined: Vec<_> = eval
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeaAdaptiveDeclinedPointTarget))
        .collect();
    assert_eq!(
        declined.len(),
        1,
        "declining adaptive refinement must be one visible Warning: {:#?}",
        eval.diagnostics
    );
    assert_eq!(declined[0].severity, Severity::Warning);
    let outboard = Displacement::of(cell(&eval, "AdaptiveOutboard", "result"));
    let root = outboard.uz_at(neutral(0.0));
    assert!(
        root < 0.0,
        "a point-only model has no root clamp: uz(0) = {root:e}"
    );
}

// ── modal: point supports realize the same end conditions as faces ───────────

fn frequency(eval: &EvalResult, structure: &str, name: &str) -> f64 {
    match cell(eval, structure, name) {
        Value::Scalar { si_value, .. } => *si_value,
        Value::Real(r) => *r,
        other => panic!("{structure}.{name} must be a frequency, got {other:?}"),
    }
}

/// Both members of each pair pin transverse displacement on the neutral axis
/// and leave the bending rotation free, so Euler–Bernoulli gives them one f1;
/// the residual is local support compliance, ≈ (H/L)³ ≈ 1e-3 of bending at
/// L/H = 20, far inside 5%. Since ζ #8252 the point members mesh C8's
/// 120 × 12 × 6 grid and the face members the legacy 120 × 1 × 6. P1 bending
/// locking is set by dx/dz, equal (1.667 mm) on both meshes, and ny only
/// refines the width, which a one-element-wide box over-stiffens; so the
/// point members read slightly lower but locking still cancels in the ratio.
/// Release `reify eval`, pre-ζ → ζ (face members unchanged, 621.91 and
/// 966.59 Hz): point pinned 624.82 → 608.11 Hz (+0.47% → −2.2% of face),
/// point propped 969.23 → 948.98 Hz (+0.27% → −1.8%).
/// Propped / pinned = 15.418 / 9.870 = 1.56; a demoted clamp would read ≈ 1.
#[cfg_attr(debug_assertions, ignore = "heavy modal solve; release-only")]
#[test]
fn modal_point_supports_match_their_face_realizations() {
    let eval = eval_source(include_str!("fixtures/point_support_beam_modes.ri"));
    assert_no_errors(&eval);
    let f1 = |name: &str| frequency(&eval, "PointSupportBeamModes", name);
    let (face_pinned, point_pinned) = (f1("f1_face_pinned"), f1("f1_point_pinned"));
    let (face_propped, point_propped) = (f1("f1_face_propped"), f1("f1_point_propped"));
    assert!(
        (point_pinned / face_pinned - 1.0).abs() < 0.05,
        "pinned: point {point_pinned} Hz vs face {face_pinned} Hz"
    );
    assert!(
        (point_propped / face_propped - 1.0).abs() < 0.05,
        "propped: point {point_propped} Hz vs face {face_propped} Hz"
    );
    assert!(
        point_propped / point_pinned > 1.3,
        "the clamp must survive beside points: propped {point_propped} Hz vs pinned \
         {point_pinned} Hz"
    );
}

/// The coordinate-target-fea ζ gate (#8252): a thin P2 plate carried by three
/// mid-thickness PointSupports solves on the uncapped C8 grid 17 × 27 × 2
/// (28,875 DOFs) and reports where each support resolved, as a coded Info and
/// a `PointTargetResolved` payload, both read by identity (heuristic 12),
/// never parsed from message text. Asserted on the first (cold) eval of a
/// fresh engine. Fixture header: fixtures/plate_three_point_modes.ri.
#[cfg_attr(debug_assertions, ignore = "heavy P2 modal solve; release-only")]
#[test]
fn modal_plate_on_three_points_reports_each_support_s_resolution() {
    use reify_compute_contract::{FeaDetail, PointTargetKind, StructuredComputeDetail};

    let eval = eval_source(include_str!("fixtures/plate_three_point_modes.ri"));
    assert_no_errors(&eval);
    assert!(
        eval.diagnostics
            .iter()
            .all(|d| d.code != Some(DiagnosticCode::FeaSyntheticGridCapped)),
        "the gate grid must be the uncapped C8 grid: {:#?}",
        eval.diagnostics
    );
    let f1 = frequency(&eval, "PlateThreePointModes", "f1");
    assert!(f1.is_finite() && f1 > 0.0, "first frequency {f1} Hz");

    let infos: Vec<&Diagnostic> = eval
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeaPointTargetResolved))
        .collect();
    assert_eq!(
        infos.len(),
        3,
        "one Info per support: {:#?}",
        eval.diagnostics
    );
    assert!(
        infos.iter().all(|d| d.severity == Severity::Info),
        "{infos:#?}"
    );

    let ats = [[0.100, 0.150], [0.400, 0.150], [0.250, 0.650]];
    // C8's in-plane bound, 5H/2 = 30 mm: one element of the gate grid.
    let element = 0.030;
    let resolved: Vec<_> = eval
        .structured_detail
        .iter()
        .filter_map(|detail| match detail {
            StructuredComputeDetail::Fea(FeaDetail::PointTargetResolved {
                kind,
                index,
                node_count,
                centroid,
            }) => Some((*kind, *index, *node_count, *centroid)),
            _ => None,
        })
        .collect();
    assert_eq!(
        resolved.len(),
        3,
        "three PointTargetResolved payloads: {:#?}",
        eval.structured_detail
    );
    let mut indices: Vec<u32> = resolved.iter().map(|r| r.1).collect();
    indices.sort_unstable();
    assert_eq!(indices, vec![0, 1, 2]);
    for (kind, index, node_count, centroid) in resolved {
        assert_eq!(kind, PointTargetKind::Support);
        assert_eq!(
            node_count, 1,
            "PointSupport #{index}: radius 0 resolves one node"
        );
        assert!(
            (centroid[2] - 0.006).abs() <= 1e-12,
            "PointSupport #{index}: a node of the mid-thickness plane, got z = {}",
            centroid[2]
        );
        let [x, y] = ats[index as usize];
        assert!(
            (centroid[0] - x).abs() <= element && (centroid[1] - y).abs() <= element,
            "PointSupport #{index}: centroid {centroid:?} must lie within one element \
             ({element} m) of ({x}, {y})"
        );
    }
}

#[test]
fn modal_off_body_point_support_is_an_error() {
    let eval = eval_source(
        r#"
structure ModalOffBody {
    param span : Length = 40mm
    let width  = 20mm
    let height = 10mm
    let mi = FEAMaterialInput(material: Steel_AISI_1045())
    let opts = ModalOptions(
        n_modes: 2,
        boundary_conditions: [
            FixedSupport(target: face(beam, "x_min")),
            PointSupport(at: point3(20mm, 10mm, 500mm))
        ],
        damping: NoDamping(),
        reference_direction: dir(0.0, 0.0, 1.0)
    )
    let result = modal_analysis(mi.material, span, width, height, opts)
    let beam = box(span, width, height)
}
"#,
    );
    assert!(
        errors(&eval)
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::FeaPointOffBody)),
        "an off-body PointSupport must fail the modal solve: {:#?}",
        eval.diagnostics
    );
    assert!(
        !matches!(
            eval.values.get(&ValueCellId::new("ModalOffBody", "result")),
            Some(Value::StructureInstance(_))
        ),
        "a failed modal solve must not yield a ModalResult"
    );
}

#[test]
fn modal_negative_radius_point_support_is_a_field_error() {
    let eval = eval_source(
        r#"
structure ModalNegativeRadius {
    param span : Length = 40mm
    let width  = 20mm
    let height = 10mm
    let mi = FEAMaterialInput(material: Steel_AISI_1045())
    let opts = ModalOptions(
        n_modes: 2,
        boundary_conditions: [
            FixedSupport(target: face(beam, "x_min")),
            PointSupport(at: point3(20mm, 10mm, 5mm), radius: -1mm)
        ],
        damping: NoDamping(),
        reference_direction: dir(0.0, 0.0, 1.0)
    )
    let result = modal_analysis(mi.material, span, width, height, opts)
    let beam = box(span, width, height)
}
"#,
    );
    assert!(
        errors(&eval).iter().any(|d| {
            d.code == Some(DiagnosticCode::FeaPointTargetFieldInvalid)
                && d.message.contains("PointSupport #1: radius")
        }),
        "a negative-radius PointSupport must fail the modal solve naming \
         `PointSupport #1: radius`: {:#?}",
        eval.diagnostics
    );
    assert!(
        !matches!(
            eval.values
                .get(&ValueCellId::new("ModalNegativeRadius", "result")),
            Some(Value::StructureInstance(_))
        ),
        "a failed modal solve must not yield a ModalResult"
    );
}
