use super::*;
use crate::geometry_id::FeatureId;
use crate::value::test_fixtures::{
    ghr, make_orientation_identity, make_transform, make_vector3_length,
};
use crate::value::{LeafQuery, SelectorValue};
use reify_core::ty::{SelectorKind, Type};

fn mm(x: f64) -> Value {
    Value::length(x / 1000.0)
}

fn shape(builtin: &str, inputs: Vec<Value>) -> GeometryDescription {
    GeometryDescription::operation(builtin, inputs).expect("a well-formed shape description")
}

fn a_box(w: f64, d: f64, h: f64) -> GeometryDescription {
    shape("box", vec![mm(w), mm(d), mm(h)])
}

fn translate(operand: &GeometryDescription, x: f64) -> GeometryDescription {
    shape(
        "translate",
        vec![Value::Geometry(operand.clone()), mm(x), mm(0.0), mm(0.0)],
    )
}

fn shift(x: f64) -> Value {
    make_transform(
        make_orientation_identity(),
        Value::Vector(vec![mm(x), mm(0.0), mm(0.0)]),
    )
}

fn faces_of(operand: &GeometryDescription) -> GeometryDescription {
    GeometryDescription::selector_leaf(
        SelectorKind::Face,
        "faces",
        vec![Value::Geometry(operand.clone())],
    )
    .expect("a Face leaf over a shape")
}

fn edges_of(operand: &GeometryDescription) -> GeometryDescription {
    GeometryDescription::selector_leaf(
        SelectorKind::Edge,
        "edges",
        vec![Value::Geometry(operand.clone())],
    )
    .expect("an Edge leaf over a shape")
}

fn old_selector() -> Value {
    Value::Selector(
        SelectorValue::leaf(
            SelectorKind::Face,
            ghr("B", 0, [0u8; 32], 1),
            LeafQuery::All,
        )
        .expect("Face + All is a well-formed old selector"),
    )
}

fn old_handle() -> Value {
    Value::GeometryHandle {
        realization_ref: reify_core::identity::RealizationNodeId::new("B", 0),
        upstream_values_hash: [0u8; 32],
        kernel_handle: None,
    }
}

// ── 1. Same tree, same content ─────────────────────────────────────────────

#[test]
fn the_same_tree_built_twice_is_one_description() {
    let a = a_box(40.0, 40.0, 5.0);
    let b = a_box(40.0, 40.0, 5.0);
    assert_eq!(a, b);
    assert_eq!(a.content(), b.content());
}

// ── 2. Each argument, and the builtin, changes it ─────────────────────────

#[test]
fn changing_any_one_argument_changes_the_content() {
    let base = a_box(40.0, 40.0, 5.0);
    for other in [
        a_box(41.0, 40.0, 5.0),
        a_box(40.0, 41.0, 5.0),
        a_box(40.0, 40.0, 6.0),
    ] {
        assert_ne!(base, other);
        assert_ne!(base.content(), other.content());
    }
}

#[test]
fn changing_the_builtin_changes_the_content() {
    let a = shape("box", vec![mm(40.0), mm(40.0), mm(5.0)]);
    let b = shape("box_centered", vec![mm(40.0), mm(40.0), mm(5.0)]);
    assert_ne!(a, b);
    assert_ne!(a.content(), b.content());
}

// ── 3. An operand changes it ───────────────────────────────────────────────

#[test]
fn changing_an_operand_changes_the_content() {
    let over_a = translate(&a_box(40.0, 40.0, 5.0), 10.0);
    let over_b = translate(&a_box(40.0, 40.0, 6.0), 10.0);
    assert_ne!(over_a, over_b);
    assert_ne!(over_a.content(), over_b.content());
}

// ── 4. A transform changes it ──────────────────────────────────────────────

