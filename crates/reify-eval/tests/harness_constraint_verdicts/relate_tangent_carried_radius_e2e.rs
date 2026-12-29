//! The radius-carrying `tangent` form end to end on OCCT (task #5588).
//!
//! `examples/geometric_relations/tangent_roller_carried.ri` binds each cylinder
//! to a `CylindricalFeature`, so `tangent(roller.roll, base.top_plane)` reads
//! the roller's radius off the kernel's datum bundle. These tests pin that it
//! places the roller where `tangent_roller.ri`'s explicit `5mm` / `5mm, 7mm`
//! radii do, that an explicit trailing radius overrides the carried one, and
//! that a feature which is not cylindrical is refused with a coded error rather
//! than consumed.
//!
//! Declared from `harness_constraint_verdicts/main.rs` by a bare `mod`.
//! Guarded on [`reify_kernel_occt::OCCT_AVAILABLE`], because datum realization
//! is a kernel query.

use reify_constraints::scaling::RelateTolerance;
use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval::relate_solve::{
    RelateSolution, collect_relate_scope, realize_operand_datums, solve_scopes,
};
use reify_ir::Value;
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

const RIG: &str = "RollerRig";

fn skip_without_occt(test_name: &str) -> bool {
    if reify_kernel_occt::OCCT_AVAILABLE {
        return false;
    }
    eprintln!("skipping {test_name} (carried-radius tangent): OCCT not available");
    true
}

fn occt_engine() -> reify_eval::Engine {
    reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(reify_test_support::MockConstraintChecker::new()),
        Some(Box::new(reify_kernel_occt::OcctKernelHandle::spawn())),
    )
}

fn example(name: &str) -> String {
    let path = reify_test_support::examples_corpus::examples_dir()
        .join("geometric_relations")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read example {}: {e}", path.display()))
}

fn carried_source() -> String {
    example("tangent_roller_carried.ri")
}

fn explicit_source() -> String {
    example("tangent_roller.ri")
}

/// `source` with the one occurrence of `from` replaced by `to`.
fn replace_once(source: &str, from: &str, to: &str) -> String {
    assert_eq!(
        source.matches(from).count(),
        1,
        "the fixture must hold exactly one `{from}`"
    );
    source.replacen(from, to, 1)
}

/// `source` with the one occurrence of the call `from` in its `relate {}`
/// block replaced by `to`. The example headers quote the calls too.
fn replace_member(source: &str, from: &str, to: &str) -> String {
    let (head, block) = source
        .split_once("relate {")
        .expect("the fixture has a relate block");
    format!("{head}relate {{{}", replace_once(block, from, to))
}

/// The errors in `diagnostics`.
fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// Check `source` as `reify check` would, asserting that it raises no error.
fn checked(source: &str) -> FaithfulCheck {
    let check = check_source_as("tangent_rig", source);
    let check_errors = check.errors();
    assert!(check_errors.is_empty(), "check errors: {check_errors:?}");
    check
}

/// Compile `source`, which must check clean, and solve its relate scopes
/// through the build pass's entry, returning `RollerRig`'s solution and the
/// roller's local `roller_member` datum with the base's top plane.
fn solve(source: &str, roller_member: &str) -> (RelateSolution, Value, Value) {
    let check = checked(source);
    let module = check.entry();
    let mut engine = occt_engine();
    let solution = solve_scopes(module, &mut engine)
        .into_iter()
        .find(|(name, _)| name == RIG)
        .unwrap_or_else(|| panic!("`solve_scopes` returned no solution for `{RIG}`"))
        .1;

    let template = module
        .templates
        .iter()
        .find(|t| t.name == RIG)
        .expect("the rig template");
    let scope = collect_relate_scope(template);
    let realized = realize_operand_datums(&scope, module, &mut engine, &Default::default());
    let datum = |sub: &str, member: &str| {
        realized
            .get(sub, member)
            .unwrap_or_else(|| panic!("{sub}.{member} must be realized"))
            .clone()
    };
    (
        solution,
        datum("roller", roller_member),
        datum("base", "top_plane"),
    )
}

/// A solution's roller pose, which must exist, after asserting the solve
/// raised no error.
fn roller_pose(solution: &RelateSolution) -> &Value {
    let solve_errors = errors(&solution.diagnostics);
    assert!(solve_errors.is_empty(), "solve errors: {solve_errors:?}");
    solution
        .poses
        .get("roller")
        .expect("the `at auto` roller must receive a solved pose")
}

