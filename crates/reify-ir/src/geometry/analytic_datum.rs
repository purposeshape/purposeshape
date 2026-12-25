//! What the kernel knows about one face's or edge's analytic geometry, and the
//! transitional `Value` wire that carries it across `GeometryKernel::query`.

use std::collections::BTreeMap;
use std::fmt;

use reify_core::dimension::DimensionVector;

use crate::datum_attrs::DatumForm;
use crate::direction::UnitVec3;
use crate::geometry_id::{EdgeCurveKind, FaceSurfaceKind};
use crate::value::Value;

/// What the kernel knows about one face's or edge's analytic geometry, typed per
/// OCCT family: the answer to
/// [`GeometryQuery::FaceAnalyticDatum`](crate::geometry::GeometryQuery::FaceAnalyticDatum)
/// and [`GeometryQuery::EdgeAnalyticDatum`](crate::geometry::GeometryQuery::EdgeAnalyticDatum).
/// It is the planned `QueryReply::Datum(AnalyticDatum)` of
/// docs/prds/v0_6/kernel-interface-typed-seam.md §4.4.
///
/// Points are kernel coordinates in SI metres and angles are radians. A form
/// with no family here is `Unparameterized`: the kernel names it and carries no
/// geometry. Mapping a family onto the datum lattice is the consumer's job, not
/// the kernel's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnalyticDatum {
    /// A planar face: a point on the plane and its unit normal.
    Plane { origin: [f64; 3], normal: UnitVec3 },
    /// A cylindrical face: a point on its axis, the axis direction and the radius.
    Cylinder {
        origin: [f64; 3],
        axis: UnitVec3,
        radius: f64,
    },
    /// A conical face: the reference point on its axis, the axis direction, the
    /// semi-angle and the apex point.
    Cone {
        origin: [f64; 3],
        axis: UnitVec3,
        semi_angle: f64,
        apex: [f64; 3],
    },
    /// A spherical face: its centre and radius.
    Sphere { centre: [f64; 3], radius: f64 },
    /// A toroidal face: its centre, its axis direction, and the major and minor
    /// radii.
    Torus {
        origin: [f64; 3],
        axis: UnitVec3,
        major_radius: f64,
        minor_radius: f64,
    },
    /// A straight edge: a point on the line and its direction.
    Line {
        origin: [f64; 3],
        direction: UnitVec3,
    },
    /// A circular edge: its centre, the circle's axis direction and the radius.
    Circle {
        centre: [f64; 3],
        axis: UnitVec3,
        radius: f64,
    },
    /// An elliptical edge: its centre, its axis direction, and the major and
    /// minor radii.
    Ellipse {
        centre: [f64; 3],
        axis: UnitVec3,
        major_radius: f64,
        minor_radius: f64,
    },
    /// A form with no family above, named and carrying no geometry. Build it
    /// with [`AnalyticDatum::unparameterized`], which refuses a form that has a
    /// family.
    Unparameterized(DatumForm),
}

impl AnalyticDatum {
    /// The surface or curve form this datum came from.
    pub fn form(&self) -> DatumForm {
        match self {
            AnalyticDatum::Plane { .. } => DatumForm::Surface(FaceSurfaceKind::Plane),
            AnalyticDatum::Cylinder { .. } => DatumForm::Surface(FaceSurfaceKind::Cylinder),
            AnalyticDatum::Cone { .. } => DatumForm::Surface(FaceSurfaceKind::Cone),
            AnalyticDatum::Sphere { .. } => DatumForm::Surface(FaceSurfaceKind::Sphere),
            AnalyticDatum::Torus { .. } => DatumForm::Surface(FaceSurfaceKind::Torus),
            AnalyticDatum::Line { .. } => DatumForm::Curve(EdgeCurveKind::Line),
            AnalyticDatum::Circle { .. } => DatumForm::Curve(EdgeCurveKind::Circle),
            AnalyticDatum::Ellipse { .. } => DatumForm::Curve(EdgeCurveKind::Ellipse),
            AnalyticDatum::Unparameterized(form) => *form,
        }
    }

