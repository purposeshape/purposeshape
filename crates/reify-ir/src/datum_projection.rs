//! The one datum-projection table: which member each datum receiver projects,
//! the codomain it types to, and how it evaluates.

use reify_core::Type;
use strum::IntoEnumIterator;

use crate::direction::UnitVec3;
use crate::direction_decode::{decode_direction, frame_basis};
use crate::value::Value;

/// A member written after a datum receiver: `receiver.<member>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum DatumMember {
    Dir,
    Normal,
    Origin,
    X,
    Y,
    Z,
    Frame,
    XyPlane,
    YzPlane,
    ZxPlane,
    Axis,
    Plane,
    Point,
}

impl DatumMember {
    /// The one place a member's source name is spelled.
    pub const fn as_str(self) -> &'static str {
        match self {
            DatumMember::Dir => "dir",
            DatumMember::Normal => "normal",
            DatumMember::Origin => "origin",
            DatumMember::X => "x",
            DatumMember::Y => "y",
            DatumMember::Z => "z",
            DatumMember::Frame => "frame",
            DatumMember::XyPlane => "xy_plane",
            DatumMember::YzPlane => "yz_plane",
            DatumMember::ZxPlane => "zx_plane",
            DatumMember::Axis => "axis",
            DatumMember::Plane => "plane",
            DatumMember::Point => "point",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        DatumMember::iter().find(|m| m.as_str() == name)
    }
}

/// A datum a realized feature carries, answered by the realized world from the
/// feature's trait bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeatureDatumMember {
    Axis,
    Plane,
    Point,
    Dir,
}

impl FeatureDatumMember {
    pub const fn member(self) -> DatumMember {
        match self {
            FeatureDatumMember::Axis => DatumMember::Axis,
            FeatureDatumMember::Plane => DatumMember::Plane,
            FeatureDatumMember::Point => DatumMember::Point,
            FeatureDatumMember::Dir => DatumMember::Dir,
        }
    }

    pub const fn as_str(self) -> &'static str {
        self.member().as_str()
    }

    /// The feature datum a feature receiver's member `name` asks the realized
    /// world for; `None` for a name no feature row resolves.
    pub fn from_name(name: &str) -> Option<Self> {
        DatumMember::from_name(name).and_then(feature_member)
    }
}

/// The receiver classes the table keys its rows on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum ReceiverKind {
    Axis,
    Plane,
    Frame,
    Direction,
    /// A realized feature or a topology selection.
    Feature,
    /// A structure reference, whose datums are those of its identity frame.
    /// Its rows type both `self.<datum>`, which evaluates by
    /// [`ProjectionBinding::SelfDatum`], and a sub-instance ref's
    /// `sub.<datum>`, which lowers to an `IndexAccess` that reify-eval's
    /// relate-solve decodes as a sub datum and no binding evaluates.
    StructureAnchor,
}

impl ReceiverKind {
    pub fn of_type(ty: &Type) -> Option<Self> {
        match ty {
            Type::Axis => Some(ReceiverKind::Axis),
            Type::Plane => Some(ReceiverKind::Plane),
            Type::Frame(_) => Some(ReceiverKind::Frame),
            Type::Direction => Some(ReceiverKind::Direction),
            Type::Geometry | Type::Selector(_) | Type::AnySelector => Some(ReceiverKind::Feature),
            Type::StructureRef(_) => Some(ReceiverKind::StructureAnchor),
            _ => None,
        }
    }

    /// Never [`ReceiverKind::StructureAnchor`]: a structure's datums are not
    /// projected from a runtime value.
    pub fn of_value(value: &Value) -> Option<Self> {
        match value {
            Value::Axis { .. } => Some(ReceiverKind::Axis),
            Value::Plane { .. } => Some(ReceiverKind::Plane),
            Value::Frame { .. } => Some(ReceiverKind::Frame),
            Value::Direction(_) => Some(ReceiverKind::Direction),
            Value::GeometryHandle { .. } | Value::Selector(_) => Some(ReceiverKind::Feature),
            _ => None,
        }
    }
}

