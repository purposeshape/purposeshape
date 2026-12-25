//! The analytic attributes that travel beside a datum, so a cylinder's axis
//! keeps its radius (docs/prds/v0_6/geometry-algebra-solver-unification.md
//! §7.1 "Attributes, not kinds").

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
        assert_eq!(DatumForm::Curve(EdgeCurveKind::Ellipse).to_string(), "Ellipse");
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