fn coords(v: &Value) -> [f64; 3] {
    let Value::Point(cs) = v else {
        panic!("expected a Value::Point, got {v:?}");
    };
    let mut o = [f64::NAN; 3];
    for (slot, c) in o.iter_mut().zip(cs) {
        *slot = c.as_f64().unwrap_or(f64::NAN);
    }
    o
}

fn direction(v: &Value) -> [f64; 3] {
    let Value::Direction(u) = v else {
        panic!("expected a Value::Direction, got {v:?}");
    };
    u.components()
}

/// A Frame's origin in metres and its basis quaternion `[w, x, y, z]`.
fn frame_parts(v: &Value) -> ([f64; 3], [f64; 4]) {
    let Value::Frame { origin, basis } = v else {
        panic!("expected a Value::Frame, got {v:?}");
    };
    let Value::Orientation { w, x, y, z } = basis.as_ref() else {
        panic!("a frame basis is a Value::Orientation, got {basis:?}");
    };
    (coords(origin), [*w, *x, *y, *z])
}

/// `v` rotated by the unit quaternion `q = [w, x, y, z]`.
fn rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let [w, x, y, z] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

/// The signed distance from `plane` to the roller's local axis `axis` placed
/// by `pose`, measured independently of the solver's residuals.
fn axis_to_plane_m(pose: &Value, axis: &Value, plane: &Value) -> f64 {
    let Value::Axis { origin, .. } = axis else {
        panic!("the roller's datum must be a Value::Axis, got {axis:?}");
    };
    let Value::Plane { origin: p0, normal } = plane else {
        panic!("the base's datum must be a Value::Plane, got {plane:?}");
    };
    let (t, q) = frame_parts(pose);
    let local = rotate(q, coords(origin));
    let placed = [local[0] + t[0], local[1] + t[1], local[2] + t[2]];
    let p0 = coords(p0);
    let n = direction(normal);
    (0..3).map(|i| (placed[i] - p0[i]) * n[i]).sum()
}

/// Two solved poses agree within the relate assertion rung: the origins in
/// metres, the basis quaternions per component, up to the quaternion's sign.
fn assert_same_pose(a: &Value, b: &Value, what: &str) {
    let tol = RelateTolerance::kernel_default();
    let (oa, qa) = frame_parts(a);
    let (ob, qb) = frame_parts(b);
    let origin_gap = (0..3).map(|i| (oa[i] - ob[i]).abs()).fold(0.0, f64::max);
    assert!(
        origin_gap <= tol.assertion(),
        "{what}: origins {oa:?} and {ob:?} are {origin_gap:e} m apart"
    );
    let sign = if (0..4).map(|i| qa[i] * qb[i]).sum::<f64>() < 0.0 {
        -1.0
    } else {
        1.0
    };
    let basis_gap = (0..4)
        .map(|i| (qa[i] - sign * qb[i]).abs())
        .fold(0.0, f64::max);
    assert!(
        basis_gap <= tol.assertion_dimensionless(),
        "{what}: bases {qa:?} and {qb:?} differ by {basis_gap:e}"
    );
}

/// (i) The carried example places the roller where tangent_roller.ri's
/// explicit 5 mm / 5 mm, 7 mm radii do, spending the same 3 DOF.
#[test]
fn the_carried_example_solves_like_the_explicit_one() {
    if skip_without_occt("the_carried_example_solves_like_the_explicit_one") {
        return;
    }
    let (carried, _, _) = solve(&carried_source(), "roll");
    let (explicit, _, _) = solve(&explicit_source(), "axis");

    assert_same_pose(
        roller_pose(&carried),
        roller_pose(&explicit),
        "carried vs explicit",
    );
    assert_eq!(
        (carried.spent, carried.free),
        (3, 3),
        "cylinder/plane (2) + cylinder/cylinder (1)"
    );
    assert_eq!(
        (
            carried.spent,
            carried.free,
            carried.driving,
            carried.redundant
        ),
        (
            explicit.spent,
            explicit.free,
            explicit.driving,
            explicit.redundant
        )
    );
}