/// The type a projection yields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum Codomain {
    Direction,
    Point3Length,
    Plane,
    Axis,
    Frame3,
    Real,
}

impl Codomain {
    pub fn ty(self) -> Type {
        match self {
            Codomain::Direction => Type::Direction,
            Codomain::Point3Length => Type::point3(Type::length()),
            Codomain::Plane => Type::Plane,
            Codomain::Axis => Type::Axis,
            Codomain::Frame3 => Type::Frame(3),
            Codomain::Real => Type::dimensionless_scalar(),
        }
    }

    /// Whether `value` is a value of this codomain's kind. A plane's normal and
    /// an axis's direction must be a `Direction`, never a raw vector.
    // G-allow: the one codomain-kind check; its consumer is reify-eval's C3 parity test every_resolved_datum_projection_row_evaluates_to_its_codomain_kind, which judges every row's evaluated value by it
    pub fn admits(self, value: &Value) -> bool {
        match self {
            Codomain::Direction => matches!(value, Value::Direction(_)),
            Codomain::Point3Length => matches!(value, Value::Point(c) if c.len() == 3),
            Codomain::Plane => matches!(
                value,
                Value::Plane { normal, .. } if matches!(**normal, Value::Direction(_))
            ),
            Codomain::Axis => matches!(
                value,
                Value::Axis { direction, .. } if matches!(**direction, Value::Direction(_))
            ),
            Codomain::Frame3 => matches!(value, Value::Frame { .. }),
            Codomain::Real => matches!(value, Value::Real(_)),
        }
    }
}

/// How a projection evaluates.
#[derive(Debug, Clone, Copy)]
pub enum ProjectionBinding {
    /// Purely from the receiver value; `None` when the datum is degenerate.
    Value(fn(&Value) -> Option<Value>),
    /// `self.<datum>`: from the structure's identity frame, with no receiver
    /// value.
    SelfDatum,
    /// By the realized world, from the feature's trait bundle.
    FeatureDatum(FeatureDatumMember),
}

#[derive(Debug, Clone, Copy)]
pub struct DatumProjection {
    pub receiver: ReceiverKind,
    pub member: DatumMember,
    pub codomain: Codomain,
    pub binding: ProjectionBinding,
}