#[test]
fn a_placement_changes_the_content() {
    let b = a_box(40.0, 40.0, 5.0);
    let at_10 = GeometryDescription::placed(shift(10.0), b.clone()).expect("placed over a shape");
    let at_20 = GeometryDescription::placed(shift(20.0), b.clone()).expect("placed over a shape");
    assert_ne!(at_10, at_20, "two transforms, two descriptions");
    assert_ne!(at_10.content(), at_20.content());
    assert_ne!(at_10, b, "a placed box is not the box");
    assert_ne!(at_10.content(), b.content());
}

#[test]
fn a_translate_by_another_displacement_differs() {
    let b = a_box(40.0, 40.0, 5.0);
    assert_ne!(translate(&b, 10.0), translate(&b, 20.0));
    assert_ne!(translate(&b, 10.0).content(), translate(&b, 20.0).content());
}

// ── 5. Argument order matters ──────────────────────────────────────────────

#[test]
fn argument_order_is_part_of_the_tree() {
    let abc = a_box(40.0, 30.0, 5.0);
    let bac = a_box(30.0, 40.0, 5.0);
    assert_ne!(abc, bac);
    assert_ne!(abc.content(), bac.content());
}

// ── 6. A CSG union and a selector union are different forms ───────────────

#[test]
fn a_shape_union_is_an_operation_and_a_selector_union_a_composition() {
    let a = a_box(40.0, 40.0, 5.0);
    let b = a_box(10.0, 10.0, 10.0);

    let csg = shape(
        "union",
        vec![Value::Geometry(a.clone()), Value::Geometry(b.clone())],
    );
    match csg.form() {
        DescriptionForm::Operation(call) => {
            assert_eq!(call.builtin(), "union");
            assert_eq!(
                call.inputs(),
                &[Value::Geometry(a.clone()), Value::Geometry(b.clone())][..]
            );
        }
        other => panic!("a CSG union is an Operation, got {other:?}"),
    }
    assert_eq!(csg.selector_kind(), None);

    let (s1, s2) = (faces_of(&a), faces_of(&b));
    let sel = GeometryDescription::selector_composition(
        SelectorCombination::Union,
        vec![s1.clone(), s2.clone()],
    )
    .expect("two Face leaves compose");
    match sel.form() {
        DescriptionForm::Selector {
            kind,
            query:
                SelectorQuery::Composition {
                    combination,
                    operands,
                },
        } => {
            assert_eq!(*kind, SelectorKind::Face);
            assert_eq!(*combination, SelectorCombination::Union);
            assert_eq!(operands, &vec![s1, s2]);
        }
        other => panic!("a selector union is a Selector composition, got {other:?}"),
    }
    assert_eq!(sel.selector_kind(), Some(SelectorKind::Face));
    assert_ne!(csg.content(), sel.content());
}

#[test]
fn the_three_combinations_are_three_descriptions() {
    let (s1, s2) = (
        faces_of(&a_box(1.0, 1.0, 1.0)),
        faces_of(&a_box(2.0, 2.0, 2.0)),
    );
    let of = |c| {
        GeometryDescription::selector_composition(c, vec![s1.clone(), s2.clone()])
            .expect("two Face leaves compose")
            .content()
    };
    let (u, i, d) = (
        of(SelectorCombination::Union),
        of(SelectorCombination::Intersection),
        of(SelectorCombination::Difference),
    );
    assert_ne!(u, i);
    assert_ne!(u, d);
    assert_ne!(i, d);
}

// ── 7. Invariants are refused with an error, never a panic ─────────────────
//
// Each refusal is pinned by its structured error, so the test names which
// invariant fired and which input broke it, never the message's prose.

fn forbidden(builtin: &str, position: usize, kind: &'static str) -> DescriptionError {
    DescriptionError::ForbiddenInput {
        builtin: builtin.into(),
        position,
        kind,
    }
}

#[test]
fn an_undef_input_is_refused() {
    let err = GeometryDescription::operation("box", vec![mm(40.0), Value::Undef, mm(5.0)])
        .expect_err("an Undef input breaks the description");
    assert_eq!(err, forbidden("box", 1, "Undef"));
}