    /// `Unparameterized(form)`, or `None` when `form` has a family of its own.
    pub fn unparameterized(form: DatumForm) -> Option<Self> {
        (!has_family(form)).then_some(AnalyticDatum::Unparameterized(form))
    }

    /// Encode as the transitional wire record `GeometryKernel::query` returns,
    /// until η₅ #8978 types the reply. [`AnalyticDatum::from_wire`] inverts it.
    pub fn to_wire(&self) -> Value {
        let point = |p: [f64; 3]| Value::Point(p.map(Value::length).to_vec());
        let fields: Vec<(&str, Value)> = match *self {
            AnalyticDatum::Plane { origin, normal } => {
                vec![(ORIGIN, point(origin)), (NORMAL, Value::Direction(normal))]
            }
            AnalyticDatum::Cylinder {
                origin,
                axis,
                radius,
            } => vec![
                (ORIGIN, point(origin)),
                (AXIS, Value::Direction(axis)),
                (RADIUS, Value::length(radius)),
            ],
            AnalyticDatum::Cone {
                origin,
                axis,
                semi_angle,
                apex,
            } => vec![
                (ORIGIN, point(origin)),
                (AXIS, Value::Direction(axis)),
                (SEMI_ANGLE, Value::angle(semi_angle)),
                (APEX, point(apex)),
            ],
            AnalyticDatum::Sphere { centre, radius } => {
                vec![(CENTRE, point(centre)), (RADIUS, Value::length(radius))]
            }
            AnalyticDatum::Torus {
                origin,
                axis,
                major_radius,
                minor_radius,
            } => vec![
                (ORIGIN, point(origin)),
                (AXIS, Value::Direction(axis)),
                (MAJOR_RADIUS, Value::length(major_radius)),
                (MINOR_RADIUS, Value::length(minor_radius)),
            ],
            AnalyticDatum::Line { origin, direction } => {
                vec![
                    (ORIGIN, point(origin)),
                    (DIRECTION, Value::Direction(direction)),
                ]
            }
            AnalyticDatum::Circle {
                centre,
                axis,
                radius,
            } => vec![
                (CENTRE, point(centre)),
                (AXIS, Value::Direction(axis)),
                (RADIUS, Value::length(radius)),
            ],
            AnalyticDatum::Ellipse {
                centre,
                axis,
                major_radius,
                minor_radius,
            } => vec![
                (CENTRE, point(centre)),
                (AXIS, Value::Direction(axis)),
                (MAJOR_RADIUS, Value::length(major_radius)),
                (MINOR_RADIUS, Value::length(minor_radius)),
            ],
            AnalyticDatum::Unparameterized(_) => vec![],
        };
        let form = match self.form() {
            DatumForm::Surface(k) => (SURFACE_FORM, k.index()),
            DatumForm::Curve(k) => (CURVE_FORM, k.index()),
        };
        let form = (form.0, Value::Int(i64::from(form.1)));
        Value::Map(
            std::iter::once(form)
                .chain(fields)
                .map(|(field, v)| (key(field), v))
                .collect(),
        )
    }

