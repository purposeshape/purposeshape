//! The kernel-free forms of the measurement builtins `angle` and `distance`.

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
            eval_builtin("angle", &[direction([1.0, 0.0, 0.0]), direction([0.0, 1.0, 0.0])]),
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
            eval_builtin("angle", &[Value::Direction(x), Value::Direction(x.negated())]),
            Value::angle(PI)
        );
    }

    #[test]
    fn distance_of_length_points_is_euclidean() {
        assert_eq!(
            eval_builtin("distance", &[length_point(0.0, 0.0, 0.0), length_point(3.0, 4.0, 0.0)]),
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
        assert_eq!(try_eval_builtin("angle", &[x, y, Value::angle(FRAC_PI_2)]), None);
        assert_eq!(
            try_eval_builtin(
                "distance",
                &[length_point(0.0, 0.0, 0.0), length_point(3.0, 4.0, 0.0), Value::length(5.0)]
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
    fn distance_with_a_non_point_operand_is_declined() {
        assert_eq!(
            try_eval_builtin("distance", &[Value::Real(1.0), length_point(3.0, 4.0, 0.0)]),
            None
        );
    }
}
