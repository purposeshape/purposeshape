//! Kernel-free unit tests of the radius-carrying `tangent` form (task #5588).
//!
//! A 2-operand `tangent` over `CylindricalFeature` / `SphericalFeature`
//! operands is built as #5540's explicit form, with each curved operand's
//! carried radius appended as a trailing scalar
//! (docs/design/geometric-relations.md §7). An explicit trailing radius is the
//! override and keeps its value. An operand whose feature does not conform is
//! refused with a coded error, never consumed with a missing radius.
//!
//! The datums are hand-built, as a child module of `relate_solve` may do, so no
//! geometry kernel is involved.

use std::collections::HashMap;

use reify_constraints::relate_solve::RelationInstance;
use reify_core::{DiagnosticCode, Severity};
use reify_ir::{DatumAttrs, DatumForm, DatumTrait, FaceSurfaceKind, Value};

use super::test_fixtures::{axis_v, plane_v, point3v, relate_scope};
use super::{
    RealizedDatums, RelateScope, RelationMiss, StaticRelateFacts, TraitRefusal, TraitRefusalCause,
    relation_instance, solve_relate_scope, unconsumable_relation_diagnostic, verify_static_scope,
};

const SOURCE: &str = r#"
import std.geometry.traits

structure Base {
    let top = rectangle(60mm, 60mm)
    let top_plane : Plane = top.plane
}

structure Roller {
    let body = cylinder(5mm, 40mm)
    let roll : CylindricalFeature = body
}

structure Idler {
    let body = cylinder(7mm, 40mm)
    let post : CylindricalFeature = body
}

structure Ball {
    let body = sphere(4mm)
    let shell : SphericalFeature = body
}

structure Rig {
    sub roller : Roller at auto
    sub base : Base
    sub idler : Idler
    sub ball : Ball

    relate {
        tangent(roller.roll, base.top_plane)
        tangent(roller.roll, idler.post)
        tangent(roller.roll, base.top_plane, 6mm)
        tangent(ball.shell, base.top_plane)
    }
}

structure FixedRig {
    sub roller : Roller
    sub base : Base

    relate {
        tangent(roller.roll, base.top_plane)
    }
}
"#;

/// `Rig`'s members, in source order.
const CARRIED_PLANE: usize = 0;
const CARRIED_PAIR: usize = 1;
const OVERRIDE_PLANE: usize = 2;
const CARRIED_SPHERE: usize = 3;

const ROLLER_R: f64 = 0.005;
const IDLER_R: f64 = 0.007;
const BALL_R: f64 = 0.004;

fn cylinder(radius: f64) -> DatumAttrs {
    DatumAttrs {
        radius: Some(radius),
        ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Cylinder))
    }
}

fn sphere(radius: f64) -> DatumAttrs {
    DatumAttrs {
        radius: Some(radius),
        ..DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Sphere))
    }
}

fn plane() -> DatumAttrs {
    DatumAttrs::of(DatumForm::Surface(FaceSurfaceKind::Plane))
}

fn roller_axis() -> Value {
    axis_v((0.0, 0.0, 0.0), (1.0, 0.0, 0.0))
}

fn idler_axis() -> Value {
    axis_v((0.0, 0.02, 0.0), (0.0, 0.0, 1.0))
}

fn top_plane() -> Value {
    plane_v((0.0, 0.0, 0.0), (0.0, 0.0, 1.0))
}

/// 4 mm above the plate, so the ball's own tangency holds where it stands.
fn ball_centre() -> Value {
    point3v(0.0, 0.0, 0.004)
}

/// One realized operand: its datum, its attributes and its refusal.
type Entry = (
    &'static str,
    &'static str,
    Value,
    Option<DatumAttrs>,
    Option<TraitRefusal>,
);