/// (ii) An explicit trailing radius overrides the carried one: the overridden
/// carried source solves to the explicit source's pose at the same 6 mm /
/// 7 mm, and its roller sits about 1 mm further from the plate than the
/// carried 5 mm run's.
#[test]
fn an_explicit_radius_overrides_the_carried_one_end_to_end() {
    if skip_without_occt("an_explicit_radius_overrides_the_carried_one_end_to_end") {
        return;
    }
    let carried = carried_source();
    let overridden = replace_member(
        &replace_member(
            &carried,
            "tangent(roller.roll, base.top_plane)",
            "tangent(roller.roll, base.top_plane, 6mm)",
        ),
        "tangent(roller.roll, idler.post)",
        "tangent(roller.roll, idler.post, 6mm, 7mm)",
    );
    let explicit = replace_member(
        &replace_member(
            &explicit_source(),
            "tangent(roller.axis, base.top_plane, 5mm)",
            "tangent(roller.axis, base.top_plane, 6mm)",
        ),
        "tangent(roller.axis, idler.axis, 5mm, 7mm)",
        "tangent(roller.axis, idler.axis, 6mm, 7mm)",
    );

    let (overridden, roll, plane) = solve(&overridden, "roll");
    let (explicit, _, _) = solve(&explicit, "axis");
    let (carried, _, _) = solve(&carried, "roll");

    assert_same_pose(
        roller_pose(&overridden),
        roller_pose(&explicit),
        "overridden carried vs explicit at 6 mm / 7 mm",
    );

    let tol = RelateTolerance::kernel_default().assertion();
    let overridden_gap = axis_to_plane_m(roller_pose(&overridden), &roll, &plane).abs();
    let carried_gap = axis_to_plane_m(roller_pose(&carried), &roll, &plane).abs();
    assert!(
        (overridden_gap - 0.006).abs() <= tol,
        "the override's 6 mm radius won: its axis sits {overridden_gap} m off the plate"
    );
    assert!(
        (carried_gap - 0.005).abs() <= tol,
        "the carried run uses the kernel's 5 mm: its axis sits {carried_gap} m off the plate"
    );
    assert!(
        ((overridden_gap - carried_gap) - 0.001).abs() <= tol,
        "the two runs differ by the 1 mm override: {overridden_gap} vs {carried_gap}"
    );
}

/// (iii) A `CylindricalFeature` over a box is refused with a coded error naming
/// the operand, and neither tangency over it is consumed.
#[test]
fn a_box_bound_as_a_cylindrical_feature_is_refused() {
    if skip_without_occt("a_box_bound_as_a_cylindrical_feature_is_refused") {
        return;
    }
    let source = replace_once(
        &carried_source(),
        "rotate(cylinder(5mm, 40mm), dir(0.0, 1.0, 0.0), 90deg)",
        "box(10mm, 10mm, 10mm)",
    );
    // The compiler only asks that the binding be a feature; a box is one.
    let check = checked(&source);
    let solution = solve_scopes(check.entry(), &mut occt_engine())
        .into_iter()
        .find(|(name, _)| name == RIG)
        .unwrap_or_else(|| panic!("`solve_scopes` returned no solution for `{RIG}`"))
        .1;

    let refused: Vec<&Diagnostic> = solution
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeNotConformingToTrait))
        .collect();
    assert_eq!(
        refused.len(),
        2,
        "one coded refusal per tangency over roller.roll: {:?}",
        solution.diagnostics
    );
    for d in &refused {
        assert_eq!(d.severity, Severity::Error, "{d:?}");
        assert!(d.message.contains("`roller.roll`"), "{d:?}");
        assert!(d.message.contains("CylindricalFeature"), "{d:?}");
    }
    assert_eq!(
        (solution.driving, solution.redundant, solution.spent),
        (0, 0, 0),
        "neither tangency over the box is consumed or spends a DOF"
    );
}

/// One roller whose 5 mm cylinder is reached through every initializer a
/// datum-trait let accepts, each binding tangent to the plate.
const EVERY_BINDING: &str = r#"
import std.geometry.traits

structure Core {
    let body = cylinder(5mm, 40mm)
}

structure Roller {
    param solid : Solid = cylinder(5mm, 40mm)
    sub core : Core
    let body = cylinder(5mm, 40mm)
    let alias = body
    let bodies = [cylinder(5mm, 40mm), cylinder(6mm, 40mm)]
    let element = bodies[0]
    let lifted = self.core.body
    let by_let : CylindricalFeature = body
    let by_self : CylindricalFeature = self.body
    let by_alias : CylindricalFeature = alias
    let by_param : CylindricalFeature = solid
    let by_element : CylindricalFeature = element
    let by_lifted : CylindricalFeature = lifted
}

