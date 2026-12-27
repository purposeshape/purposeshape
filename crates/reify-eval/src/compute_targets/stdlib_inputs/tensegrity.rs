//! INV-PD-1's C1 declarations of what each Tensegrity-consuming trampoline
//! does with each `Tensegrity` param. They live here, not beside
//! reify-stdlib's `tensegrity_topology` decoder, because
//! `tests/infra/test_trampoline_decode_ratchet.py` allows the param names
//! only inside `stdlib_inputs`.
//!
//! Every trampoline decodes all four params through that one decoder
//! (`tensegrity_crack::crack_tensegrity`). The form-finds and
//! `membrane_load` solve with all four. `prestress_stability` and
//! `tensegrity_load` honor `surfaces` by refusal: their signatures take no
//! membrane constitutive input, so each refuses a non-empty list rather
//! than solve the lines alone, and `membrane_load` is the path that solves
//! membranes.

use reify_ir::honored_set::HonoredSetDeclaration;

/// INV-PD-1's C1 declaration for `solver::form_find`: the anchored
/// force-density solve reads every member group and the membrane triangles.
#[rustfmt::skip]
pub(crate) const FORM_FIND_TENSEGRITY_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::form_find",
    structure: "Tensegrity",
    honored: &[
        "nodes",
        "struts",
        "cables",
        "surfaces",
    ],
    ignored: &[],
    not_applicable: &[],
};

/// INV-PD-1's C1 declaration for `solver::form_find_free`: the free-standing
/// force-density solve reads every member group and the membrane triangles.
#[rustfmt::skip]
pub(crate) const FORM_FIND_FREE_TENSEGRITY_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::form_find_free",
    structure: "Tensegrity",
    honored: &[
        "nodes",
        "struts",
        "cables",
        "surfaces",
    ],
    ignored: &[],
    not_applicable: &[],
};

/// INV-PD-1's C1 declaration for `solver::prestress_stability`. `surfaces`
/// is honored by refusal: the trampoline refuses a non-empty list, because
/// its signature takes no membrane constitutive input, and `membrane_load`
/// is the path that solves membranes.
#[rustfmt::skip]
pub(crate) const PRESTRESS_STABILITY_TENSEGRITY_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::prestress_stability",
    structure: "Tensegrity",
    honored: &[
        "nodes",
        "struts",
        "cables",
        "surfaces",
    ],
    ignored: &[],
    not_applicable: &[],
};

/// INV-PD-1's C1 declaration for `solver::tensegrity_load`. `surfaces` is
/// honored by refusal: the trampoline refuses a non-empty list, because its
/// signature takes no membrane constitutive input, and `membrane_load` is
/// the path that solves membranes.
#[rustfmt::skip]
pub(crate) const TENSEGRITY_LOAD_TENSEGRITY_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::tensegrity_load",
    structure: "Tensegrity",
    honored: &[
        "nodes",
        "struts",
        "cables",
        "surfaces",
    ],
    ignored: &[],
    not_applicable: &[],
};

/// INV-PD-1's C1 declaration for `solver::membrane_load`: the cable-membrane
/// load solve reads every member group and assembles the membrane triangles.
#[rustfmt::skip]
pub(crate) const MEMBRANE_LOAD_TENSEGRITY_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::membrane_load",
    structure: "Tensegrity",
    honored: &[
        "nodes",
        "struts",
        "cables",
        "surfaces",
    ],
    ignored: &[],
    not_applicable: &[],
};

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

    /// Every param is declared honored on all five, so neither the stdlib's
    /// own `Tensegrity()` nor a full net draws an INV-PD-1 error or warning.
    /// What this pins is the classification: it reds if any param moves to
    /// `ignored` or `not_applicable`. Whether each trampoline really acts on
    /// `surfaces` (by use or by refusal) is outside what this test shows.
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
