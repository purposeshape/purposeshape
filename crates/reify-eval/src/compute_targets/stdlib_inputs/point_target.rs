//! The reads shared by every coordinate-addressed kind
//! (coordinate-target-fea C2/C9): its placement, `at` and `radius`, decoded
//! to a [`PointTarget`], and a kind's own vector field. A field that cannot
//! be read is labelled by the kind, the item's list index and the field
//! ([`DecodeFailure::PointTargetFieldInvalid`]).

use reify_core::SourceSpan;
use reify_ir::StructureInstanceData;

use super::{
    DecodeFailure, InputDecodeError, PlacementFault, read_point3, read_vec3, required_field,
    required_value,
};
use crate::arg_acceptance::{ArgSpec, length_spec};
use crate::compute_targets::node_patch::PointTarget;

/// The placement field naming the point a coordinate kind acts at.
const AT: &str = "at";
/// The placement field naming the patch radius around `at`.
const RADIUS: &str = "radius";

/// The placement of the coordinate kind `kind`, the item `index` (0-based)
/// of its list: `at` a finite `Point3<Length>`, `radius` a finite,
/// non-negative `Length`. The stdlib declares no radius constraint (a
/// template constraint checks only the template default), so the refusal of
/// a negative radius lives here.
///
/// A missing, wrong-arity or non-finite field is a
/// `PointTargetFieldInvalid` at `index`, labelled at the item's
/// construction site; a wrong dimension stays `Rejected` and an `Undef`
/// stays `Unresolved` ([`into_point_target_field_invalid`]).
pub(crate) fn decode_point_target(
    data: &StructureInstanceData,
    kind: &'static str,
    index: usize,
) -> Result<PointTarget, InputDecodeError> {
    let span = data.source_span();
    placement(data, kind)
        .map(|(at, radius)| PointTarget { at, radius, span })
        .map_err(|err| into_point_target_field_invalid(err, index, span))
}

/// The vector field `field` of the coordinate kind `kind`, the item `index`
/// (0-based) of its list: three finite components, each read through `spec`.
/// Its faults are labelled as [`decode_point_target`]'s are.
pub(crate) fn decode_point_vector(
    data: &StructureInstanceData,
    kind: &'static str,
    index: usize,
    field: &'static str,
    spec: &ArgSpec,
) -> Result<[f64; 3], InputDecodeError> {
    required_value(data, kind, field)
        .and_then(|value| read_vec3(value, kind, Some(field), spec))
        .and_then(|vector| match vector.iter().find(|c| !c.is_finite()) {
            None => Ok(vector),
            Some(component) => Err(InputDecodeError::wrong_shape(
                kind,
                Some(field),
                "a finite number",
                component.to_string(),
            )),
        })
        .map_err(|err| into_point_target_field_invalid(err, index, data.source_span()))
}

/// `at` and `radius`, each failure at `<kind>.<field>`.
fn placement(
    data: &StructureInstanceData,
    kind: &'static str,
) -> Result<([f64; 3], f64), InputDecodeError> {
    let at = read_point3(
        required_value(data, kind, AT)?,
        kind,
        Some(AT),
        &length_spec(),
    )?;
    let radius = required_field(data, kind, RADIUS, &length_spec())?;
    if !(radius.is_finite() && radius >= 0.0) {
        return Err(InputDecodeError::wrong_shape(
            kind,
            Some(RADIUS),
            "a non-negative finite Length",
            radius.to_string(),
        ));
    }
    Ok((at, radius))
}

/// `err`, raised reading a field of the item `index` (0-based) of a
/// coordinate kind's list, built at `span`: a `Missing` or `WrongShape`
/// field becomes [`DecodeFailure::PointTargetFieldInvalid`]. Every other
/// failure is returned unchanged: `Unresolved` stays quiet, and a refused
/// dimension stays `Rejected` (`DimensionedArgRejected`).
fn into_point_target_field_invalid(
    err: InputDecodeError,
    index: usize,
    span: Option<SourceSpan>,
) -> InputDecodeError {
    let fault = match err.failure {
        DecodeFailure::Missing => PlacementFault::Missing,
        DecodeFailure::WrongShape { expected, got } => PlacementFault::WrongShape { expected, got },
        _ => return err,
    };
    InputDecodeError::new(
        err.input,
        err.field,
        DecodeFailure::PointTargetFieldInvalid { index, span, fault },
    )
}

