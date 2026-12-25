//! The analytic attributes that travel beside a datum, so a cylinder's axis
//! keeps its radius (docs/prds/v0_6/geometry-algebra-solver-unification.md
//! §7.1 "Attributes, not kinds").

use std::fmt;

use crate::geometry_id::{EdgeCurveKind, FaceSurfaceKind};

/// The surface or curve form a datum came from: a face's [`FaceSurfaceKind`] or
/// an edge's [`EdgeCurveKind`]. Both vocabularies name an `Other`, so the form
/// keeps which one it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DatumForm {
    Surface(FaceSurfaceKind),
    Curve(EdgeCurveKind),
}

/// The kind's canonical name, the one its `try_from_str` decodes.
impl fmt::Display for DatumForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DatumForm::Surface(k) => k.name(),
            DatumForm::Curve(k) => k.name(),
        })
    }
}

/// The analytic attributes of a datum's source surface or curve.
///
/// Lengths are SI metres and the semi-angle is radians. `apex` is a point in
/// the datum's own frame and is posed with it. A `None` scalar means the source
/// has no such attribute, or that sources merged into one datum disagreed on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DatumAttrs {
    pub form: DatumForm,
    pub radius: Option<f64>,
    pub semi_angle: Option<f64>,
    pub apex: Option<[f64; 3]>,
    pub minor_radius: Option<f64>,
}

impl DatumAttrs {
    /// The attributes of a `form` that carries no scalars.
    pub const fn of(form: DatumForm) -> Self {
        DatumAttrs {
            form,
            radius: None,
            semi_angle: None,
            apex: None,
            minor_radius: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry_id::{EdgeCurveKind, FaceSurfaceKind};

    #[test]
    fn of_carries_the_form_and_no_scalars() {
        let form = DatumForm::Surface(FaceSurfaceKind::Cylinder);
        let attrs = DatumAttrs::of(form);
        assert_eq!(attrs.form, form);
        assert_eq!(attrs.radius, None);
        assert_eq!(attrs.semi_angle, None);
        assert_eq!(attrs.apex, None);
        assert_eq!(attrs.minor_radius, None);
    }

    #[test]
    fn display_prints_the_kind_canonical_name() {
        assert_eq!(
            DatumForm::Surface(FaceSurfaceKind::Torus).to_string(),
            "Torus"
        );
        assert_eq!(
            DatumForm::Curve(EdgeCurveKind::Ellipse).to_string(),
            "Ellipse"
        );
    }

    #[test]
    fn display_name_is_accepted_by_the_kind_try_from_str() {
        for k in FaceSurfaceKind::ALL {
            let name = DatumForm::Surface(k).to_string();
            assert_eq!(FaceSurfaceKind::try_from_str(&name), Ok(k));
        }
        for k in EdgeCurveKind::ALL {
            let name = DatumForm::Curve(k).to_string();
            assert_eq!(EdgeCurveKind::try_from_str(&name), Ok(k));
        }
    }
}
