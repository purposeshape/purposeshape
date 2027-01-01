//! The typed joint: [`Joint`] is the parsed view of a joint `Value::Map`, and
//! [`Joint::from_value`] is the one place that decides whether a Map is a
//! well-formed joint (PRD docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md
//! §4 C3).

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use reify_core::DimensionVector;
use reify_ir::{JointKind, UnitVec3, Value, decode_direction, quaternion_is_finite};

use crate::dynamics::spatial::{SpatialTransform6, SpatialVector6, cross_m};
use crate::geometry::compose_transforms;
use crate::helpers::{mint_registry_free_instance, trig_input};
use crate::loop_closure::length_component;
use crate::loop_closure_value::JointValue;
use crate::orientation::normalize_quaternion;

/// A parsed joint. Ranges are SI `lo..hi`; `origin` is the joint's validated
/// mount `Value::Transform`, composed before its motion.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Joint {
    Prismatic {
        axis: UnitVec3,
        range: Range<f64>,
        origin: Option<Value>,
    },
    Revolute {
        axis: UnitVec3,
        range: Range<f64>,
        origin: Option<Value>,
    },
    /// Follows `parent` (a prismatic or revolute) at `ratio·q + offset`, with
    /// `offset` in the parent's motion dimension.
    Coupling {
        parent: Box<Joint>,
        ratio: f64,
        offset: f64,
        origin: Option<Value>,
    },
    Fixed {
        origin: Option<Value>,
    },
    Cylindrical {
        axis: UnitVec3,
        translation: Range<f64>,
        rotation: Range<f64>,
        origin: Option<Value>,
    },
    Planar {
        axis_x: UnitVec3,
        axis_y: UnitVec3,
        range_x: Range<f64>,
        range_y: Range<f64>,
        range_theta: Range<f64>,
        origin: Option<Value>,
    },
    Spherical {
        range_angle: Range<f64>,
        origin: Option<Value>,
    },
}

/// A joint's motion subspace S in the joint's moving frame, at one motion.
pub(crate) struct MovingSubspace {
    /// One `[ω; v]` column per motion DOF, in the joint's motion-value order.
    pub(crate) columns: Vec<SpatialVector6>,
    /// The rate of change of each column in the moving frame.
    pub(crate) rates: Vec<SpatialVector6>,
}

/// The Map key of a joint's kind tag.
pub(crate) const KIND_KEY: &str = "kind";

/// A field of a joint Map, other than its [`KIND_KEY`] tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JointField {
    Axis,
    AxisX,
    AxisY,
    Range,
    TranslationRange,
    RotationRange,
    RangeX,
    RangeY,
    RangeTheta,
    RangeAngle,
    Parent,
    Ratio,
    Offset,
    Origin,
}

impl JointField {
    /// The Map key the field is stored under.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            JointField::Axis => "axis",
            JointField::AxisX => "axis_x",
            JointField::AxisY => "axis_y",
            JointField::Range => "range",
            JointField::TranslationRange => "translation_range",
            JointField::RotationRange => "rotation_range",
            JointField::RangeX => "range_x",
            JointField::RangeY => "range_y",
            JointField::RangeTheta => "range_theta",
            JointField::RangeAngle => "range_angle",
            JointField::Parent => "parent",
            JointField::Ratio => "ratio",
            JointField::Offset => "offset",
            JointField::Origin => "origin",
        }
    }

    /// The field's key as the `Value` a joint Map is keyed by.
    pub(crate) fn map_key(self) -> Value {
        Value::String(self.key().to_string())
    }
}

/// The value shape a joint field must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldShape {
    Direction,
    Range,
    Real,
    Scalar,
    Transform,
}

impl fmt::Display for FieldShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FieldShape::Direction => "a Direction",
            FieldShape::Range => "a Range",
            FieldShape::Real => "a Real",
            FieldShape::Scalar => "a Scalar",
            FieldShape::Transform => "a Transform",
        })
    }
}

/// Why [`Joint::from_value`] rejected a value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JointParseError {
    NotAMap {
        got: &'static str,
    },
    MissingKind,
    KindNotAString {
        got: &'static str,
    },
    UnknownKind {
        tag: String,
    },
    MissingField {
        kind: JointKind,
        field: JointField,
    },
    WrongShape {
        kind: JointKind,
        field: JointField,
        expected: FieldShape,
        got: &'static str,
    },
    UnboundedRange {
        kind: JointKind,
        field: JointField,
    },
    WrongDimension {
        kind: JointKind,
        field: JointField,
        expected: DimensionVector,
        got: DimensionVector,
    },
    NonFinite {
        kind: JointKind,
        field: JointField,
        value: f64,
    },
    AxesNotPerpendicular {
        dot: f64,
    },
    ParentNotPrismaticOrRevolute {
        parent: JointKind,
    },
    Parent(Box<JointParseError>),
    OriginRotation {
        kind: JointKind,
    },
    OriginTranslation {
        kind: JointKind,
    },
}

