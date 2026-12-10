#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    use strum::IntoEnumIterator;

    use super::*;
    use crate::direction::UnitVec3;
    use crate::value::Value;

    const EPS: f64 = 1e-12;

    fn direction(v: [f64; 3]) -> Value {
        Value::Direction(UnitVec3::from_vector(v).unwrap())
    }

    fn point(v: [f64; 3]) -> Value {
        Value::Point(v.iter().map(|c| Value::length(*c)).collect())
    }

    fn axis(origin: [f64; 3], dir: [f64; 3]) -> Value {
        Value::Axis {
            origin: Box::new(point(origin)),
            direction: Box::new(direction(dir)),
        }
    }

    fn plane(origin: [f64; 3], normal: [f64; 3]) -> Value {
        Value::Plane {
            origin: Box::new(point(origin)),
            normal: Box::new(direction(normal)),
        }
    }

    fn frame(origin: [f64; 3], [w, x, y, z]: [f64; 4]) -> Value {
        Value::Frame {
            origin: Box::new(point(origin)),
            basis: Box::new(Value::Orientation { w, x, y, z }),
        }
    }

    /// 120° about (1,1,1): basis x/y/z = world y/z/x.
    fn rotated_frame() -> Value {
        frame([4.0, 5.0, 6.0], [0.5, 0.5, 0.5, 0.5])
    }

    fn assert_plane_at(v: &Value, origin: [f64; 3], normal: [f64; 3], what: &str) {
        let Value::Plane {
            origin: o,
            normal: n,
        } = v
        else {
            panic!("{what}: expected a Plane, got {v:?}");
        };
        assert_eq!(**o, point(origin), "{what}: origin");
        let Value::Direction(n) = **n else {
            panic!("{what}: expected a Direction normal, got {n:?}");
        };
        let got = n.components();
        assert!(
            (0..3).all(|i| (got[i] - normal[i]).abs() < EPS),
            "{what}: expected normal {normal:?}, got {got:?}"
        );
    }

    // (a) member vocabulary

    #[test]
    fn every_member_round_trips_through_its_name() {
        for m in DatumMember::iter() {
            assert_eq!(DatumMember::from_name(m.as_str()), Some(m), "{m:?}");
        }
    }

    #[test]
    fn member_names_are_exactly_the_datum_projection_vocabulary() {
        let names: HashSet<&str> = DatumMember::iter().map(DatumMember::as_str).collect();
        let expected: HashSet<&str> = [
            "dir", "normal", "origin", "x", "y", "z", "frame", "xy_plane", "yz_plane", "zx_plane",
            "axis", "plane", "point",
        ]
        .into_iter()
        .collect();
        assert_eq!(names, expected);
        assert_eq!(DatumMember::iter().count(), expected.len());
    }

    #[test]
    fn from_name_rejects_names_outside_the_vocabulary() {
        for name in ["count", "children", "foo", ""] {
            assert_eq!(DatumMember::from_name(name), None, "{name:?}");
        }
    }

    // (b) feature members

    #[test]
    fn feature_members_map_to_their_same_named_datum_member() {
        let cases = [
            (FeatureDatumMember::Axis, DatumMember::Axis),
            (FeatureDatumMember::Plane, DatumMember::Plane),
            (FeatureDatumMember::Point, DatumMember::Point),
            (FeatureDatumMember::Dir, DatumMember::Dir),
        ];
        for (feature, member) in cases {
            assert_eq!(feature.member(), member, "{feature:?}");
            assert_eq!(feature.as_str(), member.as_str(), "{feature:?}");
        }
    }

    // (c) receiver mapping

    #[test]
    fn receiver_kind_of_type_classifies_every_datum_receiver() {
        let cases = [
            (Type::Axis, Some(ReceiverKind::Axis)),
            (Type::Plane, Some(ReceiverKind::Plane)),
            (Type::Frame(3), Some(ReceiverKind::Frame)),
            (Type::Direction, Some(ReceiverKind::Direction)),
            (Type::Geometry, Some(ReceiverKind::Feature)),
            (
                Type::Selector(SelectorKind::Face),
                Some(ReceiverKind::Feature),
            ),
            (Type::AnySelector, Some(ReceiverKind::Feature)),
            (
                Type::StructureRef("S".to_string()),
                Some(ReceiverKind::SelfAnchor),
            ),
            (Type::point3(Type::length()), None),
            (Type::length(), None),
        ];
        for (ty, expected) in cases {
            assert_eq!(ReceiverKind::of_type(&ty), expected, "{ty}");
        }
    }

    #[test]
    fn receiver_kind_of_value_classifies_every_datum_value() {
        let cases = [
            (axis([0.0; 3], [0.0, 0.0, 1.0]), Some(ReceiverKind::Axis)),
            (plane([0.0; 3], [0.0, 0.0, 1.0]), Some(ReceiverKind::Plane)),
            (rotated_frame(), Some(ReceiverKind::Frame)),
            (direction([1.0, 0.0, 0.0]), Some(ReceiverKind::Direction)),
            (point([1.0, 2.0, 3.0]), None),
            (Value::Real(1.0), None),
        ];
        for (value, expected) in cases {
            assert_eq!(ReceiverKind::of_value(&value), expected, "{value:?}");
        }
    }

    // (d) dispositions

    #[test]
    fn a_bare_direction_on_a_frame_is_ambiguous_between_its_basis_axes() {
        for member in [DatumMember::Dir, DatumMember::Normal] {
            match disposition(Some(ReceiverKind::Frame), member) {
                Disposition::Ambiguous { suggestions } => assert_eq!(
                    suggestions,
                    [DatumMember::X, DatumMember::Y, DatumMember::Z],
                    "frame.{}",
                    member.as_str()
                ),
                other => panic!(
                    "frame.{} should be Ambiguous, got {other:?}",
                    member.as_str()
                ),
            }
        }
    }

    #[test]
    fn plane_dir_is_unavailable_with_a_normal_hint() {
        assert!(matches!(
            disposition(Some(ReceiverKind::Plane), DatumMember::Dir),
            Disposition::Unavailable {
                hint: Some(DatumMember::Normal)
            }
        ));
    }

    #[test]
    fn a_missing_projection_is_unavailable_without_a_hint() {
        let cases = [
            (Some(ReceiverKind::Direction), DatumMember::Normal),
            (None, DatumMember::Dir),
            (Some(ReceiverKind::Feature), DatumMember::Origin),
        ];
        for (receiver, member) in cases {
            assert!(
                matches!(
                    disposition(receiver, member),
                    Disposition::Unavailable { hint: None }
                ),
                "{receiver:?}.{} should be Unavailable with no hint",
                member.as_str()
            );
        }
    }

    // (e) table invariants

    #[test]
    fn no_two_rows_share_a_receiver_member_key() {
        let mut keys = HashSet::new();
        for row in rows() {
            assert!(
                keys.insert((row.receiver, row.member)),
                "duplicate row {:?}.{}",
                row.receiver,
                row.member.as_str()
            );
        }
    }

    #[test]
    fn no_resolved_row_is_also_refused() {
        let keys: HashSet<_> = rows()
            .iter()
            .map(|row| (row.receiver, row.member))
            .collect();
        for refusal in REFUSALS {
            assert!(
                !keys.contains(&(refusal.receiver, refusal.member)),
                "{:?}.{} is both a row and a refusal",
                refusal.receiver,
                refusal.member.as_str()
            );
        }
    }

    #[test]
    fn every_binding_class_sits_on_its_own_receiver_kinds() {
        for row in rows() {
            let what = format!("{:?}.{}", row.receiver, row.member.as_str());
            match row.binding {
                ProjectionBinding::Value(_) => assert!(
                    matches!(
                        row.receiver,
                        ReceiverKind::Axis
                            | ReceiverKind::Plane
                            | ReceiverKind::Frame
                            | ReceiverKind::Direction
                    ),
                    "{what}: a Value binding needs a datum value receiver"
                ),
                ProjectionBinding::SelfDatum => assert_eq!(
                    row.receiver,
                    ReceiverKind::SelfAnchor,
                    "{what}: a SelfDatum binding needs the self anchor"
                ),
                ProjectionBinding::FeatureDatum(feature) => {
                    assert_eq!(row.receiver, ReceiverKind::Feature, "{what}");
                    assert_eq!(feature.member(), row.member, "{what}");
                }
            }
        }
    }

    // (f) binding behaviour

    #[test]
    fn a_rotated_frame_projects_its_principal_planes_on_its_own_basis() {
        let f = rotated_frame();
        let origin = [4.0, 5.0, 6.0];
        let cases = [
            (DatumMember::YzPlane, [0.0, 1.0, 0.0]),
            (DatumMember::ZxPlane, [0.0, 0.0, 1.0]),
            (DatumMember::XyPlane, [1.0, 0.0, 0.0]),
        ];
        for (member, normal) in cases {
            let value = project_value(&f, member)
                .unwrap_or_else(|| panic!("frame.{} should project", member.as_str()));
            assert_plane_at(&value, origin, normal, member.as_str());
        }
    }

    #[test]
    fn an_axis_with_a_vector_direction_projects_dir_to_undef() {
        let degenerate = Value::Axis {
            origin: Box::new(point([0.0; 3])),
            direction: Box::new(Value::Vector(vec![
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(1.0),
            ])),
        };
        assert_eq!(
            project_value(&degenerate, DatumMember::Dir),
            Some(Value::Undef)
        );
    }

    #[test]
    fn a_non_datum_value_has_no_projection() {
        assert_eq!(project_value(&Value::Real(1.0), DatumMember::X), None);
    }

    #[test]
    fn self_projects_its_identity_frame() {
        assert_eq!(
            project_self(DatumMember::Frame),
            Some(frame([0.0; 3], [1.0, 0.0, 0.0, 0.0]))
        );
        let yz = project_self(DatumMember::YzPlane).expect("self.yz_plane should project");
        assert_plane_at(&yz, [0.0; 3], [1.0, 0.0, 0.0], "self.yz_plane");
        assert_eq!(project_self(DatumMember::Dir), None);
    }

    #[test]
    fn feature_member_reads_the_feature_rows() {
        assert_eq!(
            feature_member(DatumMember::Axis),
            Some(FeatureDatumMember::Axis)
        );
        assert_eq!(feature_member(DatumMember::Origin), None);
    }

    // (g) codomain admission

    #[test]
    fn plane_and_axis_codomains_admit_only_a_direction_normal() {
        let vector = || {
            Box::new(Value::Vector(vec![
                Value::Real(0.0),
                Value::Real(0.0),
                Value::Real(1.0),
            ]))
        };
        assert!(Codomain::Plane.admits(&plane([0.0; 3], [0.0, 0.0, 1.0])));
        assert!(!Codomain::Plane.admits(&Value::Plane {
            origin: Box::new(point([0.0; 3])),
            normal: vector(),
        }));
        assert!(Codomain::Axis.admits(&axis([0.0; 3], [0.0, 0.0, 1.0])));
        assert!(!Codomain::Axis.admits(&Value::Axis {
            origin: Box::new(point([0.0; 3])),
            direction: vector(),
        }));
    }

    #[test]
    fn point3_length_codomain_rejects_a_two_component_point() {
        assert!(Codomain::Point3Length.admits(&point([1.0, 2.0, 3.0])));
        assert!(
            !Codomain::Point3Length
                .admits(&Value::Point(vec![Value::length(1.0), Value::length(2.0),]))
        );
    }

    #[test]
    fn no_codomain_admits_undef() {
        for codomain in Codomain::iter() {
            assert!(!codomain.admits(&Value::Undef), "{codomain:?}");
        }
    }
}