/// What the table says about `receiver.member`.
#[derive(Debug, Clone, Copy)]
pub enum Disposition {
    Resolved(&'static DatumProjection),
    /// The member could mean any of `suggestions`.
    Ambiguous {
        suggestions: &'static [DatumMember],
    },
    /// The receiver has no such projection; `hint` names the member most
    /// likely meant, when one is obvious.
    Unavailable {
        hint: Option<DatumMember>,
    },
}

const fn value_row(
    receiver: ReceiverKind,
    member: DatumMember,
    codomain: Codomain,
    evaluate: fn(&Value) -> Option<Value>,
) -> DatumProjection {
    DatumProjection {
        receiver,
        member,
        codomain,
        binding: ProjectionBinding::Value(evaluate),
    }
}

const fn self_row(member: DatumMember, codomain: Codomain) -> DatumProjection {
    DatumProjection {
        receiver: ReceiverKind::StructureAnchor,
        member,
        codomain,
        binding: ProjectionBinding::SelfDatum,
    }
}

const fn feature_row(feature: FeatureDatumMember, codomain: Codomain) -> DatumProjection {
    DatumProjection {
        receiver: ReceiverKind::Feature,
        member: feature.member(),
        codomain,
        binding: ProjectionBinding::FeatureDatum(feature),
    }
}

const ROWS: &[DatumProjection] = {
    use Codomain as C;
    use DatumMember as M;
    use ReceiverKind as R;
    &[
        feature_row(FeatureDatumMember::Axis, C::Axis),
        feature_row(FeatureDatumMember::Plane, C::Plane),
        feature_row(FeatureDatumMember::Point, C::Point3Length),
        feature_row(FeatureDatumMember::Dir, C::Direction),
        value_row(R::Axis, M::Dir, C::Direction, axis_direction),
        value_row(R::Axis, M::Origin, C::Point3Length, datum_origin),
        value_row(R::Plane, M::Normal, C::Direction, plane_normal),
        value_row(R::Plane, M::Origin, C::Point3Length, datum_origin),
        value_row(R::Frame, M::X, C::Direction, |f| frame_axis(f, 0)),
        value_row(R::Frame, M::Y, C::Direction, |f| frame_axis(f, 1)),
        value_row(R::Frame, M::Z, C::Direction, |f| frame_axis(f, 2)),
        value_row(R::Frame, M::Origin, C::Point3Length, datum_origin),
        value_row(R::Frame, M::XyPlane, C::Plane, |f| frame_plane(f, 2)),
        value_row(R::Frame, M::YzPlane, C::Plane, |f| frame_plane(f, 0)),
        value_row(R::Frame, M::ZxPlane, C::Plane, |f| frame_plane(f, 1)),
        value_row(R::Direction, M::X, C::Real, |d| direction_component(d, 0)),
        value_row(R::Direction, M::Y, C::Real, |d| direction_component(d, 1)),
        value_row(R::Direction, M::Z, C::Real, |d| direction_component(d, 2)),
        self_row(M::Origin, C::Point3Length),
        self_row(M::Frame, C::Frame3),
        self_row(M::X, C::Direction),
        self_row(M::Y, C::Direction),
        self_row(M::Z, C::Direction),
        self_row(M::XyPlane, C::Plane),
        self_row(M::YzPlane, C::Plane),
        self_row(M::ZxPlane, C::Plane),
    ]
};

enum Refused {
    Ambiguous(&'static [DatumMember]),
    RedirectTo(DatumMember),
}

struct Refusal {
    receiver: ReceiverKind,
    member: DatumMember,
    refused: Refused,
}

const FRAME_BASIS_AXES: &[DatumMember] = &[DatumMember::X, DatumMember::Y, DatumMember::Z];

const REFUSALS: &[Refusal] = &[
    Refusal {
        receiver: ReceiverKind::Frame,
        member: DatumMember::Dir,
        refused: Refused::Ambiguous(FRAME_BASIS_AXES),
    },
    Refusal {
        receiver: ReceiverKind::Frame,
        member: DatumMember::Normal,
        refused: Refused::Ambiguous(FRAME_BASIS_AXES),
    },
    Refusal {
        receiver: ReceiverKind::Plane,
        member: DatumMember::Dir,
        refused: Refused::RedirectTo(DatumMember::Normal),
    },
];

// G-allow: the table's row iterator; its consumer is reify-eval's C3 parity test every_resolved_datum_projection_row_evaluates_to_its_codomain_kind, which evaluates every row through its binding
pub fn rows() -> &'static [DatumProjection] {
    ROWS
}

fn row(receiver: ReceiverKind, member: DatumMember) -> Option<&'static DatumProjection> {
    ROWS.iter()
        .find(|row| row.receiver == receiver && row.member == member)
}

/// `None` is a receiver that is no datum at all, such as a point.
pub fn disposition(receiver: Option<ReceiverKind>, member: DatumMember) -> Disposition {
    let Some(receiver) = receiver else {
        return Disposition::Unavailable { hint: None };
    };
    if let Some(row) = row(receiver, member) {
        return Disposition::Resolved(row);
    }
    let refusal = REFUSALS
        .iter()
        .find(|refusal| refusal.receiver == receiver && refusal.member == member);
    match refusal.map(|refusal| &refusal.refused) {
        Some(Refused::Ambiguous(suggestions)) => Disposition::Ambiguous { suggestions },
        Some(Refused::RedirectTo(hint)) => Disposition::Unavailable { hint: Some(*hint) },
        None => Disposition::Unavailable { hint: None },
    }
}