#[test]
fn an_undef_inside_a_list_input_is_refused() {
    let err = GeometryDescription::operation(
        "polygon",
        vec![Value::List(vec![mm(1.0), Value::List(vec![Value::Undef])])],
    )
    .expect_err("a nested Undef breaks the description");
    assert_eq!(err, forbidden("polygon", 0, "Undef"));
}

#[test]
fn old_engine_references_are_refused_as_inputs() {
    for (value, kind) in [
        (old_handle(), "GeometryHandle"),
        (old_selector(), "Selector"),
        (Value::Feature(FeatureId::realization("B", 0)), "Feature"),
    ] {
        let err = GeometryDescription::operation("translate", vec![mm(1.0), value.clone()])
            .expect_err("an old-engine reference breaks the description");
        assert_eq!(err, forbidden("translate", 1, kind));

        let nested = GeometryDescription::operation("union", vec![Value::List(vec![value])])
            .expect_err("a nested old-engine reference breaks the description");
        assert_eq!(nested, forbidden("union", 0, kind));
    }
}

#[test]
fn a_forbidden_input_prints_its_builtin_position_and_kind() {
    let err = forbidden("translate", 1, "GeometryHandle").to_string();
    for part in ["`translate`", "input 1", "GeometryHandle"] {
        assert!(err.contains(part), "names {part}: {err}");
    }
}

#[test]
fn old_engine_references_are_refused_in_a_selector_leaf_and_a_placement() {
    let b = a_box(1.0, 1.0, 1.0);
    let err = GeometryDescription::selector_leaf(
        SelectorKind::Face,
        "face",
        vec![Value::Geometry(b.clone()), old_handle()],
    )
    .expect_err("a leaf over an old handle breaks the description");
    assert_eq!(err, forbidden("face", 1, "GeometryHandle"));

    let bad_at = make_transform(
        make_orientation_identity(),
        Value::Vector(vec![Value::Undef]),
    );
    let err = GeometryDescription::placed(bad_at, b).expect_err("an Undef in `at` is refused");
    assert_eq!(err, forbidden("placed", 0, "Undef"));
}

#[test]
fn a_placement_needs_a_transform() {
    let err = GeometryDescription::placed(make_vector3_length(), a_box(1.0, 1.0, 1.0))
        .expect_err("a Vector is not a placement");
    assert_eq!(
        err,
        DescriptionError::PlacementNotTransform { kind: "Vector" }
    );
}

#[test]
fn a_placement_needs_a_shape_operand() {
    let sel = faces_of(&a_box(1.0, 1.0, 1.0));
    let err = GeometryDescription::placed(shift(1.0), sel).expect_err("a selector is not placed");
    assert_eq!(
        err,
        DescriptionError::PlacedSelector {
            kind: SelectorKind::Face
        }
    );
}

#[test]
fn a_selector_leaf_needs_a_shape_first_input() {
    let leaf_without_shape = |builtin: &str, found: String| DescriptionError::LeafWithoutShape {
        builtin: builtin.into(),
        found,
    };

    let not_a_description =
        GeometryDescription::selector_leaf(SelectorKind::Face, "faces", vec![mm(1.0)])
            .expect_err("a number is not a shape");
    assert_eq!(
        not_a_description,
        leaf_without_shape("faces", "Scalar".into())
    );

    let none = GeometryDescription::selector_leaf(SelectorKind::Face, "faces", vec![])
        .expect_err("a leaf with no inputs selects from nothing");
    assert_eq!(none, leaf_without_shape("faces", "no input".into()));

    let a_selector = faces_of(&a_box(1.0, 1.0, 1.0));
    let over_selector = GeometryDescription::selector_leaf(
        SelectorKind::Edge,
        "edges",
        vec![Value::Geometry(a_selector)],
    )
    .expect_err("a selector is not a shape");
    assert_eq!(
        over_selector,
        leaf_without_shape("edges", SelectorKind::Face.to_string())
    );
}