impl fmt::Display for JointParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JointParseError::NotAMap { got } => write!(f, "a joint must be a Map, got {got}"),
            JointParseError::MissingKind => f.write_str("joint Map has no `kind` field"),
            JointParseError::KindNotAString { got } => {
                write!(f, "joint `kind` must be a String, got {got}")
            }
            JointParseError::UnknownKind { tag } => write!(f, "unknown joint kind {tag:?}"),
            JointParseError::MissingField { kind, field } => write!(
                f,
                "{} joint is missing its `{}` field",
                kind.as_str(),
                field.key()
            ),
            JointParseError::WrongShape {
                kind,
                field,
                expected,
                got,
            } => write!(
                f,
                "{} joint `{}` must be {expected}, got {got}",
                kind.as_str(),
                field.key()
            ),
            JointParseError::UnboundedRange { kind, field } => write!(
                f,
                "{} joint `{}` must be a range with both bounds",
                kind.as_str(),
                field.key()
            ),
            JointParseError::WrongDimension {
                kind,
                field,
                expected,
                got,
            } => write!(
                f,
                "{} joint `{}` must have dimension {expected}, got {got}",
                kind.as_str(),
                field.key()
            ),
            JointParseError::NonFinite { kind, field, value } => write!(
                f,
                "{} joint `{}` must be finite, got {value}",
                kind.as_str(),
                field.key()
            ),
            JointParseError::AxesNotPerpendicular { dot } => write!(
                f,
                "planar joint `axis_x` and `axis_y` must be perpendicular, got dot product {dot}"
            ),
            JointParseError::ParentNotPrismaticOrRevolute { parent } => write!(
                f,
                "coupling joint `parent` must be prismatic or revolute, got {}",
                parent.as_str()
            ),
            JointParseError::Parent(inner) => {
                write!(f, "coupling joint `parent` is malformed: {inner}")
            }
            JointParseError::OriginRotation { kind } => write!(
                f,
                "{} joint `origin` rotation must be a finite, non-zero Orientation",
                kind.as_str()
            ),
            JointParseError::OriginTranslation { kind } => write!(
                f,
                "{} joint `origin` translation must be three finite LENGTH Scalars",
                kind.as_str()
            ),
        }
    }
}

/// `|axis_x · axis_y|` at or above this rejects a planar joint. Both axes are
/// unit, so it bounds the cosine of the angle between them: axes within ~1e-9
/// rad of perpendicular pass, while ordinary floating-point derivations (~1e-15
/// per operation) stay far below it and a visibly skewed axis pair is refused
/// rather than absorbed as slop.
const PERPENDICULAR_TOLERANCE: f64 = 1e-9;

impl Joint {
    /// Parse a joint `Value::Map`. Fields the joint's kind does not use are
    /// ignored (a flexure's spring data rides along on a revolute Map).
    pub(crate) fn from_value(value: &Value) -> Result<Joint, JointParseError> {
        let map = match value {
            Value::Map(map) => map,
            other => {
                return Err(JointParseError::NotAMap {
                    got: other.kind_name(),
                });
            }
        };
        let kind = match map.get(&Value::String(KIND_KEY.to_string())) {
            None => return Err(JointParseError::MissingKind),
            Some(Value::String(tag)) => JointKind::from_str(tag)
                .ok_or_else(|| JointParseError::UnknownKind { tag: tag.clone() })?,
            Some(other) => {
                return Err(JointParseError::KindNotAString {
                    got: other.kind_name(),
                });
            }
        };
        let fields = Fields { map, kind };
        let origin = fields.origin()?;
        Ok(match kind {
            JointKind::Prismatic => Joint::Prismatic {
                axis: fields.axis(JointField::Axis)?,
                range: fields.range(JointField::Range, DimensionVector::LENGTH)?,
                origin,
            },
            JointKind::Revolute => Joint::Revolute {
                axis: fields.axis(JointField::Axis)?,
                range: fields.range(JointField::Range, DimensionVector::ANGLE)?,
                origin,
            },
            JointKind::Coupling => {
                let parent = Joint::from_value(fields.get(JointField::Parent)?)
                    .map_err(|e| JointParseError::Parent(Box::new(e)))?;
                let motion_dimension = match parent.kind() {
                    JointKind::Prismatic => DimensionVector::LENGTH,
                    JointKind::Revolute => DimensionVector::ANGLE,
                    other => {
                        return Err(JointParseError::ParentNotPrismaticOrRevolute {
                            parent: other,
                        });
                    }
                };
                Joint::Coupling {
                    parent: Box::new(parent),
                    ratio: fields.finite_real(JointField::Ratio)?,
                    offset: fields.finite_scalar(JointField::Offset, motion_dimension)?,
                    origin,
                }
            }
            JointKind::Fixed => Joint::Fixed { origin },
            JointKind::Cylindrical => Joint::Cylindrical {
                axis: fields.axis(JointField::Axis)?,
                translation: fields.range(JointField::TranslationRange, DimensionVector::LENGTH)?,
                rotation: fields.range(JointField::RotationRange, DimensionVector::ANGLE)?,
                origin,
            },
            JointKind::Planar => {
                let axis_x = fields.axis(JointField::AxisX)?;
                let axis_y = fields.axis(JointField::AxisY)?;
                let [ux, uy, uz] = axis_x.components();
                let [vx, vy, vz] = axis_y.components();
                let dot = ux * vx + uy * vy + uz * vz;
                if dot.abs() >= PERPENDICULAR_TOLERANCE {
                    return Err(JointParseError::AxesNotPerpendicular { dot });
                }
                Joint::Planar {
                    axis_x,
                    axis_y,
                    range_x: fields.range(JointField::RangeX, DimensionVector::LENGTH)?,
                    range_y: fields.range(JointField::RangeY, DimensionVector::LENGTH)?,
                    range_theta: fields.range(JointField::RangeTheta, DimensionVector::ANGLE)?,
                    origin,
                }
            }
            JointKind::Spherical => Joint::Spherical {
                range_angle: fields.range(JointField::RangeAngle, DimensionVector::ANGLE)?,
                origin,
            },
        })
    }