structure Base {
    let top = rectangle(60mm, 60mm)
    let top_plane : Plane = top.plane
}

structure RollerRig {
    sub roller : Roller at auto
    sub base : Base

    relate {
        tangent(roller.by_let, base.top_plane)
        tangent(roller.by_self, base.top_plane)
        tangent(roller.by_alias, base.top_plane)
        tangent(roller.by_param, base.top_plane)
        tangent(roller.by_element, base.top_plane)
        tangent(roller.by_lifted, base.top_plane)
    }
}
"#;

/// (iv) Whatever binding the compiler accepts, the realization binds: each
/// names the 5 mm cylinder and reads its axis and radius off the kernel. The
/// scope is realized only, because the six tangencies repeat one constraint.
#[test]
fn every_accepted_binding_reads_its_radius_off_the_kernel() {
    if skip_without_occt("every_accepted_binding_reads_its_radius_off_the_kernel") {
        return;
    }
    let check = checked(EVERY_BINDING);
    let module = check.entry();
    let template = module
        .templates
        .iter()
        .find(|t| t.name == RIG)
        .expect("the rig template");
    let scope = collect_relate_scope(template);
    let realized = realize_operand_datums(&scope, module, &mut occt_engine(), &Default::default());

    let tol = RelateTolerance::kernel_default().assertion();
    for member in [
        "by_let",
        "by_self",
        "by_alias",
        "by_param",
        "by_element",
        "by_lifted",
    ] {
        assert_eq!(realized.refusal("roller", member), None, "{member}");
        let datum = realized.get("roller", member);
        assert!(
            matches!(datum, Some(Value::Axis { .. })),
            "{member}: {datum:?}"
        );
        let radius = realized
            .attrs("roller", member)
            .and_then(|attrs| attrs.radius)
            .unwrap_or_else(|| panic!("{member} must carry a radius"));
        assert!((radius - 0.005).abs() <= tol, "{member}: radius {radius} m");
    }
}

/// A parametric roller whose carried radius is its own param `r`, 5 mm by
/// default. `@SUB@` declares the roller sub, `@Z@` lifts its body and `@CALL@`
/// is the relate block. The rig's own `s` and `post` are on no sub.
const PARAMETRIC: &str = r#"
import std.geometry.traits

structure Roller {
    param r : Length = 5mm
    let body = translate(rotate(cylinder(r, 40mm), dir(0.0, 1.0, 0.0), 90deg), 0mm, 0mm, @Z@)
    let axis : Axis = body.axis
    let roll : CylindricalFeature = body
}

structure Base {
    let top = rectangle(60mm, 60mm)
    let top_plane : Plane = top.plane
}

structure RollerRig {
    param s : Length = 9mm
    let post_body = cylinder(7mm, 40mm)
    let post : CylindricalFeature = post_body
    @SUB@
    sub base : Base

    relate {
        @CALL@
    }
}
"#;

const CARRIED_CALL: &str = "tangent(roller.roll, base.top_plane)";
const EXPLICIT_CALL: &str = "tangent(roller.roll, base.top_plane, 9mm)";

fn parametric(sub: &str, z: &str, call: &str) -> String {
    let source = replace_once(PARAMETRIC, "@SUB@", sub);
    let source = replace_once(&source, "@Z@", z);
    replace_once(&source, "@CALL@", call)
}

