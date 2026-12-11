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
    fn a_rational_exponent_renders_through_rational_display() {
        let half = Rational::new(1, 2);
        assert_eq!(
            rendered(&scalar(DimensionVector::FRACTURE_TOUGHNESS)),
            Some(format!("mass / length^{half} · time^2"))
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
        ];
        for ty in &wrapped {
            assert_eq!(rendered(ty).as_deref(), Some("length"), "{ty:?}");
        }
    }

    #[test]
    fn a_type_without_a_quantity_has_no_dimension() {
        let quantity_free = [
            Type::Bool,
            Type::Int,
            Type::String,
            Type::Enum("Color".into()),
            Type::StructureRef("Bolt".into()),
            Type::Geometry,
            Type::TypeParam("T".into()),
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
