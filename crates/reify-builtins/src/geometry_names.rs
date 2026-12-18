//! The geometry builtins' names, held here so both the compiler and the
//! evaluator can read them (`docs/prds/geometry-on-the-core.md` 5.1:
//! reify-expr may not depend on reify-compiler, rule `expr-compiler-independent`).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_geometry_function_is_exactly_membership_of_the_list() {
        for name in GEOMETRY_FUNCTION_NAMES {
            assert!(is_geometry_function(name), "{name} is listed");
        }
        for name in ["volume", "faces", "intersect", "Box", ""] {
            assert!(!is_geometry_function(name), "{name:?} is not listed");
        }
    }

    #[test]
    fn selector_composition_names_and_the_enum_agree_entry_for_entry() {
        let from_list: Vec<SelectorComposition> = SELECTOR_COMPOSITION_NAMES
            .iter()
            .map(|name| {
                SelectorComposition::named(name)
                    .unwrap_or_else(|| panic!("{name} is a listed composition name"))
            })
            .collect();
        assert_eq!(
            from_list,
            vec![
                SelectorComposition::Union,
                SelectorComposition::Intersect,
                SelectorComposition::Difference,
            ],
            "every combination has exactly one listed name, in list order"
        );
        for (name, composition) in SELECTOR_COMPOSITION_NAMES.iter().zip(&from_list) {
            assert_eq!(composition.name(), *name, "name() round-trips");
        }
    }

    #[test]
    fn a_name_outside_the_list_is_no_composition() {
        // `intersection` is the CSG spelling; selector intersection is `intersect`.
        for name in ["intersection", "union_all", "box", ""] {
            assert_eq!(SelectorComposition::named(name), None, "{name:?}");
        }
    }

    #[test]
    fn only_the_four_argument_sweep_is_kinematic() {
        assert!(is_kinematic_sweep("sweep", 4));
        for (name, argc) in [("sweep", 2), ("sweep", 3), ("sweep", 5), ("sweep_guided", 4), ("box", 4)] {
            assert!(!is_kinematic_sweep(name, argc), "{name}/{argc}");
        }
    }
}
