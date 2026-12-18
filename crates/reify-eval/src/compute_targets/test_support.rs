//! Test-only checks shared by every compute target's INV-PD-2 C1′
//! field-disposition declarations (`docs/prds/v0_6/result-field-vacuity-closure.md`
//! §4), whatever structure family the producer builds.

use reify_ir::field_disposition::FieldDispositionDeclaration;
use reify_test_support::result_parity::disposition_partition;

/// Asserts each of `decls` holds (INV-PD-2 C1′): it partitions its structure
/// ([`assert_declarations_partition`]) and names a registered producer
/// ([`assert_declarations_name_registered_producers`]).
pub(crate) fn assert_declarations_hold(decls: &[FieldDispositionDeclaration]) {
    assert_declarations_partition(decls);
    assert_declarations_name_registered_producers(decls);
}

/// Asserts the populated, degraded and allowlisted sets of each of `decls`
/// partition the fields its structure declares in the prelude's registry.
pub(crate) fn assert_declarations_partition(decls: &[FieldDispositionDeclaration]) {
    let prelude = reify_test_support::bootstrap_make_engine();
    for decl in decls {
        assert_eq!(
            disposition_partition(prelude.structure_registry(), decl),
            Ok(()),
            "the {} declaration for {}",
            decl.producer,
            decl.structure
        );
    }
}

/// Asserts the producer each of `decls` names is a registered production
/// compute target.
pub(crate) fn assert_declarations_name_registered_producers(decls: &[FieldDispositionDeclaration]) {
    let mut production = crate::Engine::new(
        crate::SolverPosture::SolverFree,
        Box::new(reify_constraints::SimpleConstraintChecker),
        None,
    );
    production.register_production_compute_fns(crate::compute_targets::MorphRegistration::Unavailable {
        reason: "reify-mesh-morph is a dev-only dep of reify-eval (task 4744) — a normal dep back would cycle",
    });
    for decl in decls {
        assert!(
            production.compute_dispatch(decl.producer).is_some(),
            "the {} declaration names {}, which is not a registered compute target",
            decl.structure,
            decl.producer
        );
    }
}

mod tests {
    use reify_ir::StructureTypeId;
    use reify_test_support::stdlib_prelude::declared_fields;

    /// The two derivations of a structure's declared field set agree: the
    /// prelude template's `param` members, which reify-stdlib's declaration
    /// tests read, and the Engine registry's `field_layout`, which every
    /// reify-eval declaration test reads. Both filter the compiled template's
    /// value cells to `Param`, and this pins them to one truth.
    #[test]
    fn prelude_declared_fields_equal_the_registry_field_layout_for_every_prelude_structure() {
        let engine = reify_test_support::bootstrap_make_engine();
        let registry = engine.structure_registry();
        assert!(
            !registry.is_empty(),
            "the prelude registry interns no structure"
        );
        for index in 0..registry.len() {
            let meta = registry
                .meta(StructureTypeId(index as u32))
                .expect("every id below len is in range");
            let layout: Vec<&str> = meta
                .field_layout
                .iter()
                .map(|(name, _)| name.as_str())
                .collect();
            assert_eq!(declared_fields(&meta.name), layout, "{}", meta.name);
        }
    }
}