/// Hand-build a [`RealizedDatums`] as the realization would: each datum-trait
/// operand bound to its projected datum and attributes, or refused.
fn realized(entries: Vec<Entry>) -> RealizedDatums {
    let mut operands = HashMap::new();
    let mut attrs = HashMap::new();
    let mut refusals = HashMap::new();
    for (sub, member, datum, a, refusal) in entries {
        let key = (sub.to_string(), member.to_string());
        if let Some(a) = a {
            attrs.insert(key.clone(), a);
        }
        if let Some(refusal) = refusal {
            refusals.insert(key.clone(), refusal);
        }
        operands.insert(key, datum);
    }
    RealizedDatums {
        operands,
        attrs,
        refusals,
    }
}

/// Every `Rig` operand realized and conforming.
fn conforming() -> Vec<Entry> {
    vec![
        (
            "roller",
            "roll",
            roller_axis(),
            Some(cylinder(ROLLER_R)),
            None,
        ),
        ("idler", "post", idler_axis(), Some(cylinder(IDLER_R)), None),
        ("ball", "shell", ball_centre(), Some(sphere(BALL_R)), None),
        ("base", "top_plane", top_plane(), Some(plane()), None),
    ]
}

/// [`conforming`] with `sub.member` replaced by `entry`.
fn with(sub: &str, member: &str, entry: Entry) -> RealizedDatums {
    let mut entries = conforming();
    for e in &mut entries {
        if e.0 == sub && e.1 == member {
            *e = entry.clone();
        }
    }
    realized(entries)
}

fn rig() -> RelateScope {
    relate_scope(SOURCE, "Rig")
}

/// Each operand of `inst` as `(sub, datum, attrs)`; `Operand` has no
/// `PartialEq`.
fn operands(inst: &RelationInstance) -> Vec<(Option<String>, Value, Option<DatumAttrs>)> {
    inst.operands
        .iter()
        .map(|o| (o.sub.clone(), o.datum.clone(), o.attrs))
        .collect()
}

fn datum(sub: &str, v: Value, attrs: DatumAttrs) -> (Option<String>, Value, Option<DatumAttrs>) {
    (Some(sub.to_string()), v, Some(attrs))
}

fn radius(metres: f64) -> (Option<String>, Value, Option<DatumAttrs>) {
    (None, Value::length(metres), None)
}

fn build(scope: &RelateScope, member: usize, realized: &RealizedDatums) -> RelationInstance {
    relation_instance(&scope.relations[member], scope, realized).unwrap_or_else(|miss| {
        panic!("member {member} must build an instance, missed with {miss:?}")
    })
}

/// (a) `tangent(roller.roll, base.top_plane)` is built as
/// `tangent(roller.axis, base.top_plane, r_roller)`.
#[test]
fn a_carried_cylinder_plane_tangent_appends_the_rollers_radius() {
    let inst = build(&rig(), CARRIED_PLANE, &realized(conforming()));
    assert_eq!(
        operands(&inst),
        vec![
            datum("roller", roller_axis(), cylinder(ROLLER_R)),
            datum("base", top_plane(), plane()),
            radius(ROLLER_R),
        ]
    );
}

/// (b) Two carried radii are appended in operand order, so a swapped pair
/// cannot pass: the roller's and the idler's radii differ.
#[test]
fn a_carried_cylinder_pair_appends_both_radii_in_operand_order() {
    let inst = build(&rig(), CARRIED_PAIR, &realized(conforming()));
    assert_eq!(
        operands(&inst),
        vec![
            datum("roller", roller_axis(), cylinder(ROLLER_R)),
            datum("idler", idler_axis(), cylinder(IDLER_R)),
            radius(ROLLER_R),
            radius(IDLER_R),
        ]
    );
}

/// The sphere side carries its radius the same way.
#[test]
fn a_carried_sphere_plane_tangent_appends_the_balls_radius() {
    let inst = build(&rig(), CARRIED_SPHERE, &realized(conforming()));
    assert_eq!(
        operands(&inst),
        vec![
            datum("ball", ball_centre(), sphere(BALL_R)),
            datum("base", top_plane(), plane()),
            radius(BALL_R),
        ]
    );
}