#[cfg(test)]
mod tests {
    use reify_core::{DimensionVector, SourceSpan};
    use reify_ir::Value;

    use super::*;
    use crate::compute_targets::stdlib_inputs::test_support::{
        point_support, with_field, without_field,
    };
    use crate::compute_targets::{length, point3_length, scalar, structure};

    /// The construction-site span every spanned fixture carries.
    fn item_span() -> SourceSpan {
        SourceSpan::new(57, 101)
    }

    /// The placement read of `item` as the coordinate kind `kind`, the item
    /// `index` of its list, `item` given [`item_span`].
    fn decode_as(
        item: Value,
        kind: &'static str,
        index: usize,
    ) -> Result<PointTarget, InputDecodeError> {
        let Value::StructureInstance(data) = item else {
            unreachable!("the placement fixtures are StructureInstances")
        };
        decode_point_target(&data.with_source_span(Some(item_span())), kind, index)
    }

    /// The placement error of the `PointSupport` fixture `item` at index 1.
    fn error(item: Value) -> InputDecodeError {
        decode_as(item.clone(), "PointSupport", 1).expect_err(&format!("{item:?} must be refused"))
    }

    /// `PointSupport #1: <field>` refused with `fault`, at [`item_span`].
    fn field_invalid(field: &'static str, fault: PlacementFault) -> InputDecodeError {
        InputDecodeError::new(
            "PointSupport",
            Some(field),
            DecodeFailure::PointTargetFieldInvalid {
                index: 1,
                span: Some(item_span()),
                fault,
            },
        )
    }

    fn wrong_shape(expected: &'static str, got: impl Into<String>) -> PlacementFault {
        PlacementFault::WrongShape {
            expected,
            got: got.into(),
        }
    }

    #[test]
    fn a_placement_decodes_in_si_with_its_construction_site_span() {
        assert_eq!(
            decode_as(point_support([0.2, 0.02, 0.01], 0.0), "PointSupport", 0),
            Ok(PointTarget {
                at: [0.2, 0.02, 0.01],
                radius: 0.0,
                span: Some(item_span()),
            })
        );
    }

    /// The label is the caller's kind, never a hard-coded `PointSupport`:
    /// another coordinate kind's field error names that kind and the index
    /// it was given.
    #[test]
    fn a_field_error_names_the_kind_and_index_it_was_given() {
        let point_force = structure(
            "PointForce",
            vec![("at", point3_length([0.0; 3])), ("radius", length(-1.0))],
        );
        let err = decode_as(point_force, "PointForce", 3).expect_err("a negative radius");
        assert_eq!(
            err,
            InputDecodeError::new(
                "PointForce",
                Some("radius"),
                DecodeFailure::PointTargetFieldInvalid {
                    index: 3,
                    span: Some(item_span()),
                    fault: wrong_shape("a non-negative finite Length", "-1"),
                },
            )
        );
        assert_eq!(
            err.to_string(),
            "PointForce #3: radius: expected a non-negative finite Length, got -1"
        );
    }

    #[test]
    fn a_missing_at_or_radius_is_a_field_error() {
        for field in ["at", "radius"] {
            assert_eq!(
                error(without_field(point_support([0.0; 3], 0.0), field)),
                field_invalid(field, PlacementFault::Missing),
                "{field}"
            );
        }
    }

    #[test]
    fn an_at_that_is_not_a_three_component_point_is_a_field_error() {
        let as_vector = Value::Vector(vec![length(0.0), length(0.0), length(0.0)]);
        assert_eq!(
            error(with_field(
                point_support([0.0; 3], 0.0),
                "at",
                as_vector.clone()
            )),
            field_invalid("at", wrong_shape("Point3", format!("{as_vector:?}")))
        );
        let two_components = Value::Point(vec![length(0.0), length(0.0)]);
        assert_eq!(
            error(with_field(
                point_support([0.0; 3], 0.0),
                "at",
                two_components
            )),
            field_invalid("at", wrong_shape("Point3", "2 components"))
        );
    }

