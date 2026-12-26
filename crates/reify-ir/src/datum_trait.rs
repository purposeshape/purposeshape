//! The stdlib traits that bound a feature by the radius-carrying datum it
//! projects (`crates/reify-compiler/stdlib/geometry_traits.ri`); conformance
//! is verified on the feature's datum bundle at resolve time.

use reify_core::Type;

use crate::datum_attrs::DatumForm;
use crate::datum_projection::FeatureDatumMember;
use crate::geometry_id::FaceSurfaceKind;

/// A datum-bearing feature trait: the feature projects one datum whose source
/// surface carries a radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DatumTrait {
    /// `CylindricalFeature`: one cylinder axis and its radius.
    Cylindrical,
    /// `SphericalFeature`: one sphere centre and its radius.
    Spherical,
}

impl DatumTrait {
    pub const ALL: [DatumTrait; 2] = [DatumTrait::Cylindrical, DatumTrait::Spherical];

    /// The trait's stdlib name, the one Rust spelling of it.
    pub const fn name(self) -> &'static str {
        match self {
            DatumTrait::Cylindrical => "CylindricalFeature",
            DatumTrait::Spherical => "SphericalFeature",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// The datum trait a type names: a `TraitObject` with a datum-trait name.
    pub fn of_type(ty: &Type) -> Option<Self> {
        match ty {
            Type::TraitObject(name) => Self::from_name(name),
            _ => None,
        }
    }

    /// The feature datum a conforming feature projects uniquely.
    pub const fn projection(self) -> FeatureDatumMember {
        match self {
            DatumTrait::Cylindrical => FeatureDatumMember::Axis,
            DatumTrait::Spherical => FeatureDatumMember::Point,
        }
    }

    /// Whether a datum of `form` can witness this trait.
    pub fn accepts(self, form: DatumForm) -> bool {
        let surface = match self {
            DatumTrait::Cylindrical => FaceSurfaceKind::Cylinder,
            DatumTrait::Spherical => FaceSurfaceKind::Sphere,
        };
        form == DatumForm::Surface(surface)
    }
}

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