/// (c) An explicit trailing radius is the override: it keeps its 6 mm and the
/// carried 5 mm is not appended beside it.
#[test]
fn an_explicit_radius_overrides_the_carried_one() {
    let inst = build(&rig(), OVERRIDE_PLANE, &realized(conforming()));
    assert_eq!(
        operands(&inst),
        vec![
            datum("roller", roller_axis(), cylinder(ROLLER_R)),
            datum("base", top_plane(), plane()),
            radius(0.006),
        ]
    );
}

fn refused(cause: TraitRefusalCause) -> TraitRefusal {
    TraitRefusal {
        trait_: DatumTrait::Cylindrical,
        cause,
    }
}

fn non_conforming(sub: &str, member: &str, refusal: TraitRefusal) -> RelationMiss {
    RelationMiss::NonConformingOperand {
        operand: (sub.to_string(), member.to_string()),
        refusal,
    }
}

/// (d) An operand the realization refused misses with its refusal, at every
/// argument count: the explicit override does not rescue a feature that is not
/// cylindrical.
#[test]
fn a_refused_operand_misses_naming_the_operand_and_its_trait() {
    let refusal = refused(TraitRefusalCause::NoUniqueDatum { candidates: 0 });
    let realized = with(
        "roller",
        "roll",
        ("roller", "roll", Value::Undef, None, Some(refusal)),
    );
    let scope = rig();
    for member in [CARRIED_PLANE, CARRIED_PAIR, OVERRIDE_PLANE] {
        assert_eq!(
            relation_instance(&scope.relations[member], &scope, &realized).err(),
            Some(non_conforming("roller", "roll", refusal)),
            "member {member}"
        );
    }
}

/// (e) A curved operand with no carried radius at argument count 2 misses as
/// `NoRadius`. It is never built with a short scalar list, which would read as
/// a tangency with a radius missing.
#[test]
fn a_carried_tangent_whose_operand_has_no_radius_misses_with_no_radius() {
    let scope = rig();
    let roller_bare = with(
        "roller",
        "roll",
        ("roller", "roll", roller_axis(), None, None),
    );
    assert_eq!(
        relation_instance(&scope.relations[CARRIED_PLANE], &scope, &roller_bare).err(),
        Some(non_conforming(
            "roller",
            "roll",
            refused(TraitRefusalCause::NoRadius)
        ))
    );

    let idler_bare = with(
        "idler",
        "post",
        (
            "idler",
            "post",
            idler_axis(),
            Some(DatumAttrs::of(DatumForm::Surface(
                FaceSurfaceKind::Cylinder,
            ))),
            None,
        ),
    );
    assert_eq!(
        relation_instance(&scope.relations[CARRIED_PAIR], &scope, &idler_bare).err(),
        Some(non_conforming(
            "idler",
            "post",
            refused(TraitRefusalCause::NoRadius)
        ))
    );
}

/// The non-conforming miss renders as a coded Error naming the operand and the
/// trait, with the refusal's cause.
#[test]
fn a_non_conforming_operand_renders_a_coded_error() {
    let refusal = refused(TraitRefusalCause::NoUniqueDatum { candidates: 0 });
    let diagnostic = unconsumable_relation_diagnostic(0, non_conforming("roller", "roll", refusal));
    assert_eq!(diagnostic.severity, Severity::Error, "{diagnostic:?}");
    assert_eq!(
        diagnostic.code,
        Some(DiagnosticCode::TypeNotConformingToTrait),
        "{diagnostic:?}"
    );
    for needle in [
        "`roller.roll`".to_string(),
        "CylindricalFeature".to_string(),
        refusal.to_string(),
    ] {
        assert!(
            diagnostic.message.contains(&needle),
            "the message names {needle:?}: {}",
            diagnostic.message
        );
    }
}