    pub(crate) fn kind(&self) -> JointKind {
        match self {
            Joint::Prismatic { .. } => JointKind::Prismatic,
            Joint::Revolute { .. } => JointKind::Revolute,
            Joint::Coupling { .. } => JointKind::Coupling,
            Joint::Fixed { .. } => JointKind::Fixed,
            Joint::Cylindrical { .. } => JointKind::Cylindrical,
            Joint::Planar { .. } => JointKind::Planar,
            Joint::Spherical { .. } => JointKind::Spherical,
        }
    }

    pub(crate) fn origin(&self) -> Option<&Value> {
        match self {
            Joint::Prismatic { origin, .. }
            | Joint::Revolute { origin, .. }
            | Joint::Coupling { origin, .. }
            | Joint::Fixed { origin }
            | Joint::Cylindrical { origin, .. }
            | Joint::Planar { origin, .. }
            | Joint::Spherical { origin, .. } => origin.as_ref(),
        }
    }

    /// Read `transform_at`'s raw motion argument in this joint's motion shape:
    /// a LENGTH for a prismatic, an ANGLE (or bare radians) for a revolute, the
    /// parent's reading for a coupling, any number for a fixed joint,
    /// `[length, length, angle]` for a planar, `[length, angle]` for a
    /// cylindrical, and a finite non-zero Orientation for a spherical.
    pub(crate) fn read_motion_arg(&self, motion: &Value) -> Result<JointValue, JointError> {
        let refused = || JointError::MotionValue {
            kind: self.kind(),
            got: Box::new(motion.clone()),
        };
        let length = |v: &Value| length_cell(v).ok_or_else(refused);
        let angle = |v: &Value| angle_cell(v).ok_or_else(refused);
        match self {
            Joint::Prismatic { .. } => Ok(JointValue::Scalar(length(motion)?)),
            Joint::Revolute { .. } => Ok(JointValue::Scalar(angle(motion)?)),
            Joint::Coupling { parent, .. } => parent.read_motion_arg(motion).map_err(|_| refused()),
            Joint::Fixed { .. } => motion.as_f64().map(JointValue::Scalar).ok_or_else(refused),
            Joint::Planar { .. } => match motion {
                Value::List(items) if items.len() == 3 => Ok(JointValue::Planar([
                    length(&items[0])?,
                    length(&items[1])?,
                    angle(&items[2])?,
                ])),
                _ => Err(refused()),
            },
            Joint::Cylindrical { .. } => match motion {
                Value::List(items) if items.len() == 2 => {
                    Ok(JointValue::Cyl([length(&items[0])?, angle(&items[1])?]))
                }
                _ => Err(refused()),
            },
            Joint::Spherical { .. } => orientation_cells(motion)
                .map(JointValue::Sphere)
                .ok_or_else(refused),
        }
    }