/// (v) A roller placed with its radius param overridden is never solved at the
/// structure's default radius: the carried call is a coded error naming the
/// sub, in every spelling of the override, and the explicit 9 mm call places it
/// 9 mm off the plate. Reproduces defect `review:5588:320074997880`.
#[test]
fn a_carried_radius_on_an_overridden_sub_is_refused_by_the_solve() {
    if skip_without_occt("a_carried_radius_on_an_overridden_sub_is_refused_by_the_solve") {
        return;
    }
    for sub in [
        "sub roller : Roller { r = 9mm } at auto",
        "sub roller = Roller(r: 9mm) at auto",
    ] {
        let (carried, _, _) = solve(&parametric(sub, "2mm", CARRIED_CALL), "roll");
        let solve_errors = errors(&carried.diagnostics);
        let [refusal] = solve_errors.as_slice() else {
            panic!("{sub}: one refusal, got {:?}", carried.diagnostics);
        };
        assert_eq!(
            refusal.code,
            Some(DiagnosticCode::RelateExpectsRelation),
            "{sub}: {refusal:?}"
        );
        for needle in ["`roller.roll`", "sub `roller`", "explicit"] {
            assert!(
                refusal.message.contains(needle),
                "{sub}: names {needle}: {refusal:?}"
            );
        }
        assert_eq!(
            (carried.driving, carried.redundant),
            (0, 0),
            "{sub}: the refused tangency is not consumed"
        );

        let (explicit, roll, plane) = solve(&parametric(sub, "2mm", EXPLICIT_CALL), "roll");
        let gap = axis_to_plane_m(roller_pose(&explicit), &roll, &plane).abs();
        assert!(
            (gap - 0.009).abs() <= RelateTolerance::kernel_default().assertion(),
            "{sub}: the explicit 9 mm places the axis {gap} m off the plate"
        );
    }
}

/// (vi) Grounded, the same overridden roller is counted unverifiable, whether
/// it truly touches the plate (9 mm up) or sinks into it (5 mm up, where the
/// default radius would pass). The explicit 9 mm form is decided.
#[test]
fn a_carried_radius_on_an_overridden_sub_is_not_judged_when_grounded() {
    if skip_without_occt("a_carried_radius_on_an_overridden_sub_is_not_judged_when_grounded") {
        return;
    }
    let facts = |z: &str, call: &str| {
        let source = parametric("sub roller : Roller { r = 9mm }", z, call);
        let (solution, _, _) = solve(&source, "roll");
        let facts = solution.static_facts.expect("a zero-auto scope");
        let warned = solution.diagnostics.iter().any(|d| {
            d.code == Some(DiagnosticCode::RelateStaticUnverifiable)
                && d.message.contains("sub `roller`")
        });
        (facts.verified, facts.violated, facts.unverifiable, warned)
    };
    for z in ["9mm", "5mm"] {
        assert_eq!(facts(z, CARRIED_CALL), (0, 0, 1, true), "carried at {z}");
    }
    assert_eq!(facts("9mm", EXPLICIT_CALL), (1, 0, 0, false));
    assert_eq!(facts("5mm", EXPLICIT_CALL), (0, 1, 0, false));
}

/// (vii) The refusal is the overridden sub's alone: with no override the same
/// parametric roller carries its default 5 mm.
#[test]
fn a_parametric_roller_without_an_override_carries_its_default_radius() {
    if skip_without_occt("a_parametric_roller_without_an_override_carries_its_default_radius") {
        return;
    }
    let source = parametric("sub roller : Roller at auto", "2mm", CARRIED_CALL);
    let (solution, roll, plane) = solve(&source, "roll");
    let gap = axis_to_plane_m(roller_pose(&solution), &roll, &plane).abs();
    assert!(
        (gap - 0.005).abs() <= RelateTolerance::kernel_default().assertion(),
        "the axis sits {gap} m off the plate"
    );
}

const DEFAULT_SUB: &str = "sub roller : Roller at auto";
const OVERRIDDEN_SUB: &str = "sub roller : Roller { r = 9mm } at auto";

/// The one error `solution` raised, which must be a refusal to consume a
/// relate member.
fn sole_refusal(solution: &RelateSolution) -> &str {
    let solve_errors = errors(&solution.diagnostics);
    let [refusal] = solve_errors.as_slice() else {
        panic!("one refusal, got {:?}", solution.diagnostics);
    };
    assert_eq!(
        refusal.code,
        Some(DiagnosticCode::RelateExpectsRelation),
        "{refusal:?}"
    );
    &refusal.message
}

