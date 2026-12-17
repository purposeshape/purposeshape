//! Test-only checks shared by every compute target's INV-PD-2 C1′
//! field-disposition declarations (`docs/prds/v0_6/result-field-vacuity-closure.md`
//! §4), whatever structure family the producer builds.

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
        let engine = reify_test_support::make_engine();
        let registry = engine.structure_registry();
        assert!(!registry.is_empty(), "the prelude registry interns no structure");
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