#[test]
fn a_composition_refuses_mixed_kinds() {
    let b = a_box(1.0, 1.0, 1.0);
    let err = GeometryDescription::selector_composition(
        SelectorCombination::Union,
        vec![faces_of(&b), edges_of(&b)],
    )
    .expect_err("Face and Edge do not compose");
    assert_eq!(
        err,
        DescriptionError::CompositionMixedKinds {
            combination: SelectorCombination::Union,
            first: SelectorKind::Face,
            other: SelectorKind::Edge,
        }
    );
}

#[test]
fn a_composition_refuses_a_shape_operand() {
    let b = a_box(1.0, 1.0, 1.0);
    let err = GeometryDescription::selector_composition(
        SelectorCombination::Intersection,
        vec![faces_of(&b), b.clone()],
    )
    .expect_err("a shape is not a selector operand");
    assert_eq!(
        err,
        DescriptionError::CompositionShapeOperand {
            combination: SelectorCombination::Intersection,
            position: 1,
        }
    );
}

#[test]
fn a_composition_needs_two_operands() {
    let b = a_box(1.0, 1.0, 1.0);
    let arity = |combination, found| DescriptionError::CompositionArity { combination, found };
    for c in [
        SelectorCombination::Union,
        SelectorCombination::Intersection,
        SelectorCombination::Difference,
    ] {
        assert_eq!(
            GeometryDescription::selector_composition(c, vec![]),
            Err(arity(c, 0))
        );
        assert_eq!(
            GeometryDescription::selector_composition(c, vec![faces_of(&b)]),
            Err(arity(c, 1))
        );
    }
    let three = vec![
        faces_of(&b),
        faces_of(&a_box(2.0, 2.0, 2.0)),
        faces_of(&a_box(3.0, 3.0, 3.0)),
    ];
    assert!(
        GeometryDescription::selector_composition(SelectorCombination::Union, three.clone())
            .is_ok()
    );
    assert!(
        GeometryDescription::selector_composition(SelectorCombination::Intersection, three.clone())
            .is_ok()
    );
    assert_eq!(
        GeometryDescription::selector_composition(SelectorCombination::Difference, three),
        Err(arity(SelectorCombination::Difference, 3))
    );
}

// ── 8. The type a description has ──────────────────────────────────────────

#[test]
fn a_shape_is_of_type_geometry() {
    let b = a_box(1.0, 1.0, 1.0);
    let placed = GeometryDescription::placed(shift(1.0), b.clone()).expect("placed over a shape");
    for d in [&b, &placed] {
        assert!(d.is_of_type(&Type::Geometry));
        assert_eq!(d.value_type(), Type::Geometry);
        assert!(!d.is_of_type(&Type::AnySelector));
        assert!(!d.is_of_type(&Type::Selector(SelectorKind::Face)));
    }
}

#[test]
fn a_face_selector_is_of_type_selector_face_and_any_selector_only() {
    let s = faces_of(&a_box(1.0, 1.0, 1.0));
    assert!(s.is_of_type(&Type::Selector(SelectorKind::Face)));
    assert!(s.is_of_type(&Type::AnySelector));
    assert!(!s.is_of_type(&Type::Selector(SelectorKind::Edge)));
    assert!(!s.is_of_type(&Type::Geometry));
    assert_eq!(s.value_type(), Type::Selector(SelectorKind::Face));
}

// ── Printing ───────────────────────────────────────────────────────────────

#[test]
fn a_description_prints_its_tree() {
    let b = a_box(40.0, 40.0, 5.0);
    let text = b.to_string();
    assert!(text.starts_with("box("), "{text}");
    assert_eq!(
        text,
        format!("box({}, {}, {})", mm(40.0), mm(40.0), mm(5.0))
    );

    let t = translate(&b, 10.0);
    assert!(
        t.to_string().starts_with(&format!("translate({text}, ")),
        "{t}"
    );

    let u = GeometryDescription::selector_composition(
        SelectorCombination::Union,
        vec![faces_of(&b), faces_of(&t)],
    )
    .expect("two Face leaves compose");
    assert!(
        u.to_string().starts_with(&format!("union(faces({text}), ")),
        "{u}"
    );
}
