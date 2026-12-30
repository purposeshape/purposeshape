//! Placing a geometry value (docs/prds/geometry-on-the-core.md 5.5, Q5,
//! Q22): every shape description a geometry value holds, placed by a
//! transform. The one mechanism by which both a read through a placed sub
//! ([`crate::placed_read`]) and a body handed down to one
//! ([`crate::handed_down`]) are placed: a geometry value under a placement
//! is either placed throughout or refused, and nothing in it passes
//! through as it is.

use reify_ir::{GeometryDescription, Value};

use crate::failure::Unbuilt;

/// `value`, a geometry value, with every shape description it holds placed
/// by `at`: a shape becomes its placed node under `at`; a list, a set, the
/// values of a keyed value and a present option are placed element by
/// element; an absent option and `undef` are as they are. A selector, which
/// only leaf θ (#12302) places, is refused (`Unbuilt::SelectorOrGeometry`),
/// and so is any other value that is no shape
/// (`Unbuilt::NotAShapeUnderPlacement`).
///
/// # Panics
///
/// If `at` is no transform, which a sub's placement cell always answers.
pub(crate) fn placed(at: &Value, value: &Value) -> Result<Value, Unbuilt> {
    match value {
        Value::Geometry(description) if description.selector_kind().is_none() => {
            Ok(Value::Geometry(
                GeometryDescription::placed(at.clone(), description.clone()).unwrap_or_else(
                    |refused| panic!("a sub's placement places a shape: {refused}"),
                ),
            ))
        }
        Value::List(elements) => elements
            .iter()
            .map(|element| placed(at, element))
            .collect::<Result<_, _>>()
            .map(Value::List),
        Value::Set(elements) => elements
            .iter()
            .map(|element| placed(at, element))
            .collect::<Result<_, _>>()
            .map(Value::Set),
        Value::Map(entries) => entries
            .iter()
            .map(|(key, entry)| Ok((key.clone(), placed(at, entry)?)))
            .collect::<Result<_, _>>()
            .map(Value::Map),
        Value::Option(Some(inner)) => {
            placed(at, inner).map(|inner| Value::Option(Some(Box::new(inner))))
        }
        Value::Option(None) | Value::Undef => Ok(value.clone()),
        Value::Geometry(_) | Value::Selector(_) => Err(Unbuilt::SelectorOrGeometry),
        _ => Err(Unbuilt::NotAShapeUnderPlacement),
    }
}

