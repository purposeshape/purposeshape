//! The decode of a solver's `supports : List<Support>` input.
//!
//! Undef policy: an unresolved item or list propagates as `Unresolved`,
//! which [`InputDecodeError::into_failed`] turns into the quiet `Failed`
//! (Undef in, Undef out). An unresolved target is a support whose kind is
//! known but whose place is not, so it decodes to [`Target::Unresolved`] and
//! each solver states what that means for its boundary conditions
//! (esc-8683-2): the elastic cantilever treats it as a support it does not
//! realize, modal refuses it with the quiet `Failed`.
//!
//! A `PointSupport` is placed by a typed point, never a `target`
//! (coordinate-target-fea D1), so it decodes to a [`PointTarget`] and borrows
//! neither face support kind.

use reify_ir::{StructureInstanceData, Value};
use reify_solver_elastic::SupportKind;

use super::{
    DecodeFailure, InputDecodeError, Target, decode_target, read_point3, required_field,
    required_value, structure_fields,
};
use crate::arg_acceptance::length_spec;
use crate::compute_targets::node_patch::PointTarget;
use crate::compute_targets::point_support::POINT_SUPPORT;

/// The trait every support conforms to: the path of a support whose kind is
/// not known.
const SUPPORT: &str = "Support";

/// The declared field that places a face support.
const TARGET_FIELD: &str = "target";

/// The stdlib structure that declares each face support kind: the one
/// statement of that fact.
const SUPPORT_KINDS: [(&str, SupportKind); 2] = [
    ("FixedSupport", SupportKind::Fixed),
    ("PinnedSupport", SupportKind::Pinned),
];

/// Every support structure the decoder knows: the face kinds, then
/// [`POINT_SUPPORT`].
const SUPPORT_STRUCTURES: [&str; SUPPORT_KINDS.len() + 1] = {
    let mut names = [POINT_SUPPORT; SUPPORT_KINDS.len() + 1];
    let mut i = 0;
    while i < SUPPORT_KINDS.len() {
        names[i] = SUPPORT_KINDS[i].0;
        i += 1;
    }
    names
};

/// One declared face support: what it constrains and where.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FaceSupportSpec {
    pub kind: SupportKind,
    pub target: Target,
}

impl FaceSupportSpec {
    /// The quiet `Unresolved` failure at this support's `target`, for a
    /// solver that refuses a support whose place is not known yet.
    pub(crate) fn unresolved_target(&self) -> InputDecodeError {
        InputDecodeError::new(
            support_structure_name(self.kind),
            Some(TARGET_FIELD),
            DecodeFailure::Unresolved,
        )
    }
}

/// One declared support, of either placement.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SupportSpec {
    Face(FaceSupportSpec),
    Point(PointTarget),
}

/// A decoded supports list split by placement, each half in list order.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct PartitionedSupports {
    pub faces: Vec<FaceSupportSpec>,
    pub points: Vec<PointTarget>,
}

/// `specs` split into its face and point supports, each in list order.
pub(crate) fn partition_supports(specs: Vec<SupportSpec>) -> PartitionedSupports {
    let mut partitioned = PartitionedSupports::default();
    for spec in specs {
        match spec {
            SupportSpec::Face(face) => partitioned.faces.push(face),
            SupportSpec::Point(point) => partitioned.points.push(point),
        }
    }
    partitioned
}

/// The positional `supports` input, one [`SupportSpec`] per item in order.
pub(crate) fn decode_supports(value: &Value) -> Result<Vec<SupportSpec>, InputDecodeError> {
    match value {
        Value::List(items) => items.iter().map(decode_support).collect(),
        Value::Undef => Err(InputDecodeError::new(
            "supports",
            None,
            DecodeFailure::Unresolved,
        )),
        other => Err(InputDecodeError::wrong_shape(
            "supports",
            None,
            "List",
            format!("{other:?}"),
        )),
    }
}

/// The stdlib structure that declares `kind`.
pub(crate) fn support_structure_name(kind: SupportKind) -> &'static str {
    SUPPORT_KINDS
        .iter()
        .find(|(_, declared)| *declared == kind)
        .map(|(structure, _)| *structure)
        .expect("SUPPORT_KINDS lists every SupportKind")
}

fn decode_support(item: &Value) -> Result<SupportSpec, InputDecodeError> {
    let data = structure_fields(item, SUPPORT)?;
    if data.type_name == POINT_SUPPORT {
        return decode_point_support(data).map(SupportSpec::Point);
    }
    let (structure, kind) = SUPPORT_KINDS
        .iter()
        .find(|(structure, _)| *structure == data.type_name)
        .copied()
        .ok_or_else(|| {
            InputDecodeError::new(
                SUPPORT,
                None,
                DecodeFailure::UnknownVariant {
                    got: data.type_name.clone(),
                    supported: &SUPPORT_STRUCTURES,
                },
            )
        })?;
    Ok(SupportSpec::Face(FaceSupportSpec {
        kind,
        target: decode_target(data, structure, TARGET_FIELD)?,
    }))
}

