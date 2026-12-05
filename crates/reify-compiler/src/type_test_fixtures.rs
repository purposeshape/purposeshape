//! Shorthand `Type` constructors shared by the type-checking modules' unit tests.

use reify_core::{DimensionVector, Type};

pub(crate) fn length_ty() -> Type {
    Type::Scalar {
        dimension: DimensionVector::LENGTH,
    }
}

pub(crate) fn mass_ty() -> Type {
    Type::Scalar {
        dimension: DimensionVector::MASS,
    }
}

pub(crate) fn tp(name: &str) -> Type {
    Type::TypeParam(name.to_string())
}