    /// Decode the wire record [`AnalyticDatum::to_wire`] emits. Refuses
    /// anything else, naming the offending field and what it found.
    pub fn from_wire(wire: &Value) -> Result<Self, AnalyticDatumWireError> {
        let Value::Map(record) = wire else {
            return Err(AnalyticDatumWireError::NotARecord {
                found: Box::new(wire.clone()),
            });
        };
        let form = read_form(record)?;
        let r = Reader { record, form };
        use EdgeCurveKind as C;
        use FaceSurfaceKind as S;
        Ok(match form {
            DatumForm::Surface(S::Plane) => AnalyticDatum::Plane {
                origin: r.point(ORIGIN)?,
                normal: r.direction(NORMAL)?,
            },
            DatumForm::Surface(S::Cylinder) => AnalyticDatum::Cylinder {
                origin: r.point(ORIGIN)?,
                axis: r.direction(AXIS)?,
                radius: r.length(RADIUS)?,
            },
            DatumForm::Surface(S::Cone) => AnalyticDatum::Cone {
                origin: r.point(ORIGIN)?,
                axis: r.direction(AXIS)?,
                semi_angle: r.angle(SEMI_ANGLE)?,
                apex: r.point(APEX)?,
            },
            DatumForm::Surface(S::Sphere) => AnalyticDatum::Sphere {
                centre: r.point(CENTRE)?,
                radius: r.length(RADIUS)?,
            },
            DatumForm::Surface(S::Torus) => AnalyticDatum::Torus {
                origin: r.point(ORIGIN)?,
                axis: r.direction(AXIS)?,
                major_radius: r.length(MAJOR_RADIUS)?,
                minor_radius: r.length(MINOR_RADIUS)?,
            },
            DatumForm::Curve(C::Line) => AnalyticDatum::Line {
                origin: r.point(ORIGIN)?,
                direction: r.direction(DIRECTION)?,
            },
            DatumForm::Curve(C::Circle) => AnalyticDatum::Circle {
                centre: r.point(CENTRE)?,
                axis: r.direction(AXIS)?,
                radius: r.length(RADIUS)?,
            },
            DatumForm::Curve(C::Ellipse) => AnalyticDatum::Ellipse {
                centre: r.point(CENTRE)?,
                axis: r.direction(AXIS)?,
                major_radius: r.length(MAJOR_RADIUS)?,
                minor_radius: r.length(MINOR_RADIUS)?,
            },
            DatumForm::Surface(
                S::BezierSurface | S::BSplineSurface | S::OffsetSurface | S::Other,
            )
            | DatumForm::Curve(
                C::Hyperbola
                | C::Parabola
                | C::BezierCurve
                | C::BSplineCurve
                | C::OffsetCurve
                | C::Other,
            ) => AnalyticDatum::Unparameterized(form),
        })
    }
}

/// Whether `form` has a family of its own in [`AnalyticDatum`].
fn has_family(form: DatumForm) -> bool {
    use EdgeCurveKind as C;
    use FaceSurfaceKind as S;
    match form {
        DatumForm::Surface(S::Plane | S::Cylinder | S::Cone | S::Sphere | S::Torus)
        | DatumForm::Curve(C::Line | C::Circle | C::Ellipse) => true,
        DatumForm::Surface(S::BezierSurface | S::BSplineSurface | S::OffsetSurface | S::Other)
        | DatumForm::Curve(
            C::Hyperbola
            | C::Parabola
            | C::BezierCurve
            | C::BSplineCurve
            | C::OffsetCurve
            | C::Other,
        ) => false,
    }
}

/// Why a `Value` is not an [`AnalyticDatum`] wire record.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalyticDatumWireError {
    /// The value is not a record at all.
    NotARecord { found: Box<Value> },
    /// The record names no form, or both a surface and a curve form.
    NoSingleForm,
    /// A form field holds something other than an in-range kind index.
    BadForm {
        field: &'static str,
        found: Box<Value>,
    },
    /// The form's family needs `field`, and the record has none.
    MissingField {
        form: DatumForm,
        field: &'static str,
    },
    /// `field` holds something other than the `expected` shape.
    WrongField {
        form: DatumForm,
        field: &'static str,
        expected: &'static str,
        found: Box<Value>,
    },
}

impl fmt::Display for AnalyticDatumWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnalyticDatumWireError::NotARecord { found } => write!(
                f,
                "analytic-datum wire: expected a record, found a {}: {found}",
                found.kind_name()
            ),
            AnalyticDatumWireError::NoSingleForm => write!(
                f,
                "analytic-datum wire: the record must name exactly one of \
                 `{SURFACE_FORM}` and `{CURVE_FORM}`"
            ),
            AnalyticDatumWireError::BadForm { field, found } => write!(
                f,
                "analytic-datum wire: `{field}` must be a kind index, found {found}"
            ),
            AnalyticDatumWireError::MissingField { form, field } => write!(
                f,
                "analytic-datum wire: the {form} record has no `{field}` field"
            ),
            AnalyticDatumWireError::WrongField {
                form,
                field,
                expected,
                found,
            } => write!(
                f,
                "analytic-datum wire: the {form} record's `{field}` must be {expected}, \
                 found {found}"
            ),
        }
    }
}

impl std::error::Error for AnalyticDatumWireError {}

