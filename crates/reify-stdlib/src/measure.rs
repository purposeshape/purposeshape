//! The kernel-free forms of the measurement builtins `angle` and `distance`.

use reify_core::{DimensionVector, Type};
use reify_ir::{UnitVec3, Value};

/// Evaluate `angle(Direction, Direction)` or `distance(Point, Point)`.
///
/// `angle` is claimed only for exactly two `Value::Direction`s. `distance` is
/// claimed only for exactly two `Value::Point`s, and answers `Value::Undef`
/// (a refusal of plain data) unless both are 3-D LENGTH points. Every other
/// call returns `None`: the arity-3 relation forms, and the geometry arities
/// of `distance`, which the build path resolves against a kernel.
pub(crate) fn eval_measure(name: &str, args: &[Value]) -> Option<Value> {
    match (name, args) {
        ("angle", [Value::Direction(a), Value::Direction(b)]) => {
            Some(Value::angle(angle_between(*a, *b)))
        }
        ("distance", [a @ Value::Point(_), b @ Value::Point(_)]) => {
            Some(match (length_point3(a), length_point3(b)) {
                (Some(pa), Some(pb)) => Value::length(euclidean_distance(pa, pb)),
                _ => Value::Undef,
            })
        }
        _ => None,
    }
}

/// A `Value::Point` of three finite LENGTH components, in SI metres.
fn length_point3(v: &Value) -> Option<[f64; 3]> {
    match crate::geometry::decompose_point3(v)? {
        (p, dim) if dim == DimensionVector::LENGTH => Some(p),
        _ => None,
    }
}

/// `true` iff `ty` is `Point3<Length>`, the static type of the operands
/// `distance` evaluates kernel-free (the values [`length_point3`] accepts).
/// reify-eval's geometry-consumer classifier reads it, so the kernel-free
/// `distance` form is defined here once.
pub fn is_length_point3_type(ty: &Type) -> bool {
    matches!(ty, Type::Point { n: 3, quantity } if **quantity == Type::length())
}

/// The angle in radians, in `[0, π]`, between two unit directions: the cosine
/// is their dot product, clamped against rounding past ±1.
pub fn angle_between(a: UnitVec3, b: UnitVec3) -> f64 {
    let [ax, ay, az] = a.components();
    let [bx, by, bz] = b.components();
    (ax * bx + ay * by + az * bz).clamp(-1.0, 1.0).acos()
}

/// The Euclidean distance between two 3-D points given in the same unit.
pub fn euclidean_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use reify_ir::{UnitVec3, Value};

    use crate::{eval_builtin, try_eval_builtin};

    fn direction(v: [f64; 3]) -> Value {
        Value::Direction(UnitVec3::from_vector(v).unwrap())
    }

    fn length_point(x: f64, y: f64, z: f64) -> Value {
        Value::Point(vec![Value::length(x), Value::length(y), Value::length(z)])
    }

    #[test]
    fn angle_of_perpendicular_directions_is_a_right_angle() {
        assert_eq!(
            eval_builtin(
                "angle",
                &[direction([1.0, 0.0, 0.0]), direction([0.0, 1.0, 0.0])]
            ),
            Value::angle(FRAC_PI_2)
        );
    }

    #[test]
    fn angle_of_a_direction_with_itself_is_zero() {
        let x = direction([1.0, 0.0, 0.0]);
        assert_eq!(eval_builtin("angle", &[x.clone(), x]), Value::angle(0.0));
    }

    #[test]
    fn angle_of_opposite_directions_is_pi() {
        let x = UnitVec3::from_vector([1.0, 0.0, 0.0]).unwrap();
        assert_eq!(
            eval_builtin(
                "angle",
                &[Value::Direction(x), Value::Direction(x.negated())]
            ),
            Value::angle(PI)
        );
    }

    /// `dir(1, 1, 1)` normalises to components whose self-dot rounds to
    /// `1.0000000000000002` (and to `-1.0000000000000002` against its
    /// negation), where an unclamped `acos` is NaN.
    #[test]
    fn angle_clamps_a_dot_product_rounded_past_one() {
        let d = UnitVec3::from_vector([1.0, 1.0, 1.0]).unwrap();
        assert_eq!(
            eval_builtin("angle", &[Value::Direction(d), Value::Direction(d)]),
            Value::angle(0.0)
        );
        assert_eq!(
            eval_builtin(
                "angle",
                &[Value::Direction(d), Value::Direction(d.negated())]
            ),
            Value::angle(PI)
        );
    }

    #[test]
    fn distance_of_length_points_is_euclidean() {
        assert_eq!(
            eval_builtin(
                "distance",
                &[length_point(0.0, 0.0, 0.0), length_point(3.0, 4.0, 0.0)]
            ),
            Value::length(5.0)
        );
    }

    #[test]
    fn distance_of_dimensionless_points_is_refused() {
        let p = Value::Point(vec![Value::Real(0.0), Value::Real(0.0), Value::Real(0.0)]);
        let q = Value::Point(vec![Value::Real(3.0), Value::Real(4.0), Value::Real(0.0)]);
        assert_eq!(try_eval_builtin("distance", &[p, q]), Some(Value::Undef));
    }

    #[test]
    fn distance_of_a_two_component_point_is_refused() {
        let planar = Value::Point(vec![Value::length(3.0), Value::length(4.0)]);
        assert_eq!(
            try_eval_builtin("distance", &[length_point(0.0, 0.0, 0.0), planar]),
            Some(Value::Undef)
        );
    }

    #[test]
    fn arity_three_relation_forms_are_declined() {
        let x = direction([1.0, 0.0, 0.0]);
        let y = direction([0.0, 1.0, 0.0]);
        assert_eq!(
            try_eval_builtin("angle", &[x, y, Value::angle(FRAC_PI_2)]),
            None
        );
        assert_eq!(
            try_eval_builtin(
                "distance",
                &[
                    length_point(0.0, 0.0, 0.0),
                    length_point(3.0, 4.0, 0.0),
                    Value::length(5.0)
                ]
            ),
            None
        );
    }

    #[test]
    fn angle_of_vectors_is_declined() {
        let a = Value::Vector(vec![Value::Real(1.0), Value::Real(0.0), Value::Real(0.0)]);
        let b = Value::Vector(vec![Value::Real(0.0), Value::Real(1.0), Value::Real(0.0)]);
        assert_eq!(try_eval_builtin("angle", &[a, b]), None);
    }

    #[test]
    fn only_point3_of_length_is_the_kernel_free_distance_operand_type() {
        use reify_core::Type;

        use crate::is_length_point3_type;

        assert!(is_length_point3_type(&Type::point3(Type::length())));
        assert!(!is_length_point3_type(&Type::point3(
            Type::dimensionless_scalar()
        )));
        assert!(!is_length_point3_type(&Type::point2(Type::length())));
        assert!(!is_length_point3_type(&Type::vec3(Type::length())));
        assert!(!is_length_point3_type(&Type::Geometry));
    }

    #[test]
    fn distance_with_a_non_point_operand_is_declined() {
        assert_eq!(
            try_eval_builtin("distance", &[Value::Real(1.0), length_point(3.0, 4.0, 0.0)]),
            None
        );
    }
}
