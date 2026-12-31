//! Renders a resolved type's physical dimension as base dimensions in words,
//! for the doc model's Dimension column.

use reify_core::{DimensionVector, Rational, Type};

/// Each base dimension's word, keyed by reify-core's basis vector so the slot
/// order is reify-core's own.
const BASE_DIMENSION_WORDS: [(DimensionVector, &str); 10] = [
    (DimensionVector::LENGTH, "length"),
    (DimensionVector::MASS, "mass"),
    (DimensionVector::TIME, "time"),
    (DimensionVector::CURRENT, "current"),
    (DimensionVector::TEMPERATURE, "temperature"),
    (DimensionVector::AMOUNT_OF_SUBSTANCE, "amount of substance"),
    (DimensionVector::LUMINOUS_INTENSITY, "luminous intensity"),
    (DimensionVector::ANGLE, "angle"),
    (DimensionVector::SOLID_ANGLE, "solid angle"),
    (DimensionVector::MONEY, "money"),
];

/// `ty`'s dimension in words (e.g. `"length · mass / time^2"`), taken from a
/// scalar, from the quantity a Point/Vector/Tensor/Matrix/Complex is
/// parameterised by, or from the element of an Option/List/Set/Range. `None`
/// for any other type.
pub(crate) fn dimension_of(ty: &Type) -> Option<String> {
    match ty {
        Type::Scalar { dimension } => Some(in_words(dimension)),
        Type::Point { quantity, .. }
        | Type::Vector { quantity, .. }
        | Type::Tensor { quantity, .. }
        | Type::Matrix { quantity, .. }
        | Type::Complex(quantity) => dimension_of(quantity),
        Type::Option(element) | Type::List(element) | Type::Set(element) | Type::Range(element) => {
            dimension_of(element)
        }
        // Two type slots, so no single dimension.
        Type::Map(..) | Type::Field { .. } => None,
        // Fixed-structure geometry: its parts carry different dimensions.
        Type::Frame(_)
        | Type::Transform(_)
        | Type::AffineMap(_)
        | Type::Plane
        | Type::Axis
        | Type::Direction
        | Type::Orientation(_)
        | Type::BoundingBox => None,
        Type::Bool
        | Type::Int
        | Type::String
        | Type::Enum(_)
        | Type::Keyed(_)
        | Type::Function { .. }
        | Type::TypeParam(_)
        | Type::StructureRef(_)
        | Type::TraitObject(_)
        | Type::Geometry
        | Type::Feature
        | Type::ScalarParam(_)
        | Type::Error
        | Type::Selector(_)
        | Type::AnySelector
        | Type::Union(_)
        | Type::Relation
        | Type::Applied { .. }
        | Type::Projection { .. } => None,
    }
}

/// Positive-exponent bases, then ` / ` and the negative-exponent bases, each
/// group joined by ` · ` in [`BASE_DIMENSION_WORDS`] order.  A denominator of
/// more than one factor, and a fractional exponent, are parenthesised (e.g.
/// `"mass / (length^(1/2) · time^2)"`), as ISO 80000-1 requires of a solidus.
fn in_words(dimension: &DimensionVector) -> String {
    let mut numerator = Vec::new();
    let mut denominator = Vec::new();
    for (basis, word) in BASE_DIMENSION_WORDS {
        let exponent = exponent_on(dimension, &basis);
        if exponent.is_zero() {
            continue;
        }
        if exponent.num() > 0 {
            numerator.push(power(word, exponent));
        } else {
            denominator.push(power(word, -exponent));
        }
    }
    if numerator.is_empty() && denominator.is_empty() {
        return "dimensionless".to_string();
    }
    let above = if numerator.is_empty() {
        "1".to_string()
    } else {
        numerator.join(" · ")
    };
    match denominator.as_slice() {
        [] => above,
        [single] => format!("{above} / {single}"),
        several => format!("{above} / ({})", several.join(" · ")),
    }
}

fn exponent_on(dimension: &DimensionVector, basis: &DimensionVector) -> Rational {
    let slot = basis
        .0
        .iter()
        .position(|r| *r == Rational::ONE)
        .expect("a basis vector has one unit slot");
    dimension.0[slot]
}