    /// `q` as this kind's `JointPosition` variant (C4), its payload fields in
    /// kinematic.ri declaration order.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "consumed by π #8844, free_values")
    )] // debt: task 8844
    pub(crate) fn encode_position(&self, q: &JointValue) -> Result<Value, JointError> {
        let kind = self.kind();
        let variant = kind
            .position_variant_name()
            .ok_or(JointError::NoPosition { kind })?;
        let fits = matches!(
            (self, q),
            (
                Joint::Prismatic { .. } | Joint::Revolute { .. },
                JointValue::Scalar(_)
            ) | (Joint::Cylindrical { .. }, JointValue::Cyl(_))
                | (Joint::Planar { .. }, JointValue::Planar(_))
                | (Joint::Spherical { .. }, JointValue::Sphere(_))
        );
        if !fits {
            return Err(JointError::MotionShape {
                kind,
                got: q.clone(),
            });
        }
        let mut cells = q.as_f64_slice();
        let payload = position_fields(kind)
            .iter()
            .map(|&(field, quantity)| {
                let (own, rest) = cells.split_at(quantity.width());
                cells = rest;
                (field.to_string(), quantity.encode(own))
            })
            .collect();
        Ok(Value::Enum {
            type_name: JOINT_POSITION_TYPE.to_string(),
            variant: variant.to_string(),
            payload,
        })
    }

    /// The motion value a `JointPosition` (C4) gives this joint. Payload
    /// fields are read by name, with the same component readers as
    /// [`Joint::read_motion_arg`].
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "consumed by λ #8839, bind decodes JointPosition")
    )] // debt: task 8839
    pub(crate) fn decode_position(&self, position: &Value) -> Result<JointValue, JointError> {
        let kind = self.kind();
        let expected = kind
            .position_variant_name()
            .ok_or(JointError::NoPosition { kind })?;
        let (variant, payload) = match position {
            Value::Enum {
                type_name,
                variant,
                payload,
            } if type_name == JOINT_POSITION_TYPE => (variant, payload),
            other => {
                return Err(JointError::NotAPosition {
                    kind,
                    got: Box::new(other.clone()),
                });
            }
        };
        if variant != expected {
            return Err(JointError::PositionVariant {
                kind,
                expected,
                got: variant.clone(),
            });
        }
        let mut cells = Vec::with_capacity(kind.storage_width());
        for &(field, quantity) in position_fields(kind) {
            let value = payload
                .iter()
                .find(|(name, _)| name == field)
                .map(|(_, value)| value)
                .ok_or(JointError::MissingPositionField { kind, field })?;
            let read = quantity
                .read(value)
                .ok_or_else(|| JointError::PositionFieldValue {
                    kind,
                    field,
                    got: Box::new(value.clone()),
                })?;
            cells.extend(read);
        }
        Ok(JointValue::from_slice(kind, &cells)
            .expect("position_fields covers exactly the kind's storage width"))
    }

    /// The joint's rigid-body Transform at motion value `q`: its motion, then
    /// its `origin` composed before it (`origin ∘ motion`).
    pub(crate) fn transform(&self, q: &JointValue) -> Result<Value, JointError> {
        let motion = self.motion_transform(q)?;
        match self.origin() {
            None => Ok(motion),
            Some(origin) => self.defined(compose_transforms(origin, &motion)),
        }
    }

    fn motion_transform(&self, q: &JointValue) -> Result<Value, JointError> {
        let kind = self.kind();
        let finite = |values: &[f64]| {
            if values.iter().all(|v| v.is_finite()) {
                Ok(())
            } else {
                Err(JointError::NonFinite { kind })
            }
        };
        match (self, q) {
            (Joint::Prismatic { axis, .. }, JointValue::Scalar(distance)) => {
                finite(&[*distance])?;
                Ok(rigid(
                    identity_rotation(),
                    scaled(axis.components(), *distance),
                ))
            }
            (Joint::Revolute { axis, .. }, JointValue::Scalar(theta)) => {
                finite(&[*theta])?;
                let [x, y, z] = axis.components();
                Ok(rigid(axis_angle_quaternion(x, y, z, *theta), [0.0; 3]))
            }
            (
                Joint::Coupling {
                    parent,
                    ratio,
                    offset,
                    ..
                },
                JointValue::Scalar(v),
            ) => {
                let coupled = ratio * v + offset;
                finite(&[*v, coupled])?;
                parent.transform(&JointValue::Scalar(coupled))
            }
            (Joint::Fixed { .. }, JointValue::Scalar(_)) => {
                Ok(rigid(identity_rotation(), [0.0; 3]))
            }
            (Joint::Planar { axis_x, axis_y, .. }, JointValue::Planar([x, y, theta])) => {
                finite(&[*x, *y, *theta])?;
                let [nx, ny, nz] = cross(axis_x.components(), axis_y.components());
                let t_x = rigid(identity_rotation(), scaled(axis_x.components(), *x));
                let t_y = rigid(identity_rotation(), scaled(axis_y.components(), *y));
                let t_theta = rigid(axis_angle_quaternion(nx, ny, nz, *theta), [0.0; 3]);
                let t_xy = self.defined(compose_transforms(&t_x, &t_y))?;
                self.defined(compose_transforms(&t_xy, &t_theta))
            }
            // Translation along n and rotation about n commute, so the result
            // is built directly as {R(n, θ), d·n} with no compose round-trip.
            (Joint::Cylindrical { axis, .. }, JointValue::Cyl([distance, theta])) => {
                finite(&[*distance, *theta])?;
                let [x, y, z] = axis.components();
                Ok(rigid(
                    axis_angle_quaternion(x, y, z, *theta),
                    scaled(axis.components(), *distance),
                ))
            }
            (Joint::Spherical { .. }, JointValue::Sphere([w, x, y, z])) => {
                let rotation =
                    normalize_quaternion(*w, *x, *y, *z).ok_or(JointError::NonFinite { kind })?;
                Ok(rigid(rotation, [0.0; 3]))
            }
            (_, other) => Err(JointError::MotionShape {
                kind,
                got: other.clone(),
            }),
        }
    }

    fn defined(&self, transform: Value) -> Result<Value, JointError> {
        if transform.is_undef() {
            Err(JointError::NonFinite { kind: self.kind() })
        } else {
            Ok(transform)
        }
    }

    /// The motion-subspace matrix S (Featherstone 2008 §5.1): one `[ω; v]`
    /// column per motion DOF, in the joint's motion-value order. Each column is
    /// given in the frame it is fixed in: a planar joint's two translations run
    /// along the axes of its base, and every other column is constant in the
    /// moving frame ([`Joint::moving_subspace`] gives them all there). A
    /// coupling's motion is derived from its parent, so it has no subspace of its
    /// own.
    pub(crate) fn motion_subspace(&self) -> Result<Vec<SpatialVector6>, JointError> {
        let angular = |a: [f64; 3]| SpatialVector6::from_angular_linear(a, [0.0; 3]);
        let linear = |l: [f64; 3]| SpatialVector6::from_angular_linear([0.0; 3], l);
        Ok(match self {
            Joint::Prismatic { axis, .. } => vec![linear(axis.components())],
            Joint::Revolute { axis, .. } => vec![angular(axis.components())],
            Joint::Coupling { .. } => {
                return Err(JointError::Unsupported {
                    kind: JointKind::Coupling,
                    operation: JointOperation::MotionSubspace,
                });
            }
            Joint::Fixed { .. } => Vec::new(),
            Joint::Cylindrical { axis, .. } => {
                vec![linear(axis.components()), angular(axis.components())]
            }
            Joint::Planar { axis_x, axis_y, .. } => vec![
                linear(axis_x.components()),
                linear(axis_y.components()),
                angular(cross(axis_x.components(), axis_y.components())),
            ],
            // Axis-isotropic: the body-frame basis, whose sign convention the
            // `spherical_analytic_jacobian_matches_transform_log_convention`
            // regression pins against `transform_log`.
            Joint::Spherical { .. } => vec![
                angular([1.0, 0.0, 0.0]),
                angular([0.0, 1.0, 0.0]),
                angular([0.0, 0.0, 1.0]),
            ],
        })
    }

    /// The motion subspace in the joint's moving frame. `base_to_moving` is the
    /// coordinate transform from the frame the motion starts from (the joint's
    /// `origin`) to the moving frame, and `q_dot` holds one velocity per motion
    /// DOF.
    pub(crate) fn moving_subspace(
        &self,
        base_to_moving: &SpatialTransform6,
        q_dot: &[f64],
    ) -> Result<MovingSubspace, JointError> {
        let mut columns = self.motion_subspace()?;
        let mut rates = vec![SpatialVector6::zero(); columns.len()];
        if let Joint::Planar { .. } = self {
            // Seen from the moving frame, the base turns the other way and takes
            // the two translation axes with it.
            let mut base_turn = SpatialVector6::zero();
            base_turn.axpy(-q_dot[2], &columns[2]);
            for (column, rate) in columns.iter_mut().zip(&mut rates).take(2) {
                *column = base_to_moving.apply(column);
                *rate = cross_m(&base_turn, column);
            }
        }
        Ok(MovingSubspace { columns, rates })
    }

    /// The joint's local analytic Jacobian columns (dpose/dq). They equal the
    /// motion subspace for every kind but a coupling, whose columns are its
    /// parent's scaled by the ratio.
    pub(crate) fn jacobian_columns(&self) -> Result<Vec<SpatialVector6>, JointError> {
        let Joint::Coupling { parent, ratio, .. } = self else {
            return self.motion_subspace();
        };
        parent
            .motion_subspace()?
            .into_iter()
            .map(|column| {
                let column = column.as_array().map(|c| ratio * c);
                if column.iter().all(|c| c.is_finite()) {
                    Ok(SpatialVector6::from_array(column))
                } else {
                    Err(JointError::NonFinite {
                        kind: JointKind::Coupling,
                    })
                }
            })
            .collect()
    }

    /// The midpoint of the joint's ranges in its motion-value shape: the cold
    /// Newton seed. A coupling's is its parent's, unscaled, because its free
    /// variable is the parent's motion; a spherical's is the identity, because
    /// `range_angle` bounds the rotation's magnitude, not its direction. `None`
    /// for a fixed joint, which has no free variable, and for a range with a
    /// non-finite bound.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "consumed by μ #8840, the one resolver ladder")
    )] // debt: task 8840
    pub(crate) fn midpoint(&self) -> Option<JointValue> {
        let mid = |range: &Range<f64>| {
            (range.start.is_finite() && range.end.is_finite())
                .then(|| (range.start + range.end) / 2.0)
        };
        let free_variable_owner = match self {
            Joint::Coupling { parent, .. } => parent.as_ref(),
            other => other,
        };
        match free_variable_owner {
            Joint::Prismatic { range, .. } | Joint::Revolute { range, .. } => {
                Some(JointValue::Scalar(mid(range)?))
            }
            // A parsed coupling's parent is never itself a coupling.
            Joint::Coupling { .. } | Joint::Fixed { .. } => None,
            Joint::Cylindrical {
                translation,
                rotation,
                ..
            } => Some(JointValue::Cyl([mid(translation)?, mid(rotation)?])),
            Joint::Planar {
                range_x,
                range_y,
                range_theta,
                ..
            } => Some(JointValue::Planar([
                mid(range_x)?,
                mid(range_y)?,
                mid(range_theta)?,
            ])),
            Joint::Spherical { .. } => Some(JointValue::Sphere([1.0, 0.0, 0.0, 0.0])),
        }
    }

    /// The generalized force `tau` (one entry per motion DOF) as the kind's
    /// `JointForceValue` variant (stdlib dynamics.ri). A coupling's force acts
    /// through its parent, so it has none of its own.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "consumed by σ #8847, dynamics on Joint")
    )] // debt: task 8847
    pub(crate) fn force_value(&self, tau: &[f64]) -> Result<Value, JointError> {
        let kind = self.kind();
        let shape = match self {
            // TORQUE carries an Angle⁻¹ slot (N·m/rad), deliberately distinct
            // from ENERGY, so it is never minted as a FORCE·LENGTH product.
            Joint::Revolute { .. } => {
                ForceShape::Magnitude("ScalarTorque", DimensionVector::TORQUE)
            }
            Joint::Prismatic { .. } => ForceShape::Magnitude("ScalarForce", DimensionVector::FORCE),
            Joint::Cylindrical { .. } => ForceShape::Components("CylForce"),
            Joint::Planar { .. } => ForceShape::Components("PlanarForce"),
            Joint::Spherical { .. } => ForceShape::Components("SphereForce"),
            Joint::Fixed { .. } => ForceShape::Zero("ZeroForce"),
            Joint::Coupling { .. } => {
                return Err(JointError::Unsupported {
                    kind,
                    operation: JointOperation::ForceValue,
                });
            }
        };
        let expected = kind.motion_dof();
        if tau.len() != expected {
            return Err(JointError::TauArity {
                kind,
                expected,
                got: tau.len(),
            });
        }
        let field = |name: &str, value: Value| vec![(name.to_string(), value)];
        Ok(match shape {
            ForceShape::Magnitude(type_name, dimension) => mint_registry_free_instance(
                type_name,
                field(
                    "magnitude",
                    Value::Scalar {
                        si_value: tau[0],
                        dimension,
                    },
                ),
            ),
            ForceShape::Components(type_name) => mint_registry_free_instance(
                type_name,
                field(
                    "components",
                    Value::List(tau.iter().map(|&t| Value::Real(t)).collect()),
                ),
            ),
            ForceShape::Zero(type_name) => mint_registry_free_instance(type_name, Vec::new()),
        })
    }
}