    #[test]
    fn a_non_finite_at_component_is_a_field_error() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                error(point_support([0.0, bad, 0.0], 0.0)),
                field_invalid("at", wrong_shape("a finite number", bad.to_string())),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_negative_or_non_finite_radius_is_a_field_error() {
        for bad in [-0.001, f64::NAN, f64::INFINITY] {
            assert_eq!(
                error(point_support([0.0; 3], bad)),
                field_invalid(
                    "radius",
                    wrong_shape("a non-negative finite Length", bad.to_string())
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn an_undef_at_stays_unresolved() {
        assert_eq!(
            error(with_field(point_support([0.0; 3], 0.0), "at", Value::Undef)),
            InputDecodeError::new("PointSupport", Some("at"), DecodeFailure::Unresolved)
        );
    }

    /// `err` is `Rejected` at `PointSupport.<field>`, its rejection naming
    /// that path: a wrong dimension is not a field error.
    fn assert_rejected_at(err: InputDecodeError, field: &'static str) {
        match &err {
            InputDecodeError {
                input: "PointSupport",
                field: Some(got_field),
                failure: DecodeFailure::Rejected(rejection),
            } if *got_field == field => {
                assert_eq!(rejection.path, format!("PointSupport.{field}"), "{err:?}")
            }
            other => panic!("expected Rejected at PointSupport.{field}, got {other:?}"),
        }
    }

    #[test]
    fn a_dimensionless_at_component_stays_rejected() {
        let at = Value::Point(vec![length(0.0), Value::Real(0.0), length(0.0)]);
        assert_rejected_at(
            error(with_field(point_support([0.0; 3], 0.0), "at", at)),
            "at",
        );
    }

    #[test]
    fn a_dimensionless_radius_stays_rejected() {
        for radius in [
            scalar(0.001, DimensionVector::DIMENSIONLESS),
            Value::Real(0.001),
        ] {
            assert_rejected_at(
                error(with_field(point_support([0.0; 3], 0.0), "radius", radius)),
                "radius",
            );
        }
    }

    // ── into_point_target_field_invalid: what it wraps and what it passes ──

    #[test]
    fn only_a_missing_or_wrong_shape_field_is_wrapped() {
        let span = Some(item_span());
        let missing = InputDecodeError::missing("PointSupport", "radius");
        assert_eq!(
            into_point_target_field_invalid(missing, 2, span),
            InputDecodeError::new(
                "PointSupport",
                Some("radius"),
                DecodeFailure::PointTargetFieldInvalid {
                    index: 2,
                    span,
                    fault: PlacementFault::Missing,
                },
            )
        );
        let wrong = InputDecodeError::wrong_shape("PointSupport", Some("at"), "Point3", "x".into());
        assert_eq!(
            into_point_target_field_invalid(wrong, 2, span),
            InputDecodeError::new(
                "PointSupport",
                Some("at"),
                DecodeFailure::PointTargetFieldInvalid {
                    index: 2,
                    span,
                    fault: wrong_shape("Point3", "x"),
                },
            )
        );
    }

    #[test]
    fn an_unresolved_or_rejected_field_passes_through_unchanged() {
        let unresolved =
            InputDecodeError::new("PointSupport", Some("at"), DecodeFailure::Unresolved);
        let rejected = placement_error(with_field(
            point_support([0.0; 3], 0.0),
            "radius",
            Value::Real(0.001),
        ));
        assert!(
            matches!(rejected.failure, DecodeFailure::Rejected(_)),
            "{rejected:?}"
        );
        for err in [unresolved, rejected] {
            assert_eq!(
                into_point_target_field_invalid(err.clone(), 2, Some(item_span())),
                err
            );
        }
    }

    /// The unwrapped placement error of the `PointSupport` fixture `item`.
    fn placement_error(item: Value) -> InputDecodeError {
        let Value::StructureInstance(data) = item else {
            unreachable!("the placement fixtures are StructureInstances")
        };
        placement(&data, "PointSupport").expect_err("the fixture must be refused")
    }
}