/// A `PointSupport`: `at` a finite `Point3<Length>`, `radius` a finite,
/// non-negative `Length`. The stdlib declares no radius constraint (a
/// template constraint checks only the template default), so the refusal
/// of a negative radius lives here.
fn decode_point_support(data: &StructureInstanceData) -> Result<PointTarget, InputDecodeError> {
    const AT: &str = "at";
    const RADIUS: &str = "radius";
    let at = read_point3(
        required_value(data, POINT_SUPPORT, AT)?,
        POINT_SUPPORT,
        Some(AT),
        &length_spec(),
    )?;
    let radius = required_field(data, POINT_SUPPORT, RADIUS, &length_spec())?;
    if !(radius.is_finite() && radius >= 0.0) {
        return Err(InputDecodeError::wrong_shape(
            POINT_SUPPORT,
            Some(RADIUS),
            "a non-negative finite Length",
            radius.to_string(),
        ));
    }
    Ok(PointTarget {
        at,
        radius,
        span: data.source_span(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use reify_core::{DiagnosticCode, DimensionVector, SourceSpan};
    use reify_ir::{GeometryHandleId, Value};
    use reify_solver_elastic::SupportKind;

    use super::*;
    use crate::compute_targets::stdlib_inputs::test_support::{
        assert_one_coded_error, fixed_support, named_target, pinned_support, point_support,
        with_field, without_field,
    };
    use crate::compute_targets::stdlib_inputs::{DecodeFailure, InputDecodeError, Target};
    use crate::compute_targets::{length, scalar, structure};

    const TARGET: &str = "solve_elastic_static_trampoline";

    fn decode(items: Vec<Value>) -> Result<Vec<SupportSpec>, InputDecodeError> {
        decode_supports(&Value::List(items))
    }

    fn face(kind: SupportKind, target: Target) -> SupportSpec {
        SupportSpec::Face(FaceSupportSpec { kind, target })
    }

    /// The one decode error of a single-item supports list.
    fn decode_error(item: Value) -> InputDecodeError {
        decode(vec![item.clone()]).expect_err(&format!("{item:?} must be refused"))
    }

    #[test]
    fn fixed_and_pinned_supports_decode_in_order_to_their_kinds() {
        assert_eq!(
            decode(vec![
                fixed_support(named_target("root")),
                pinned_support(named_target("x_max")),
            ]),
            Ok(vec![
                face(SupportKind::Fixed, Target::Named("root".into())),
                face(SupportKind::Pinned, Target::Named("x_max".into())),
            ])
        );
    }

    #[test]
    fn a_mixed_list_decodes_in_order_with_point_supports_in_place() {
        assert_eq!(
            decode(vec![
                fixed_support(named_target("root")),
                point_support([0.01, 0.0, 0.005], 0.001),
                pinned_support(named_target("x_max")),
            ]),
            Ok(vec![
                face(SupportKind::Fixed, Target::Named("root".into())),
                SupportSpec::Point(PointTarget {
                    at: [0.01, 0.0, 0.005],
                    radius: 0.001,
                    span: None,
                }),
                face(SupportKind::Pinned, Target::Named("x_max".into())),
            ])
        );
    }

    #[test]
    fn a_point_support_carries_its_construction_site_span() {
        let span = SourceSpan::new(40, 68);
        let Value::StructureInstance(data) = point_support([0.2, 0.02, 0.01], 0.0) else {
            unreachable!("point_support builds a StructureInstance")
        };
        let spanned = Value::StructureInstance(Box::new(data.with_source_span(Some(span))));
        assert_eq!(
            decode(vec![spanned]),
            Ok(vec![SupportSpec::Point(PointTarget {
                at: [0.2, 0.02, 0.01],
                radius: 0.0,
                span: Some(span),
            })])
        );
    }

    #[test]
    fn partition_keeps_faces_and_points_each_in_list_order() {
        let specs = decode(vec![
            point_support([0.0, 0.0, 0.0], 0.0),
            fixed_support(named_target("root")),
            point_support([1.0, 0.0, 0.0], 0.5),
            pinned_support(named_target("x_max")),
        ])
        .expect("a well-formed mixed list decodes");
        let PartitionedSupports { faces, points } = partition_supports(specs);
        assert_eq!(
            faces,
            vec![
                FaceSupportSpec {
                    kind: SupportKind::Fixed,
                    target: Target::Named("root".into()),
                },
                FaceSupportSpec {
                    kind: SupportKind::Pinned,
                    target: Target::Named("x_max".into()),
                },
            ]
        );
        assert_eq!(
            points,
            vec![
                PointTarget {
                    at: [0.0, 0.0, 0.0],
                    radius: 0.0,
                    span: None,
                },
                PointTarget {
                    at: [1.0, 0.0, 0.0],
                    radius: 0.5,
                    span: None,
                },
            ]
        );
    }

    #[test]
    fn an_undef_at_is_unresolved() {
        assert!(
            decode_error(with_field(point_support([0.0; 3], 0.0), "at", Value::Undef))
                .is_unresolved()
        );
    }

    /// `err` is `Rejected` at `PointSupport.<field>`, and its coded failure
    /// is `DimensionedArgRejected`.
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
        assert_one_coded_error(
            &err.into_failed(TARGET),
            DiagnosticCode::DimensionedArgRejected,
            &format!("PointSupport.{field}"),
        );
    }

    #[test]
    fn a_dimensionless_at_component_is_rejected() {
        let at = Value::Point(vec![length(0.0), Value::Real(0.0), length(0.0)]);
        assert_rejected_at(
            decode_error(with_field(point_support([0.0; 3], 0.0), "at", at)),
            "at",
        );
    }

    #[test]
    fn a_dimensionless_radius_is_rejected() {
        let radius = scalar(0.001, DimensionVector::DIMENSIONLESS);
        assert_rejected_at(
            decode_error(with_field(point_support([0.0; 3], 0.0), "radius", radius)),
            "radius",
        );
        assert_rejected_at(
            decode_error(with_field(
                point_support([0.0; 3], 0.0),
                "radius",
                Value::Real(0.001),
            )),
            "radius",
        );
    }

    // ── FeaPointTargetFieldInvalid: kind, list index and field ──────────────

    /// The construction-site span every field-invalid fixture carries.
    fn bad_item_span() -> SourceSpan {
        SourceSpan::new(57, 101)
    }

    /// The one decode error of `[FixedSupport, bad]`: `bad`, a PointSupport
    /// fixture given [`bad_item_span`], sits at list index 1.
    fn second_item_error(bad: Value) -> InputDecodeError {
        let Value::StructureInstance(data) = bad else {
            unreachable!("the PointSupport fixtures are StructureInstances")
        };
        let spanned =
            Value::StructureInstance(Box::new(data.with_source_span(Some(bad_item_span()))));
        decode(vec![fixed_support(named_target("root")), spanned.clone()])
            .expect_err(&format!("{spanned:?} must be refused"))
    }

    /// `PointSupport #1: <field>` refused with `fault`, at the item's span.
    fn field_invalid(field: &'static str, fault: DecodeFailure) -> InputDecodeError {
        InputDecodeError::new(
            "PointSupport",
            Some(field),
            DecodeFailure::PointTargetFieldInvalid {
                index: 1,
                span: Some(bad_item_span()),
                fault: Box::new(fault),
            },
        )
    }

    fn wrong_shape(expected: &'static str, got: impl Into<String>) -> DecodeFailure {
        DecodeFailure::WrongShape {
            expected,
            got: got.into(),
        }
    }

    #[test]
    fn a_missing_at_or_radius_is_a_field_error_at_its_list_index() {
        for field in ["at", "radius"] {
            assert_eq!(
                second_item_error(without_field(point_support([0.0; 3], 0.0), field)),
                field_invalid(field, DecodeFailure::Missing),
                "{field}"
            );
        }
    }

    #[test]
    fn an_at_that_is_not_a_three_component_point_is_a_field_error() {
        let as_vector = Value::Vector(vec![length(0.0), length(0.0), length(0.0)]);
        assert_eq!(
            second_item_error(with_field(
                point_support([0.0; 3], 0.0),
                "at",
                as_vector.clone()
            )),
            field_invalid("at", wrong_shape("Point3", format!("{as_vector:?}")))
        );
        let two_components = Value::Point(vec![length(0.0), length(0.0)]);
        assert_eq!(
            second_item_error(with_field(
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
                second_item_error(point_support([0.0, bad, 0.0], 0.0)),
                field_invalid("at", wrong_shape("a finite number", bad.to_string())),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_negative_or_non_finite_radius_is_a_field_error() {
        for bad in [-0.001, f64::NAN, f64::INFINITY] {
            assert_eq!(
                second_item_error(point_support([0.0; 3], bad)),
                field_invalid(
                    "radius",
                    wrong_shape("a non-negative finite Length", bad.to_string())
                ),
                "{bad}"
            );
        }
    }

    /// The field error fails as one `FeaPointTargetFieldInvalid` Error that
    /// names the kind, the list index and the field, labelled at the item.
    #[test]
    fn a_field_error_fails_coded_naming_its_kind_index_and_field_at_its_span() {
        let cases = [
            (
                second_item_error(without_field(point_support([0.0; 3], 0.0), "at")),
                "PointSupport #1: at",
            ),
            (
                second_item_error(point_support([0.0; 3], -0.001)),
                "PointSupport #1: radius",
            ),
        ];
        for (err, path) in cases {
            let outcome = err.into_failed(TARGET);
            let error =
                assert_one_coded_error(&outcome, DiagnosticCode::FeaPointTargetFieldInvalid, path);
            assert!(
                error
                    .labels
                    .iter()
                    .any(|label| label.span == bad_item_span()),
                "the error is labelled at the item's span: {error:?}"
            );
        }
    }

    #[test]
    fn a_resolved_handle_list_target_decodes() {
        let handle = Value::GeometryHandle {
            realization_ref: reify_core::RealizationNodeId::new("TestBody", 0),
            upstream_values_hash: [0u8; 32],
            kernel_handle: Some(GeometryHandleId(201)),
        };
        assert_eq!(
            decode(vec![pinned_support(Value::List(vec![handle]))]),
            Ok(vec![face(
                SupportKind::Pinned,
                Target::Resolved(vec![GeometryHandleId(201)]),
            )])
        );
    }

    #[test]
    fn an_unknown_support_kind_is_an_unknown_variant_naming_the_trait() {
        let roller = structure("RollerSupport", vec![("target", named_target("root"))]);
        let err = decode(vec![roller]).expect_err("an unknown kind is refused");
        assert_eq!(
            err,
            InputDecodeError::new(
                "Support",
                None,
                DecodeFailure::UnknownVariant {
                    got: "RollerSupport".into(),
                    supported: &["FixedSupport", "PinnedSupport", "PointSupport"],
                },
            )
        );
        assert_one_coded_error(
            &err.into_failed(TARGET),
            DiagnosticCode::ComputeInputMalformed,
            "RollerSupport",
        );
    }

    #[test]
    fn a_non_structure_item_is_not_a_structure_at_the_trait() {
        for item in [Value::Real(1.0), Value::Map(BTreeMap::new())] {
            match decode(vec![item.clone()]) {
                Err(InputDecodeError {
                    input: "Support",
                    field: None,
                    failure: DecodeFailure::NotAStructure { .. },
                }) => {}
                other => panic!("{item:?} must be NotAStructure at Support, got {other:?}"),
            }
        }
    }

    #[test]
    fn an_undef_item_or_list_is_unresolved() {
        assert!(
            decode(vec![Value::Undef])
                .expect_err("an Undef item")
                .is_unresolved()
        );
        assert!(
            decode_supports(&Value::Undef)
                .expect_err("an Undef list")
                .is_unresolved()
        );
    }

    #[test]
    fn an_undef_target_decodes_to_an_unresolved_target() {
        assert_eq!(
            decode(vec![fixed_support(Value::Undef)]),
            Ok(vec![face(SupportKind::Fixed, Target::Unresolved)])
        );
    }

    #[test]
    fn a_support_without_a_target_is_missing_at_its_own_structure() {
        assert_eq!(
            decode(vec![structure("FixedSupport", vec![])]),
            Err(InputDecodeError::missing("FixedSupport", "target"))
        );
    }

    #[test]
    fn a_non_list_supports_is_a_wrong_shape() {
        match decode_supports(&fixed_support(named_target("root"))) {
            Err(InputDecodeError {
                input: "supports",
                field: None,
                failure: DecodeFailure::WrongShape { expected, .. },
            }) => assert_eq!(expected, "List"),
            other => panic!("a bare support must be WrongShape at supports, got {other:?}"),
        }
    }

    /// One structure per `SupportKind`: `PointSupport` aliases neither.
    #[test]
    fn the_structure_name_of_a_kind_round_trips_through_the_decode() {
        for kind in [SupportKind::Fixed, SupportKind::Pinned] {
            let support = structure(
                support_structure_name(kind),
                vec![("target", named_target("root"))],
            );
            assert_eq!(
                decode(vec![support]),
                Ok(vec![face(kind, Target::Named("root".into()))]),
                "{kind:?}"
            );
        }
        assert_eq!(support_structure_name(SupportKind::Pinned), "PinnedSupport");
        assert!(
            SUPPORT_KINDS
                .iter()
                .all(|(structure, _)| *structure != POINT_SUPPORT),
            "PointSupport must not alias a face SupportKind"
        );
    }
}