/// How a kind's `JointForceValue` variant carries its generalized force.
enum ForceShape {
    /// The single τ as a dimensioned `magnitude` Scalar.
    Magnitude(&'static str, DimensionVector),
    /// One dimensionless `components` cell per motion DOF.
    Components(&'static str),
    /// No τ at all.
    Zero(&'static str),
}

/// The operation a joint kind does not support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JointOperation {
    MotionSubspace,
    ForceValue,
}

impl fmt::Display for JointOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            JointOperation::MotionSubspace => "motion subspace",
            JointOperation::ForceValue => "generalized force value",
        })
    }
}

/// Why a joint operation failed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JointError {
    Parse(JointParseError),
    /// A raw motion argument that is not the joint's motion shape.
    MotionValue {
        kind: JointKind,
        got: Box<Value>,
    },
    /// A typed motion value whose shape is not the joint's.
    MotionShape {
        kind: JointKind,
        got: JointValue,
    },
    /// Only a fixed joint has a transform without a motion value.
    MissingMotion {
        kind: JointKind,
    },
    Unsupported {
        kind: JointKind,
        operation: JointOperation,
    },
    /// The motion produced a non-finite or degenerate result.
    NonFinite {
        kind: JointKind,
    },
    /// A generalized force whose length is not the joint's motion DOF.
    TauArity {
        kind: JointKind,
        expected: usize,
        got: usize,
    },
    /// The kind has no `JointPosition` variant (a coupling or a fixed joint).
    NoPosition {
        kind: JointKind,
    },
    /// A position that is not a `JointPosition` value.
    NotAPosition {
        kind: JointKind,
        got: Box<Value>,
    },
    /// Another kind's `JointPosition` variant.
    PositionVariant {
        kind: JointKind,
        expected: &'static str,
        got: String,
    },
    MissingPositionField {
        kind: JointKind,
        field: &'static str,
    },
    /// A `JointPosition` payload field of the wrong quantity.
    PositionFieldValue {
        kind: JointKind,
        field: &'static str,
        got: Box<Value>,
    },
}

