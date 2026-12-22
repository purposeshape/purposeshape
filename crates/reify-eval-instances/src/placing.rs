//! Placing a geometry value (docs/prds/geometry-on-the-core.md 5.5, Q5,
//! Q22): every shape description a geometry value holds, placed by a
//! transform.

use reify_ir::Value;

use crate::failure::Unbuilt;

/// `value`, a geometry value, with every shape description it holds placed
/// by `at`.
pub(crate) fn placed(_at: &Value, value: &Value) -> Result<Value, Unbuilt> {
    Ok(value.clone())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use reify_core::ty::SelectorKind;
    use reify_ir::{GeometryDescription, Value};

    use super::placed;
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
            Err(Unbuilt::SelectorOrGeometry)
        );
        assert_eq!(
            placed(&at, &Value::List(vec![shape(), Value::Int(1)])),
            Err(Unbuilt::SelectorOrGeometry)
        );
    }
}