/// (viii) The solve reads an explicit radius only from a literal. A param or an
/// expression is refused, naming the radius and that rule, rather than dropped:
/// a tangency with no radius has no residual row and reads as satisfied.
#[test]
fn an_explicit_radius_that_is_not_a_literal_is_refused() {
    if skip_without_occt("an_explicit_radius_that_is_not_a_literal_is_refused") {
        return;
    }
    for (roller_member, radius) in [("roll", "s"), ("axis", "s"), ("roll", "2 * 4.5mm")] {
        let call = &format!("tangent(roller.{roller_member}, base.top_plane, {radius})");
        let (solved, _, _) = solve(&parametric(OVERRIDDEN_SUB, "2mm", call), roller_member);
        let message = sole_refusal(&solved);
        for needle in ["argument 3", "radius", "literal"] {
            assert!(
                message.contains(needle),
                "{call}: names {needle}: {message}"
            );
        }
        assert_eq!(
            (solved.driving, solved.redundant),
            (0, 0),
            "{call}: the refused tangency is not consumed"
        );

        let grounded = "sub roller : Roller { r = 9mm }";
        let (judged, _, _) = solve(&parametric(grounded, "9mm", call), roller_member);
        let facts = judged.static_facts.expect("a zero-auto scope");
        assert_eq!(
            (facts.verified, facts.violated, facts.unverifiable),
            (0, 0, 1),
            "{call}: grounded"
        );
        assert!(
            judged
                .diagnostics
                .iter()
                .any(|d| d.message.contains("literal")),
            "{call}: grounded: {:?}",
            judged.diagnostics
        );
    }
}

/// (ix) An operand that is not a sub's member has no realized datum. The call
/// over it is refused, naming the argument, and its neighbour still solves.
#[test]
fn a_tangent_over_the_scopes_own_feature_is_refused() {
    if skip_without_occt("a_tangent_over_the_scopes_own_feature_is_refused") {
        return;
    }
    for call in [
        "tangent(roller.roll, post)",
        "tangent(roller.roll, post, 5mm, 7mm)",
    ] {
        let members = format!("{CARRIED_CALL}\n        {call}");
        let (solved, _, _) = solve(&parametric(DEFAULT_SUB, "2mm", &members), "roll");
        let message = sole_refusal(&solved);
        for needle in ["member 2", "argument 2", "sub"] {
            assert!(
                message.contains(needle),
                "{call}: names {needle}: {message}"
            );
        }
        assert_eq!(
            (solved.driving, solved.redundant),
            (1, 0),
            "{call}: only the carried neighbour is consumed"
        );
    }
}

/// (x) A radius read off a sub's own param is the structure's default, like the
/// carried one: a sub that overrides a param is refused it, and a sub that does
/// not is placed by it.
#[test]
fn an_explicit_radius_read_off_an_overridden_sub_is_refused() {
    if skip_without_occt("an_explicit_radius_read_off_an_overridden_sub_is_refused") {
        return;
    }
    let call = "tangent(roller.roll, base.top_plane, roller.r)";
    let (overridden, _, _) = solve(&parametric(OVERRIDDEN_SUB, "2mm", call), "roll");
    let message = sole_refusal(&overridden);
    for needle in ["`roller.r`", "sub `roller`", "literal"] {
        assert!(message.contains(needle), "names {needle}: {message}");
    }
    assert_eq!((overridden.driving, overridden.redundant), (0, 0));

    let (default, roll, plane) = solve(&parametric(DEFAULT_SUB, "2mm", call), "roll");
    let gap = axis_to_plane_m(roller_pose(&default), &roll, &plane).abs();
    assert!(
        (gap - 0.005).abs() <= RelateTolerance::kernel_default().assertion(),
        "the axis sits {gap} m off the plate"
    );
}

/// (xi) A negated literal is a literal radius: it seats the roller on the
/// other side of the plate (docs/design/geometric-relations.md §7, signed
/// radii).
#[test]
fn a_negative_literal_radius_seats_the_roller_on_the_other_side() {
    if skip_without_occt("a_negative_literal_radius_seats_the_roller_on_the_other_side") {
        return;
    }
    let signed_gap = |radius: &str| {
        let call = format!("tangent(roller.roll, base.top_plane, {radius})");
        let (solution, roll, plane) = solve(&parametric(DEFAULT_SUB, "2mm", &call), "roll");
        axis_to_plane_m(roller_pose(&solution), &roll, &plane)
    };
    let (above, below) = (signed_gap("9mm"), signed_gap("-9mm"));
    let tol = RelateTolerance::kernel_default().assertion();
    assert!((above.abs() - 0.009).abs() <= tol, "9mm sits {above} m off");
    assert!(
        (above + below).abs() <= tol,
        "-9mm mirrors 9mm: {above} m and {below} m"
    );
}