impl From<JointParseError> for JointError {
    fn from(e: JointParseError) -> Self {
        JointError::Parse(e)
    }
}

impl fmt::Display for JointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JointError::Parse(e) => e.fmt(f),
            JointError::MotionValue { kind, got } => {
                write!(f, "{} joint cannot be driven by {got:?}", kind.as_str())
            }
            JointError::MotionShape { kind, got } => write!(
                f,
                "{} joint cannot be driven by the motion value {got:?}",
                kind.as_str()
            ),
            JointError::MissingMotion { kind } => {
                write!(f, "{} joint needs a motion value", kind.as_str())
            }
            JointError::Unsupported { kind, operation } => {
                write!(f, "{} joint has no {operation}", kind.as_str())
            }
            JointError::NonFinite { kind } => {
                write!(f, "{} joint motion is not finite", kind.as_str())
            }
            JointError::TauArity {
                kind,
                expected,
                got,
            } => write!(
                f,
                "{} joint takes {expected} generalized force components, got {got}",
                kind.as_str()
            ),
            JointError::NoPosition { kind } => {
                write!(f, "{} joint has no {JOINT_POSITION_TYPE}", kind.as_str())
            }
            JointError::NotAPosition { kind, got } => write!(
                f,
                "{} joint position must be a {JOINT_POSITION_TYPE}, got {got:?}",
                kind.as_str()
            ),
            JointError::PositionVariant {
                kind,
                expected,
                got,
            } => write!(
                f,
                "{} joint position must be {expected}, got {got}",
                kind.as_str()
            ),
            JointError::MissingPositionField { kind, field } => write!(
                f,
                "{} joint position is missing its `{field}` field",
                kind.as_str()
            ),
            JointError::PositionFieldValue { kind, field, got } => write!(
                f,
                "{} joint position `{field}` cannot be {got:?}",
                kind.as_str()
            ),
        }
    }
}