/// Through the auto-ful solve: every member over the refused roller is left
/// unconsumed with that coded Error, and none is counted as driving or
/// redundant.
#[test]
fn the_solve_reports_a_refused_operand_and_consumes_none_of_its_relations() {
    let refusal = refused(TraitRefusalCause::WrongForm(Some(DatumForm::Surface(
        FaceSurfaceKind::Cone,
    ))));
    let realized = with(
        "roller",
        "roll",
        ("roller", "roll", Value::Undef, None, Some(refusal)),
    );
    let solution = solve_relate_scope(&rig(), &realized);

    let refused: Vec<_> = solution
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeNotConformingToTrait))
        .collect();
    assert_eq!(
        refused.len(),
        3,
        "one coded error per member over roller.roll: {:?}",
        solution.diagnostics
    );
    assert!(
        refused.iter().all(|d| d.severity == Severity::Error),
        "{refused:?}"
    );
    assert_eq!(
        solution.driving + solution.redundant,
        1,
        "only the ball's tangency is consumed: {} driving + {} redundant",
        solution.driving,
        solution.redundant
    );
}

/// The zero-auto arm counts a refused operand's relation as unverifiable,
/// naming the operand, its trait and the refusal's cause.
#[test]
fn the_static_arm_counts_a_refused_operand_unverifiable() {
    let scope = relate_scope(SOURCE, "FixedRig");
    assert!(scope.auto_unknowns.is_empty());
    let refusal = refused(TraitRefusalCause::NoUniqueDatum { candidates: 2 });
    let realized = realized(vec![
        ("roller", "roll", Value::Undef, None, Some(refusal)),
        ("base", "top_plane", top_plane(), Some(plane()), None),
    ]);
    let solution = verify_static_scope(&scope, &realized);

    assert_eq!(
        solution.static_facts,
        Some(StaticRelateFacts {
            verified: 0,
            violated: 0,
            unverifiable: 1,
        }),
        "{:?}",
        solution.diagnostics
    );
    let unverifiable: Vec<&str> = solution
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::RelateStaticUnverifiable))
        .map(|d| d.message.as_str())
        .collect();
    let [message] = unverifiable.as_slice() else {
        panic!(
            "one unverifiable diagnostic, got {:?}",
            solution.diagnostics
        );
    };
    for needle in [
        "`roller.roll`".to_string(),
        "CylindricalFeature".to_string(),
        refusal.to_string(),
    ] {
        assert!(message.contains(&needle), "names {needle:?}: {message}");
    }
}

const OVERRIDES: &str = r#"
import std.geometry.traits

structure Roller {
    param r : Length = 5mm
    let body = cylinder(r, 40mm)
    let roll : CylindricalFeature = body
}

structure Rig {
    param wide : Length = 9mm
    sub plain : Roller
    sub called = Roller(r: 9mm)
    sub bodied : Roller { r = wide }
    sub solved : Roller { r = auto }
    sub placed : Roller at auto

    relate {
        tangent(plain.roll, called.roll)
        tangent(plain.roll, called.roll, 5mm, 6mm)
    }
}
"#;

/// Every spelling of a param override is recorded, in declaration order, and a
/// sub with none is not.
#[test]
fn collect_relate_scope_records_the_subs_that_override_a_param() {
    let scope = relate_scope(OVERRIDES, "Rig");
    assert_eq!(scope.overridden, ["called", "bodied", "solved"]);
}

/// An overridden sub on either side leaves the carried form without a radius,
/// and the miss names that sub's operand. The explicit form is built.
#[test]
fn a_carried_radius_on_an_overridden_sub_misses_and_an_explicit_one_does_not() {
    let scope = relate_scope(OVERRIDES, "Rig");
    let axis = || Some(cylinder(ROLLER_R));
    let realized = realized(vec![
        ("plain", "roll", roller_axis(), axis(), None),
        ("called", "roll", idler_axis(), axis(), None),
    ]);
    assert_eq!(
        relation_instance(&scope.relations[0], &scope, &realized).err(),
        Some(RelationMiss::OverriddenSubRadius {
            operand: ("called".to_string(), "roll".to_string()),
        })
    );
    assert_eq!(
        operands(&build(&scope, 1, &realized))[2..],
        [radius(0.005), radius(0.006)]
    );
}

const ARGUMENTS: &str = r#"
import std.geometry.traits

structure Base {
    let top = rectangle(60mm, 60mm)
    let top_plane : Plane = top.plane
}

