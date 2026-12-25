//! The inverse of a rigid transform (docs/prds/geometry-on-the-core.md
//! 5.5, Q22): a body handed down to a sub written with `at` is re-expressed
//! in the sub's frame, placed by the inverse of the sub's placement, so it
//! stays put.
//!
//! The maths is the evaluator's own: the quaternion helpers its
//! `Transform * Transform` composes with, so there is one copy of it.

use reify_core::vecmath::{quat_conj, quat_rotate};
use reify_ir::{Value, quaternion_is_finite};

use crate::{make_components_3, vec3_components};

/// The inverse of the rigid transform `at`, `(R, t)`: `(R⁻¹, -R⁻¹t)`, so
/// that composed with `at` by `Transform * Transform`, on either side, it
/// is the identity. The rotation is normalised first, as composition
/// normalises it, and every zero is positive, so the inverse of a pure
/// translation is the opposite translation exactly, bit for bit.
///
/// `None` for what is no transform, and for a transform whose rotation is
/// no orientation, is not finite or has no length, or whose translation is
/// no vector of three finite components of one dimension.
pub fn inverse_transform(at: &Value) -> Option<Value> {
    let Value::Transform {
        rotation,
        translation,
    } = at
    else {
        return None;
    };
    let Value::Orientation { w, x, y, z } = rotation.as_ref() else {
        return None;
    };
    let Value::Vector(components) = translation.as_ref() else {
        return None;
    };
    if !quaternion_is_finite(*w, *x, *y, *z) {
        return None;
    }
    let norm = (w * w + x * x + y * y + z * z).sqrt();
    if norm < f64::EPSILON {
        return None;
    }
    let (tx, ty, tz, dimension) = vec3_components(components)?;
    let inverse = quat_conj([w / norm, x / norm, y / norm, z / norm]);
    let [rx, ry, rz] = quat_rotate(inverse, [tx, ty, tz]);
    let [w, x, y, z] = inverse.map(positive_zero);
    Some(Value::Transform {
        rotation: Box::new(Value::Orientation { w, x, y, z }),
        translation: Box::new(Value::Vector(make_components_3(
            positive_zero(-rx),
            positive_zero(-ry),
            positive_zero(-rz),
            dimension,
        ))),
    })
}

/// `component`, a zero made positive (`-0.0 + 0.0` is `+0.0`); any other
/// number is unchanged.
fn positive_zero(component: f64) -> f64 {
    component + 0.0
}

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_ir::Value;

    use super::inverse_transform;
    use crate::eval_mul;

    fn length(metres: f64) -> Value {
        Value::Scalar {
            si_value: metres,
            dimension: DimensionVector::LENGTH,
        }
    }

    /// The transform of the quaternion `[w, x, y, z]` and the translation
    /// `(x, y, z)` metres.
    fn transform(rotation: [f64; 4], translation: [f64; 3]) -> Value {
        let [w, x, y, z] = rotation;
        Value::Transform {
            rotation: Box::new(Value::Orientation { w, x, y, z }),
            translation: Box::new(Value::Vector(translation.map(length).to_vec())),
        }
    }

    /// The quaternion and translation of `value`, a transform.
    fn parts(value: &Value) -> ([f64; 4], [f64; 3]) {
        let Value::Transform {
            rotation,
            translation,
        } = value
        else {
            panic!("a transform, not {value:?}");
        };
        let Value::Orientation { w, x, y, z } = rotation.as_ref() else {
            panic!("a transform's rotation is an orientation, not {rotation:?}");
        };
        let Value::Vector(components) = translation.as_ref() else {
            panic!("a transform's translation is a vector, not {translation:?}");
        };
        let metres: Vec<f64> = components
            .iter()
            .map(|component| component.as_f64().expect("a length"))
            .collect();
        ([*w, *x, *y, *z], [metres[0], metres[1], metres[2]])
    }

    /// Whether `value` is the identity transform, to rounding: no rotation
    /// (either sign of the quaternion) and no translation.
    fn is_identity(value: &Value) -> bool {
        let ([w, x, y, z], translation) = parts(value);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        close(w.abs(), 1.0)
            && [x, y, z].into_iter().all(|c| close(c, 0.0))
            && translation.into_iter().all(|c| close(c, 0.0))
    }

    /// A rigid transform: a third of a turn about (1, 1, 1), then a move by
    /// (10, -20, 30) mm.
    fn rigid() -> Value {
        let half = std::f64::consts::PI / 3.0;
        let axis = 1.0 / 3.0_f64.sqrt();
        let (sin, cos) = half.sin_cos();
        transform(
            [cos, sin * axis, sin * axis, sin * axis],
            [0.010, -0.020, 0.030],
        )
    }

    /// The inverse composed with the transform, by the evaluator's own
    /// `Transform * Transform`, on either side, is the identity.
    #[test]
    fn the_inverse_of_a_rigid_transform_composed_with_it_is_the_identity() {
        let at = rigid();
        let inverse = inverse_transform(&at).expect("a rigid transform has an inverse");
        let after = eval_mul(&inverse, &at);
        assert!(
            is_identity(&after),
            "inverse * at is the identity: {after:?}"
        );
        let before = eval_mul(&at, &inverse);
        assert!(
            is_identity(&before),
            "at * inverse is the identity: {before:?}"
        );
    }

    /// The inverse of a pure translation is the opposite translation,
    /// exactly: equal bit for bit, no negative zero, so it prints as the
    /// transform written with the opposite move.
    #[test]
    fn the_inverse_of_a_pure_translation_is_the_opposite_translation_exactly() {
        let identity = [1.0, 0.0, 0.0, 0.0];
        let inverse = inverse_transform(&transform(identity, [0.030, 0.0, 0.0]));
        let opposite = transform(identity, [-0.030, 0.0, 0.0]);
        assert_eq!(inverse, Some(opposite.clone()));
        assert_eq!(
            inverse.map(|inverse| inverse.to_string()),
            Some(opposite.to_string())
        );
    }

    /// What is no transform has no inverse here.
    #[test]
    fn what_is_no_transform_has_no_inverse() {
        assert_eq!(inverse_transform(&length(1.0)), None);
        assert_eq!(inverse_transform(&Value::Undef), None);
    }
}
