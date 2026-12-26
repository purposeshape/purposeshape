#[cfg(test)]
mod tests {
    use reify_ir::Value;
    use reify_ir::honored_set::HonoredSetDeclaration;
    use reify_test_support::point3;
    use reify_test_support::stdlib_defaults::stdlib_default_instance;
    use reify_test_support::tensegrity_fixtures::tensegrity;

    use super::super::check_honored_set;
    use super::super::test_support::assert_partitions_its_structure;
    use super::{
        FORM_FIND_FREE_TENSEGRITY_HONORED_SET, FORM_FIND_TENSEGRITY_HONORED_SET,
        MEMBRANE_LOAD_TENSEGRITY_HONORED_SET, PRESTRESS_STABILITY_TENSEGRITY_HONORED_SET,
        TENSEGRITY_LOAD_TENSEGRITY_HONORED_SET,
    };

    const DECLARATIONS: [&HonoredSetDeclaration; 5] = [
        &FORM_FIND_TENSEGRITY_HONORED_SET,
        &FORM_FIND_FREE_TENSEGRITY_HONORED_SET,
        &PRESTRESS_STABILITY_TENSEGRITY_HONORED_SET,
        &TENSEGRITY_LOAD_TENSEGRITY_HONORED_SET,
        &MEMBRANE_LOAD_TENSEGRITY_HONORED_SET,
    ];

    #[test]
    fn form_find_partitions_tensegrity() {
        assert_partitions_its_structure(&FORM_FIND_TENSEGRITY_HONORED_SET);
    }

    #[test]
    fn form_find_free_partitions_tensegrity() {
        assert_partitions_its_structure(&FORM_FIND_FREE_TENSEGRITY_HONORED_SET);
    }

    #[test]
    fn prestress_stability_partitions_tensegrity() {
        assert_partitions_its_structure(&PRESTRESS_STABILITY_TENSEGRITY_HONORED_SET);
    }

    #[test]
    fn tensegrity_load_partitions_tensegrity() {
        assert_partitions_its_structure(&TENSEGRITY_LOAD_TENSEGRITY_HONORED_SET);
    }

    #[test]
    fn membrane_load_partitions_tensegrity() {
        assert_partitions_its_structure(&MEMBRANE_LOAD_TENSEGRITY_HONORED_SET);
    }

    /// Three nodes, one strut, one cable and one membrane triangle.
    fn net_with_a_surface() -> Value {
        let nodes = vec![
            point3(0.0, 0.0, 0.0),
            point3(1.0, 0.0, 0.0),
            point3(0.0, 2.0, 0.0),
        ];
        tensegrity(nodes, &[[0, 2]], &[[0, 1]], Some(&[[0, 1, 2]]))
    }

    /// Every param is honored on all five, so neither the stdlib's own
    /// `Tensegrity()` nor a full net draws an error or a warning.
    #[test]
    fn every_tensegrity_declaration_is_silent_on_a_default_and_on_a_full_net() {
        let inputs = [stdlib_default_instance("Tensegrity"), net_with_a_surface()];
        for decl in DECLARATIONS {
            for input in &inputs {
                let warnings = check_honored_set(input, decl)
                    .unwrap_or_else(|err| panic!("{}: {err}", decl.trampoline));
                assert!(warnings.is_empty(), "{}: {warnings:?}", decl.trampoline);
            }
        }
    }
}