fn identity_rotation() -> Value {
    Value::Orientation {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    }
}

fn rigid(rotation: Value, translation: [f64; 3]) -> Value {
    Value::Transform {
        rotation: Box::new(rotation),
        translation: Box::new(Value::Vector(translation.map(Value::length).to_vec())),
    }
}

fn scaled(unit: [f64; 3], distance: f64) -> [f64; 3] {
    unit.map(|c| distance * c)
}

fn cross(u: [f64; 3], v: [f64; 3]) -> [f64; 3] {
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// The unit quaternion rotating by `theta` radians about the unit axis
/// `(nax, nay, naz)`, renormalised to absorb sin/cos drift; `Value::Undef`
/// only for non-finite inputs. Mirrors `orient_axis_angle`.
fn axis_angle_quaternion(nax: f64, nay: f64, naz: f64, theta: f64) -> Value {
    let half = theta / 2.0;
    let c = half.cos();
    let s = half.sin();
    normalize_quaternion(c, s * nax, s * nay, s * naz).unwrap_or(Value::Undef)
}

/// A LENGTH motion component in metres; a bare number is refused.
fn length_cell(value: &Value) -> Option<f64> {
    length_component(value).ok().flatten()
}

/// An ANGLE motion component in radians, or a bare number read as radians.
fn angle_cell(value: &Value) -> Option<f64> {
    trig_input(value)
}

/// A spherical motion value: a finite, non-zero Orientation as `[w, x, y, z]`.
fn orientation_cells(value: &Value) -> Option<[f64; 4]> {
    match value {
        Value::Orientation { w, x, y, z }
            if quaternion_is_finite(*w, *x, *y, *z)
                && normalize_quaternion(*w, *x, *y, *z).is_some() =>
        {
            Some([*w, *x, *y, *z])
        }
        _ => None,
    }
}

/// The kinematic.ri enum whose variants carry a driving joint's position (C4).
const JOINT_POSITION_TYPE: &str = "JointPosition";

/// The quantity a `JointPosition` payload field holds.
#[derive(Debug, Clone, Copy)]
enum PositionQuantity {
    Length,
    Angle,
    Orientation,
}

impl PositionQuantity {
    /// How many of the motion value's storage cells the field occupies.
    const fn width(self) -> usize {
        match self {
            PositionQuantity::Length | PositionQuantity::Angle => 1,
            PositionQuantity::Orientation => 4,
        }
    }

    /// The field's value for its `width` storage cells.
    fn encode(self, cells: &[f64]) -> Value {
        match self {
            PositionQuantity::Length => Value::length(cells[0]),
            PositionQuantity::Angle => Value::angle(cells[0]),
            PositionQuantity::Orientation => Value::Orientation {
                w: cells[0],
                x: cells[1],
                y: cells[2],
                z: cells[3],
            },
        }
    }

    /// The field's storage cells, or `None` when `value` is not this quantity.
    fn read(self, value: &Value) -> Option<Vec<f64>> {
        match self {
            PositionQuantity::Length => length_cell(value).map(|metres| vec![metres]),
            PositionQuantity::Angle => angle_cell(value).map(|radians| vec![radians]),
            PositionQuantity::Orientation => orientation_cells(value).map(Vec::from),
        }
    }
}

/// The payload fields of `kind`'s `JointPosition` variant in kinematic.ri
/// declaration order, which is also their order in the kind's [`JointValue`]
/// storage. Empty for a kind with no position variant.
fn position_fields(kind: JointKind) -> &'static [(&'static str, PositionQuantity)] {
    use PositionQuantity::{Angle, Length, Orientation};
    match kind {
        JointKind::Prismatic => &[("distance", Length)],
        JointKind::Revolute => &[("angle", Angle)],
        JointKind::Cylindrical => &[("distance", Length), ("angle", Angle)],
        JointKind::Planar => &[("x", Length), ("y", Length), ("angle", Angle)],
        JointKind::Spherical => &[("orientation", Orientation)],
        JointKind::Coupling | JointKind::Fixed => &[],
    }
}