// The wire keys. They never leave this module.
const SURFACE_FORM: &str = "surface_form";
const CURVE_FORM: &str = "curve_form";
const ORIGIN: &str = "origin";
const CENTRE: &str = "centre";
const APEX: &str = "apex";
const NORMAL: &str = "normal";
const AXIS: &str = "axis";
const DIRECTION: &str = "direction";
const RADIUS: &str = "radius";
const MAJOR_RADIUS: &str = "major_radius";
const MINOR_RADIUS: &str = "minor_radius";
const SEMI_ANGLE: &str = "semi_angle";

fn key(field: &str) -> Value {
    Value::String(field.to_string())
}

fn read_form(record: &BTreeMap<Value, Value>) -> Result<DatumForm, AnalyticDatumWireError> {
    let index = |field: &'static str, v: &Value| {
        match v {
            Value::Int(i) => usize::try_from(*i).ok(),
            _ => None,
        }
        .ok_or_else(|| AnalyticDatumWireError::BadForm {
            field,
            found: Box::new(v.clone()),
        })
    };
    let bad = |field: &'static str, v: &Value| AnalyticDatumWireError::BadForm {
        field,
        found: Box::new(v.clone()),
    };
    match (record.get(&key(SURFACE_FORM)), record.get(&key(CURVE_FORM))) {
        (Some(v), None) => FaceSurfaceKind::ALL
            .get(index(SURFACE_FORM, v)?)
            .map(|k| DatumForm::Surface(*k))
            .ok_or_else(|| bad(SURFACE_FORM, v)),
        (None, Some(v)) => EdgeCurveKind::ALL
            .get(index(CURVE_FORM, v)?)
            .map(|k| DatumForm::Curve(*k))
            .ok_or_else(|| bad(CURVE_FORM, v)),
        _ => Err(AnalyticDatumWireError::NoSingleForm),
    }
}

/// Typed field reads over one record of a known form.
struct Reader<'a> {
    record: &'a BTreeMap<Value, Value>,
    form: DatumForm,
}

impl Reader<'_> {
    fn field(&self, field: &'static str) -> Result<&Value, AnalyticDatumWireError> {
        self.record
            .get(&key(field))
            .ok_or(AnalyticDatumWireError::MissingField {
                form: self.form,
                field,
            })
    }

    fn wrong(
        &self,
        field: &'static str,
        expected: &'static str,
        found: &Value,
    ) -> AnalyticDatumWireError {
        AnalyticDatumWireError::WrongField {
            form: self.form,
            field,
            expected,
            found: Box::new(found.clone()),
        }
    }

    fn length(&self, field: &'static str) -> Result<f64, AnalyticDatumWireError> {
        let v = self.field(field)?;
        finite_scalar(v, DimensionVector::LENGTH)
            .ok_or_else(|| self.wrong(field, "a finite Length", v))
    }

    fn angle(&self, field: &'static str) -> Result<f64, AnalyticDatumWireError> {
        let v = self.field(field)?;
        finite_scalar(v, DimensionVector::ANGLE)
            .ok_or_else(|| self.wrong(field, "a finite Angle", v))
    }

    fn point(&self, field: &'static str) -> Result<[f64; 3], AnalyticDatumWireError> {
        let v = self.field(field)?;
        let coords = match v {
            Value::Point(c) if c.len() == 3 => c
                .iter()
                .map(|c| finite_scalar(c, DimensionVector::LENGTH))
                .collect::<Option<Vec<f64>>>(),
            _ => None,
        };
        coords
            .map(|c| [c[0], c[1], c[2]])
            .ok_or_else(|| self.wrong(field, "a Point of three finite Lengths", v))
    }

    fn direction(&self, field: &'static str) -> Result<UnitVec3, AnalyticDatumWireError> {
        match self.field(field)? {
            Value::Direction(u) => Ok(*u),
            other => Err(self.wrong(field, "a unit Direction", other)),
        }
    }
}

/// The SI value of a finite scalar of dimension `dim`.
fn finite_scalar(v: &Value, dim: DimensionVector) -> Option<f64> {
    match v {
        Value::Scalar {
            si_value,
            dimension,
        } if *dimension == dim && si_value.is_finite() => Some(*si_value),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