fn power(word: &str, exponent: Rational) -> String {
    if exponent == Rational::ONE {
        word.to_string()
    } else if exponent.is_integer() {
        format!("{word}^{exponent}")
    } else {
        format!("{word}^({exponent})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::{DimensionVector, Rational, Type};

    fn scalar(dimension: DimensionVector) -> Type {
        Type::Scalar { dimension }
    }

    fn rendered(ty: &Type) -> Option<String> {
        dimension_of(ty)
    }

    #[test]
    fn a_scalar_renders_numerator_then_denominator_base_dimensions() {
        assert_eq!(
            rendered(&scalar(DimensionVector::LENGTH)).as_deref(),
            Some("length")
        );
        assert_eq!(
            rendered(&scalar(DimensionVector::FORCE)).as_deref(),
            Some("length · mass / time^2")
        );
        assert_eq!(
            rendered(&scalar(DimensionVector::VELOCITY)).as_deref(),
            Some("length / time")
        );
        assert_eq!(
            rendered(&scalar(DimensionVector::FREQUENCY)).as_deref(),
            Some("1 / time")
        );
    }

    #[test]
    fn a_dimensionless_scalar_says_so() {
        assert_eq!(
            rendered(&Type::dimensionless_scalar()).as_deref(),
            Some("dimensionless")
        );
    }

    #[test]
    fn a_multi_factor_denominator_is_parenthesised() {
        assert_eq!(
            rendered(&scalar(DimensionVector::PRESSURE)).as_deref(),
            Some("mass / (length · time^2)")
        );
    }

    #[test]
    fn a_rational_exponent_is_parenthesised() {
        let half = Rational::new(1, 2);
        assert_eq!(
            rendered(&scalar(DimensionVector::FRACTURE_TOUGHNESS)),
            Some(format!("mass / (length^({half}) · time^2)"))
        );
        assert_eq!(half.to_string(), "1/2");
    }

    #[test]
    fn a_quantity_wrapper_renders_its_quantity() {
        let length = || Box::new(scalar(DimensionVector::LENGTH));
        let wrapped = [
            Type::Point {
                n: 3,
                quantity: length(),
            },
            Type::Vector {
                n: 3,
                quantity: length(),
            },
            Type::Tensor {
                rank: 2,
                n: 3,
                quantity: length(),
            },
            Type::Complex(length()),
            Type::Matrix {
                m: 3,
                n: 2,
                quantity: length(),
            },
        ];
        for ty in &wrapped {
            assert_eq!(rendered(ty).as_deref(), Some("length"), "{ty:?}");
        }
    }

    #[test]
    fn a_single_element_container_renders_its_element_dimension() {
        let length = || Box::new(scalar(DimensionVector::LENGTH));
        let containers = [
            Type::Option(length()),
            Type::List(length()),
            Type::Set(length()),
            Type::Range(length()),
            Type::List(Box::new(Type::Point {
                n: 3,
                quantity: length(),
            })),
        ];
        for ty in &containers {
            assert_eq!(rendered(ty).as_deref(), Some("length"), "{ty:?}");
        }
        assert_eq!(
            rendered(&Type::Option(Box::new(scalar(DimensionVector::PRESSURE)))).as_deref(),
            Some("mass / (length · time^2)")
        );
        assert_eq!(rendered(&Type::Option(Box::new(Type::Bool))), None);
    }

    #[test]
    fn a_type_without_a_quantity_has_no_dimension() {
        let quantity_free = [
            Type::Bool,
            Type::Int,
            Type::String,
            reify_test_support::test_enum_type("Color"),
            Type::StructureRef("Bolt".into()),
            Type::Geometry,
            Type::TypeParam("T".into()),
            Type::Map(
                Box::new(scalar(DimensionVector::LENGTH)),
                Box::new(scalar(DimensionVector::LENGTH)),
            ),
            Type::Field {
                domain: Box::new(Type::Point {
                    n: 3,
                    quantity: Box::new(scalar(DimensionVector::LENGTH)),
                }),
                codomain: Box::new(scalar(DimensionVector::LENGTH)),
            },
            Type::Frame(3),
            Type::Transform(3),
            Type::AffineMap(3),
            Type::Plane,
            Type::Axis,
            Type::Direction,
            Type::Orientation(3),
            Type::BoundingBox,
            Type::ScalarParam("Q".into()),
            Type::TraitObject("Material".into()),
            Type::Error,
        ];
        for ty in &quantity_free {
            assert_eq!(rendered(ty), None, "{ty:?}");
        }
    }

    #[test]
    fn the_word_table_names_every_base_dimension_slot_once() {
        let slots = DimensionVector::DIMENSIONLESS.0.len();
        assert_eq!(BASE_DIMENSION_WORDS.len(), slots);
        for slot in 0..slots {
            let naming: Vec<&str> = BASE_DIMENSION_WORDS
                .iter()
                .filter(|(basis, _)| basis.0[slot] == Rational::ONE)
                .map(|(_, word)| *word)
                .collect();
            assert_eq!(naming.len(), 1, "slot {slot} is named by {naming:?}");
        }
        for (basis, word) in BASE_DIMENSION_WORDS {
            let nonzero = basis.0.iter().filter(|r| !r.is_zero()).count();
            assert_eq!(nonzero, 1, "{word} must be a single base dimension");
        }
    }
}