/// The fields of one joint Map, read on behalf of its `kind` so every error
/// names the kind it was parsing.
struct Fields<'a> {
    map: &'a BTreeMap<Value, Value>,
    kind: JointKind,
}

impl<'a> Fields<'a> {
    fn get(&self, field: JointField) -> Result<&'a Value, JointParseError> {
        self.map
            .get(&field.map_key())
            .ok_or(JointParseError::MissingField {
                kind: self.kind,
                field,
            })
    }

    fn wrong_shape(&self, field: JointField, expected: FieldShape, got: &Value) -> JointParseError {
        JointParseError::WrongShape {
            kind: self.kind,
            field,
            expected,
            got: got.kind_name(),
        }
    }

    fn axis(&self, field: JointField) -> Result<UnitVec3, JointParseError> {
        let value = self.get(field)?;
        decode_direction(value).map_err(|_| self.wrong_shape(field, FieldShape::Direction, value))
    }

    /// A range with both bounds in `dimension`; finiteness is the consumer's
    /// concern (a midpoint seed needs it, a stored limit does not).
    fn range(
        &self,
        field: JointField,
        dimension: DimensionVector,
    ) -> Result<Range<f64>, JointParseError> {
        match self.get(field)? {
            Value::Range {
                lower: Some(lo),
                upper: Some(hi),
                ..
            } => Ok(self.bound(field, lo, dimension)?..self.bound(field, hi, dimension)?),
            Value::Range { .. } => Err(JointParseError::UnboundedRange {
                kind: self.kind,
                field,
            }),
            other => Err(self.wrong_shape(field, FieldShape::Range, other)),
        }
    }

    fn bound(
        &self,
        field: JointField,
        bound: &Value,
        dimension: DimensionVector,
    ) -> Result<f64, JointParseError> {
        match bound {
            Value::Scalar {
                si_value,
                dimension: got,
            } if *got == dimension => Ok(*si_value),
            other if other.dimension() != dimension => Err(JointParseError::WrongDimension {
                kind: self.kind,
                field,
                expected: dimension,
                got: other.dimension(),
            }),
            other => Err(self.wrong_shape(field, FieldShape::Scalar, other)),
        }
    }

    fn finite_real(&self, field: JointField) -> Result<f64, JointParseError> {
        match self.get(field)? {
            Value::Real(r) => self.finite(field, *r),
            other => Err(self.wrong_shape(field, FieldShape::Real, other)),
        }
    }

    fn finite_scalar(
        &self,
        field: JointField,
        dimension: DimensionVector,
    ) -> Result<f64, JointParseError> {
        match self.get(field)? {
            Value::Scalar {
                si_value,
                dimension: got,
            } if *got == dimension => self.finite(field, *si_value),
            Value::Scalar { dimension: got, .. } => Err(JointParseError::WrongDimension {
                kind: self.kind,
                field,
                expected: dimension,
                got: *got,
            }),
            other => Err(self.wrong_shape(field, FieldShape::Scalar, other)),
        }
    }

    fn finite(&self, field: JointField, value: f64) -> Result<f64, JointParseError> {
        if value.is_finite() {
            Ok(value)
        } else {
            Err(JointParseError::NonFinite {
                kind: self.kind,
                field,
                value,
            })
        }
    }

    /// The `origin` Transform, when present: a finite, normalizable rotation and
    /// three finite LENGTH translation components, so composing it before the
    /// joint's motion cannot fail.
    fn origin(&self) -> Result<Option<Value>, JointParseError> {
        let Some(origin) = self.map.get(&JointField::Origin.map_key()) else {
            return Ok(None);
        };
        let Value::Transform {
            rotation,
            translation,
        } = origin
        else {
            return Err(self.wrong_shape(JointField::Origin, FieldShape::Transform, origin));
        };
        let rotation_ok = matches!(
            rotation.as_ref(),
            Value::Orientation { w, x, y, z } if normalize_quaternion(*w, *x, *y, *z).is_some()
        );
        if !rotation_ok {
            return Err(JointParseError::OriginRotation { kind: self.kind });
        }
        let translation_ok = matches!(
            translation.as_ref(),
            Value::Vector(components) if read_length3(components).is_some()
        );
        if !translation_ok {
            return Err(JointParseError::OriginTranslation { kind: self.kind });
        }
        Ok(Some(origin.clone()))
    }
}

/// Validates `comps` as a 3-element slice of finite LENGTH [`Value::Scalar`]s and
/// returns their SI values in metres.  Returns `None` on any mismatch.
///
/// Shared by the parsed origin's translation and both arms of the pivot lift in
/// the parent module, so the LENGTH-and-finiteness discipline is defined once.
pub(super) fn read_length3(comps: &[Value]) -> Option<[f64; 3]> {
    if comps.len() != 3 {
        return None;
    }
    let mut vals = [0.0f64; 3];
    for (i, comp) in comps.iter().enumerate() {
        match comp {
            Value::Scalar {
                si_value,
                dimension,
            } if *dimension == DimensionVector::LENGTH => {
                if !si_value.is_finite() {
                    return None;
                }
                vals[i] = *si_value;
            }
            _ => return None,
        }
    }
    Some(vals)
}

#[cfg(test)]
mod tests;