/// Whether `value` is a shape or a selector, or a list, set, keyed value or
/// option that holds one at any depth: what a placement bears on.
pub(crate) fn holds_geometry(value: &Value) -> bool {
    match value {
        Value::Geometry(_) | Value::Selector(_) => true,
        Value::List(elements) => elements.iter().any(holds_geometry),
        Value::Set(elements) => elements.iter().any(holds_geometry),
        Value::Map(entries) => entries.values().any(holds_geometry),
        Value::Option(Some(inner)) => holds_geometry(inner),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use reify_core::ty::SelectorKind;
    use reify_ir::{GeometryDescription, Value};

    use super::{holds_geometry, placed};
    use crate::failure::Unbuilt;

    fn transform(x: f64) -> Value {
        Value::Transform {
            rotation: Box::new(Value::Real(0.0)),
            translation: Box::new(Value::Real(x)),
        }
    }

    fn cube() -> GeometryDescription {
        let side = Value::Real(1.0);
        GeometryDescription::operation("box", vec![side.clone(), side.clone(), side])
            .expect("`box` of three numbers is a description")
    }

    fn shape() -> Value {
        Value::Geometry(cube())
    }

    /// The shape `cube()` placed by `at`.
    fn placed_shape(at: &Value) -> Value {
        Value::Geometry(
            GeometryDescription::placed(at.clone(), cube()).expect("a transform places a shape"),
        )
    }

    fn selector() -> Value {
        Value::Geometry(
            GeometryDescription::selector_leaf(
                SelectorKind::Face,
                "face",
                vec![shape(), Value::String("root".to_string())],
            )
            .expect("a selector leaf over a shape is a description"),
        )
    }

    #[test]
    fn a_bare_shape_is_placed() {
        let at = transform(1.0);
        assert_eq!(placed(&at, &shape()), Ok(placed_shape(&at)));
    }

    #[test]
    fn a_list_places_each_shape_and_keeps_undef() {
        let at = transform(1.0);
        assert_eq!(
            placed(&at, &Value::List(vec![shape(), Value::Undef])),
            Ok(Value::List(vec![placed_shape(&at), Value::Undef]))
        );
    }

    #[test]
    fn a_nested_list_places_its_inner_shapes() {
        let at = transform(1.0);
        assert_eq!(
            placed(&at, &Value::List(vec![Value::List(vec![shape()])])),
            Ok(Value::List(vec![Value::List(vec![placed_shape(&at)])]))
        );
    }

    #[test]
    fn a_set_places_each_shape() {
        let at = transform(1.0);
        assert_eq!(
            placed(&at, &Value::Set(BTreeSet::from([shape()]))),
            Ok(Value::Set(BTreeSet::from([placed_shape(&at)])))
        );
    }

    #[test]
    fn a_keyed_value_places_its_values_and_keeps_its_keys() {
        let at = transform(1.0);
        let key = Value::String("k".to_string());
        assert_eq!(
            placed(&at, &Value::Map(BTreeMap::from([(key.clone(), shape())]))),
            Ok(Value::Map(BTreeMap::from([(key, placed_shape(&at))])))
        );
    }

    #[test]
    fn some_shape_is_placed_and_none_is_unchanged() {
        let at = transform(1.0);
        assert_eq!(
            placed(&at, &Value::Option(Some(Box::new(shape())))),
            Ok(Value::Option(Some(Box::new(placed_shape(&at)))))
        );
        assert_eq!(placed(&at, &Value::Option(None)), Ok(Value::Option(None)));
    }

    #[test]
    fn undef_is_unchanged() {
        assert_eq!(placed(&transform(1.0), &Value::Undef), Ok(Value::Undef));
    }

    #[test]
    fn a_selector_is_refused_alone_and_in_a_list() {
        let at = transform(1.0);
        assert_eq!(placed(&at, &selector()), Err(Unbuilt::SelectorOrGeometry));
        assert_eq!(
            placed(&at, &Value::List(vec![shape(), selector()])),
            Err(Unbuilt::SelectorOrGeometry)
        );
    }

    /// Nothing in a geometry value under a placement passes through
    /// unplaced: a value that is no shape is refused.
    #[test]
    fn any_other_value_is_refused() {
        let at = transform(1.0);
        assert_eq!(
            placed(&at, &Value::Int(1)),
            Err(Unbuilt::NotAShapeUnderPlacement)
        );
        assert_eq!(
            placed(&at, &Value::List(vec![shape(), Value::Int(1)])),
            Err(Unbuilt::NotAShapeUnderPlacement)
        );
    }

    #[test]
    fn a_value_holds_geometry_where_a_shape_or_a_selector_is_in_it_at_any_depth() {
        let keyed = |value: Value| Value::Map(BTreeMap::from([(Value::Int(1), value)]));
        let some = |value: Value| Value::Option(Some(Box::new(value)));
        for held in [shape(), selector()] {
            for value in [
                held.clone(),
                Value::List(vec![Value::Undef, held.clone()]),
                Value::Set(BTreeSet::from([held.clone()])),
                keyed(held.clone()),
                some(held.clone()),
                Value::List(vec![keyed(some(held))]),
            ] {
                assert!(holds_geometry(&value), "{value:?}");
            }
        }
        for value in [
            Value::Real(1.0),
            Value::Undef,
            Value::Option(None),
            Value::List(Vec::new()),
            Value::List(vec![Value::Real(1.0), Value::Undef]),
        ] {
            assert!(!holds_geometry(&value), "{value:?}");
        }
    }
}
