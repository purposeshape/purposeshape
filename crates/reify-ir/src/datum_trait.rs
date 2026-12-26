pub enum DatumTrait {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datum_attrs::DatumForm;
    use crate::datum_projection::FeatureDatumMember;
    use crate::geometry_id::{EdgeCurveKind, FaceSurfaceKind};
    use reify_core::Type;

    #[test]
    fn every_trait_round_trips_through_its_stdlib_name() {
        for t in DatumTrait::ALL {
            assert_eq!(DatumTrait::from_name(t.name()), Some(t));
        }
        assert_eq!(DatumTrait::Cylindrical.name(), "CylindricalFeature");
        assert_eq!(DatumTrait::Spherical.name(), "SphericalFeature");
    }

    #[test]
    fn the_joint_structure_names_and_other_traits_are_not_datum_traits() {
        assert_eq!(DatumTrait::from_name("Cylindrical"), None);
        assert_eq!(DatumTrait::from_name("Spherical"), None);
        assert_eq!(DatumTrait::from_name("Bounded"), None);
        assert_eq!(DatumTrait::from_name("HasRadius"), None);
    }

    #[test]
    fn of_type_reads_only_a_trait_object_with_a_datum_trait_name() {
        assert_eq!(
            DatumTrait::of_type(&Type::TraitObject("CylindricalFeature".into())),
            Some(DatumTrait::Cylindrical)
        );
        assert_eq!(
            DatumTrait::of_type(&Type::TraitObject("SphericalFeature".into())),
            Some(DatumTrait::Spherical)
        );
        assert_eq!(
            DatumTrait::of_type(&Type::StructureRef("CylindricalFeature".into())),
            None
        );
        assert_eq!(DatumTrait::of_type(&Type::Axis), None);
        assert_eq!(
            DatumTrait::of_type(&Type::TraitObject("HasRadius".into())),
            None
        );
    }

    #[test]
    fn projection_is_the_datum_the_trait_bounds() {
        assert_eq!(
            DatumTrait::Cylindrical.projection(),
            FeatureDatumMember::Axis
        );
        assert_eq!(
            DatumTrait::Spherical.projection(),
            FeatureDatumMember::Point
        );
    }

    #[test]
    fn accepts_only_the_trait_own_surface_form() {
        let forms = FaceSurfaceKind::ALL
            .into_iter()
            .map(DatumForm::Surface)
            .chain(EdgeCurveKind::ALL.into_iter().map(DatumForm::Curve));
        for form in forms {
            assert_eq!(
                DatumTrait::Cylindrical.accepts(form),
                form == DatumForm::Surface(FaceSurfaceKind::Cylinder),
                "Cylindrical on {form}"
            );
            assert_eq!(
                DatumTrait::Spherical.accepts(form),
                form == DatumForm::Surface(FaceSurfaceKind::Sphere),
                "Spherical on {form}"
            );
        }
        assert!(!DatumTrait::Cylindrical.accepts(DatumForm::Curve(EdgeCurveKind::Circle)));
        assert!(!DatumTrait::Cylindrical.accepts(DatumForm::Surface(FaceSurfaceKind::Cone)));
    }
}