structure Roller {
    param r : Length = 5mm
    let body = cylinder(r, 40mm)
    let roll : CylindricalFeature = body
}

structure Rig {
    param s : Length = 9mm
    let post_body = cylinder(7mm, 40mm)
    let post : CylindricalFeature = post_body
    sub roller : Roller
    sub wide : Roller { r = 9mm }
    sub posts : Keyed<Roller> { "a" => { r = 5mm } }
    sub base : Base

    relate {
        tangent(roller.roll, base.top_plane, s)
        tangent(roller.roll, base.top_plane, 2 * 3mm)
        tangent(roller.roll, wide.roll, 5mm, s)
        tangent(roller.roll, post)
        tangent(post, roller.roll, 7mm, 5mm)
        tangent(roller.roll, posts["a"].roll)
        tangent(wide.roll, base.top_plane, wide.r)
        tangent(roller.roll, base.top_plane, roller.r)
        tangent(roller.roll, base.top_plane, -6mm)
    }
}
"#;

fn arguments_realized() -> RealizedDatums {
    let roll = |sub| (sub, "roll", roller_axis(), Some(cylinder(ROLLER_R)), None);
    let r = |sub| (sub, "r", Value::length(ROLLER_R), None, None);
    realized(vec![
        roll("roller"),
        roll("wide"),
        r("roller"),
        r("wide"),
        ("base", "top_plane", top_plane(), Some(plane()), None),
    ])
}

/// A tangent argument the solve can read neither as a sub's datum nor as a
/// literal misses naming that argument, in both forms: the instance is never
/// built an operand short.
#[test]
fn an_argument_the_solve_cannot_read_misses_naming_it() {
    let scope = relate_scope(ARGUMENTS, "Rig");
    let realized = arguments_realized();
    for (member, index) in [(0, 2), (1, 2), (2, 3), (3, 1), (4, 0), (5, 1)] {
        assert_eq!(
            relation_instance(&scope.relations[member], &scope, &realized).err(),
            Some(RelationMiss::UnreadableTangentArg { index }),
            "member {member}"
        );
    }
}

/// An explicit radius read off a sub's own param is the structure's default
/// one: refused on a sub that overrides a param, built on one that does not.
#[test]
fn an_explicit_radius_off_an_overridden_sub_misses_and_off_a_default_one_does_not() {
    let scope = relate_scope(ARGUMENTS, "Rig");
    let realized = arguments_realized();
    assert_eq!(
        relation_instance(&scope.relations[6], &scope, &realized).err(),
        Some(RelationMiss::OverriddenSubRadius {
            operand: ("wide".to_string(), "r".to_string()),
        })
    );
    assert_eq!(build(&scope, 7, &realized).metrics(), [ROLLER_R]);
}

/// A signed radius compiles to a negation, and is read as a literal.
#[test]
fn a_negated_literal_radius_is_read_with_its_sign() {
    let scope = relate_scope(ARGUMENTS, "Rig");
    assert_eq!(
        operands(&build(&scope, 8, &arguments_realized()))[2..],
        [radius(-0.006)]
    );
}

/// The refusal names the argument by its 1-based position, and its remedy
/// follows from what that argument is: a datum or a radius.
#[test]
fn an_unreadable_argument_renders_its_position_and_remedy() {
    for (index, needles) in [
        (1, ["member 1", "argument 2", "`<sub>.<member>`"]),
        (3, ["member 1", "argument 4", "literal length"]),
    ] {
        let diagnostic =
            unconsumable_relation_diagnostic(0, RelationMiss::UnreadableTangentArg { index });
        assert_eq!(diagnostic.severity, Severity::Error, "{diagnostic:?}");
        assert_eq!(
            diagnostic.code,
            Some(DiagnosticCode::RelateExpectsRelation),
            "{diagnostic:?}"
        );
        for needle in needles {
            assert!(
                diagnostic.message.contains(needle),
                "names {needle:?}: {}",
                diagnostic.message
            );
        }
    }
}