/// The projection of a datum value by a Value-bound row, `Undef` for a
/// degenerate datum; `None` when no such row exists for the value's kind.
pub fn project_value(receiver: &Value, member: DatumMember) -> Option<Value> {
    let row = row(ReceiverKind::of_value(receiver)?, member)?;
    match row.binding {
        ProjectionBinding::Value(evaluate) => Some(evaluate(receiver).unwrap_or(Value::Undef)),
        ProjectionBinding::SelfDatum | ProjectionBinding::FeatureDatum(_) => None,
    }
}

/// `self.<member>`: the structure's identity frame, or what that frame projects.
pub fn project_self(member: DatumMember) -> Option<Value> {
    let row = row(ReceiverKind::StructureAnchor, member)?;
    match (row.binding, member) {
        (ProjectionBinding::SelfDatum, DatumMember::Frame) => Some(identity_frame()),
        (ProjectionBinding::SelfDatum, _) => project_value(&identity_frame(), member),
        (ProjectionBinding::Value(_) | ProjectionBinding::FeatureDatum(_), _) => None,
    }
}

fn feature_member(member: DatumMember) -> Option<FeatureDatumMember> {
    match row(ReceiverKind::Feature, member)?.binding {
        ProjectionBinding::FeatureDatum(feature) => Some(feature),
        ProjectionBinding::Value(_) | ProjectionBinding::SelfDatum => None,
    }
}

fn axis_direction(axis: &Value) -> Option<Value> {
    let Value::Axis { direction, .. } = axis else {
        return None;
    };
    decode_direction(direction).ok().map(Value::Direction)
}

fn plane_normal(plane: &Value) -> Option<Value> {
    let Value::Plane { normal, .. } = plane else {
        return None;
    };
    decode_direction(normal).ok().map(Value::Direction)
}

fn datum_origin(datum: &Value) -> Option<Value> {
    match datum {
        Value::Axis { origin, .. } | Value::Plane { origin, .. } | Value::Frame { origin, .. } => {
            Some((**origin).clone())
        }
        _ => None,
    }
}

/// Basis axis `axis` (0=x, 1=y, 2=z) of a frame.
fn frame_axis_unit(frame: &Value, axis: usize) -> Option<UnitVec3> {
    frame_basis(frame)
        .ok()
        .and_then(|rows| UnitVec3::from_vector(rows[axis]).ok())
}

fn frame_axis(frame: &Value, axis: usize) -> Option<Value> {
    frame_axis_unit(frame, axis).map(Value::Direction)
}

/// The frame's principal plane at its origin whose normal is basis axis
/// `normal_axis`.
fn frame_plane(frame: &Value, normal_axis: usize) -> Option<Value> {
    let Value::Frame { origin, .. } = frame else {
        return None;
    };
    let normal = frame_axis_unit(frame, normal_axis)?;
    Some(Value::Plane {
        origin: origin.clone(),
        normal: Box::new(Value::Direction(normal)),
    })
}

fn direction_component(direction: &Value, component: usize) -> Option<Value> {
    let Value::Direction(u) = direction else {
        return None;
    };
    Some(Value::Real(u.components()[component]))
}

fn identity_frame() -> Value {
    Value::Frame {
        origin: Box::new(Value::Point(vec![
            Value::length(0.0),
            Value::length(0.0),
            Value::length(0.0),
        ])),
        basis: Box::new(Value::Orientation {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
    }
}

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
                Some(ReceiverKind::StructureAnchor),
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
                    ReceiverKind::StructureAnchor,
                    "{what}: a SelfDatum binding needs the structure anchor"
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

    #[test]
    fn feature_datum_member_from_name_parses_only_feature_member_names() {
        for (name, expected) in [
            ("axis", Some(FeatureDatumMember::Axis)),
            ("plane", Some(FeatureDatumMember::Plane)),
            ("point", Some(FeatureDatumMember::Point)),
            ("dir", Some(FeatureDatumMember::Dir)),
            ("origin", None),
            ("count", None),
        ] {
            assert_eq!(FeatureDatumMember::from_name(name), expected, "{name:?}");
        }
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
