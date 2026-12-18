//! C4's runtime written-equals-declared key-set check for Rust result builders
//! (`docs/prds/v0_6/trampoline-decode-and-result-build.md` §4 C4). The only
//! undeclared writes it admits are the caller's builder's registry entries,
//! declared beside that builder (PVAC C1′-2).
//! It and [`disposition_partition`], C1′'s check that a producer's
//! field-disposition declaration partitions the same fields
//! (`docs/prds/v0_6/result-field-vacuity-closure.md` §4), are INV-PD-2's
//! test-side checks of a result structure's declared field set. Each reads
//! that set from one of two sources: an Engine's [`StructureRegistry`]
//! ([`key_set_parity`], [`disposition_partition`]), or the compiled prelude's
//! structure templates ([`prelude_key_set_parity`],
//! [`prelude_disposition_partition`]) for a crate whose tests cannot reach an
//! Engine.

use std::collections::BTreeSet;
use std::fmt;

use reify_core::Type;
use reify_ir::field_disposition::{
    FieldDispositionDeclaration, FieldDispositionPartitionError, UndeclaredWrite,
};
use reify_ir::{
    MATERIALIZED_ANNOTATIONS_KEY, SOURCE_SPAN_KEY, StructureInstanceData, StructureMeta,
    StructureRegistry, Value,
};

use crate::stdlib_prelude::declared_fields;

/// The engine's overlay keys: attached to an evaluated instance's fields map,
/// never declared by its structure.
const OVERLAY_KEYS: [&str; 2] = [SOURCE_SPAN_KEY, MATERIALIZED_ANNOTATIONS_KEY];

/// How the fields a minted instance writes differ from the fields its structure
/// declares, plus the passed undeclared-write registry entries for that
/// structure that no longer admit anything (their field is now declared, or the
/// value does not write it); all lists sorted, the entries by field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeySetMismatch {
    pub structure: String,
    pub undeclared_written: Vec<String>,
    pub declared_unwritten: Vec<String>,
    pub stale_undeclared_writes: Vec<UndeclaredWrite>,
}

impl fmt::Display for KeySetMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stale: Vec<String> = self
            .stale_undeclared_writes
            .iter()
            .map(UndeclaredWrite::to_string)
            .collect();
        write!(
            f,
            "{}: written but undeclared {:?}, declared but unwritten {:?}, \
             stale undeclared-write entries [{}]",
            self.structure,
            self.undeclared_written,
            self.declared_unwritten,
            stale.join(", ")
        )
    }
}

/// `Ok` when `value` writes exactly the fields its structure declares in
/// `registry`, resolved by `type_name`, plus the fields `undeclared_writes`
/// admits for that structure, each of which it must write. `undeclared_writes`
/// are the registry entries declared beside the builder that minted `value`
/// (PVAC C1′-2); an entry for another structure admits nothing and is never
/// stale here, so one list serves a result and its nested instances. The
/// engine's overlay keys (`@@source_span`, `@@materialized_annotations`) are
/// not written fields, so an engine-evaluated instance compares like the builder
/// output it came from.
/// The stale-by-absence arm assumes builder output: an instance minted by the
/// `.ri` constructor writes no undeclared field, so it reports every entry for
/// its structure stale.
///
/// # Panics
///
/// When `value` is not a `Value::StructureInstance`, or its structure is not
/// registered: either is a broken test precondition, not a mismatch.
pub fn key_set_parity(
    registry: &StructureRegistry,
    value: &Value,
    undeclared_writes: &[UndeclaredWrite],
) -> Result<(), KeySetMismatch> {
    let data = structure_instance("key_set_parity", value);
    let declared_names = declared_field_names(registered_meta(registry, &data.type_name));
    key_set_parity_against(&declared_names, data, undeclared_writes)
}

/// [`key_set_parity`] with the declared field set read from the compiled
/// prelude's template for `value`'s structure
/// ([`declared_fields`]), for a crate whose tests cannot reach an Engine
/// registry.
///
/// # Panics
///
/// When `value` is not a `Value::StructureInstance`, or the prelude has no
/// template for its structure.
pub fn prelude_key_set_parity(
    value: &Value,
    undeclared_writes: &[UndeclaredWrite],
) -> Result<(), KeySetMismatch> {
    let data = structure_instance("prelude_key_set_parity", value);
    key_set_parity_against(&declared_fields(&data.type_name), data, undeclared_writes)
}

/// The instance `value` carries.
///
/// # Panics
///
/// When `value` is not a `Value::StructureInstance`, naming `check`.
fn structure_instance<'v>(check: &str, value: &'v Value) -> &'v StructureInstanceData {
    let Value::StructureInstance(data) = value else {
        panic!("{check} needs a StructureInstance, got {value:?}");
    };
    data
}

/// The written-vs-declared rule both [`key_set_parity`] and
/// [`prelude_key_set_parity`] apply, against `declared_names`, the fields
/// `data`'s structure declares.
fn key_set_parity_against(
    declared_names: &[&str],
    data: &StructureInstanceData,
    undeclared_writes: &[UndeclaredWrite],
) -> Result<(), KeySetMismatch> {
    let declared: BTreeSet<&str> = declared_names.iter().copied().collect();
    let written: BTreeSet<&str> = data
        .fields
        .keys()
        .map(String::as_str)
        .filter(|name| !OVERLAY_KEYS.contains(name))
        .collect();
    let entries: Vec<&UndeclaredWrite> = undeclared_writes
        .iter()
        .filter(|entry| entry.structure == data.type_name)
        .collect();
    let admitted: BTreeSet<&str> = entries.iter().map(|entry| entry.field).collect();
    let undeclared_written: Vec<String> = written
        .difference(&declared)
        .filter(|name| !admitted.contains(*name))
        .map(|name| name.to_string())
        .collect();
    let declared_unwritten: Vec<String> = declared
        .difference(&written)
        .map(|name| name.to_string())
        .collect();
    let mut stale_undeclared_writes: Vec<UndeclaredWrite> = entries
        .into_iter()
        .filter(|entry| {
            entry.check_undeclared(declared_names).is_err() || !written.contains(entry.field)
        })
        .copied()
        .collect();
    stale_undeclared_writes.sort_unstable_by_key(|entry| entry.field);
    if undeclared_written.is_empty()
        && declared_unwritten.is_empty()
        && stale_undeclared_writes.is_empty()
    {
        Ok(())
    } else {
        Err(KeySetMismatch {
            structure: data.type_name.clone(),
            undeclared_written,
            declared_unwritten,
            stale_undeclared_writes,
        })
    }
}

/// C1′ invariant 1 for `decl`: its populated, degraded and allowlisted sets
/// partition the fields its structure declares in `registry`, and its
/// degraded reasons keep the declaration form
/// ([`FieldDispositionDeclaration::check_partition`]).
///
/// # Panics
///
/// When `decl.structure` is not registered: a broken test precondition, not a
/// partition failure.
pub fn disposition_partition(
    registry: &StructureRegistry,
    decl: &FieldDispositionDeclaration,
) -> Result<(), Box<FieldDispositionPartitionError>> {
    let meta = registered_meta(registry, decl.structure);
    decl.check_partition(&declared_field_names(meta))
}

/// [`disposition_partition`] with the declared field set read from the
/// compiled prelude's template for `decl.structure` ([`declared_fields`]),
/// for a crate whose tests cannot reach an Engine registry.
///
/// # Panics
///
/// When the prelude has no template for `decl.structure`: a broken test
/// precondition, not a partition failure.
pub fn prelude_disposition_partition(
    decl: &FieldDispositionDeclaration,
) -> Result<(), Box<FieldDispositionPartitionError>> {
    decl.check_partition(&declared_fields(decl.structure))
}

/// `structure`'s metadata in `registry`.
///
/// # Panics
///
/// When `registry` does not register `structure`, naming it.
fn registered_meta<'r>(registry: &'r StructureRegistry, structure: &str) -> &'r StructureMeta {
    registry
        .id_for(structure)
        .and_then(|id| registry.meta(id))
        .unwrap_or_else(|| panic!("structure {structure:?} is not registered"))
}

/// The fields `meta`'s structure declares, in layout order.
fn declared_field_names(meta: &StructureMeta) -> Vec<&str> {
    meta.field_layout
        .iter()
        .map(|(name, _)| name.as_str())
        .collect()
}

/// A registry whose `structure` declares `source`'s field set edited by `edit`,
/// standing in for a `.ri` that lacks or adds a field in C4 fixture self-tests
/// (PRD §4 C4).
///
/// # Panics
///
/// When `source` does not register `structure`.
pub fn registry_with_layout(
    source: &StructureRegistry,
    structure: &str,
    edit: impl FnOnce(&mut Vec<(String, Type)>),
) -> StructureRegistry {
    let mut meta = registered_meta(source, structure).clone();
    edit(&mut meta.field_layout);
    let mut seeded = StructureRegistry::new();
    seeded.intern(structure, meta);
    seeded
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::SourceSpan;
    use reify_ir::field_disposition::{
        AllowlistedField, DegradedField, FieldDispositionDeclaration,
    };
    use reify_ir::{StructureInstanceData, StructureMeta, StructureRegistry, Value};

    #[rustfmt::skip]
    const DECL: FieldDispositionDeclaration = FieldDispositionDeclaration {
        producer: "test::producer",
        structure: "Res",
        populated: &["a"],
        degraded: &[
            DegradedField { field: "b", reason: "no b on this path", upgrade: None },
        ],
        allowlisted: &[
            AllowlistedField { field: "c", owner: 1234 },
        ],
    };

    /// A registry declaring one structure, `structure { declared.. }`.
    fn registry_declaring(structure: &str, declared: &[&str]) -> StructureRegistry {
        let mut registry = StructureRegistry::new();
        registry.intern(
            structure,
            StructureMeta {
                name: structure.to_string(),
                version: 1,
                declared_trait_bounds: Vec::new(),
                source: None,
                field_layout: declared
                    .iter()
                    .map(|name| (name.to_string(), Type::dimensionless_scalar()))
                    .collect(),
            },
        );
        registry
    }

    /// A registry-free `structure` instance writing exactly `fields`.
    fn instance_writing(structure: &str, fields: &[&str]) -> Value {
        Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
            structure,
            fields
                .iter()
                .map(|name| (name.to_string(), Value::Real(0.0)))
                .collect(),
        )))
    }

    /// A registry declaring one structure, `Pair { a, b }`.
    fn pair_registry() -> StructureRegistry {
        registry_declaring("Pair", &["a", "b"])
    }

    /// A registry-free `Pair` instance writing exactly `fields`.
    fn pair_writing(fields: &[&str]) -> Value {
        instance_writing("Pair", fields)
    }

    /// An undeclared-write entry as a builder's registry declares it beside
    /// itself: `(ModalResult, topology, #7097)`.
    const TOPOLOGY: UndeclaredWrite = UndeclaredWrite {
        structure: "ModalResult",
        field: "topology",
        owner: 7097,
    };

    /// A registry declaring `ModalResult { modes }`: the shape [`TOPOLOGY`]
    /// applies to.
    fn modal_result_registry() -> StructureRegistry {
        registry_declaring("ModalResult", &["modes"])
    }

    #[test]
    fn writing_exactly_the_declared_fields_is_parity() {
        assert_eq!(
            key_set_parity(&pair_registry(), &pair_writing(&["a", "b"]), &[]),
            Ok(())
        );
    }

    #[test]
    fn engine_overlays_are_not_written_fields() {
        let Value::StructureInstance(data) = pair_writing(&["a", "b"]) else {
            unreachable!("pair_writing mints a StructureInstance")
        };
        let mut data = data.with_source_span(Some(SourceSpan::new(3, 9)));
        data.fields.insert(
            MATERIALIZED_ANNOTATIONS_KEY.to_string(),
            Value::Map(Default::default()),
        );
        assert_eq!(
            key_set_parity(
                &pair_registry(),
                &Value::StructureInstance(Box::new(data)),
                &[]
            ),
            Ok(())
        );
    }

    #[test]
    fn an_undeclared_write_is_named() {
        let mismatch = key_set_parity(
            &pair_registry(),
            &pair_writing(&["a", "b", "warm_started"]),
            &[],
        )
        .expect_err("an undeclared field must break parity");
        assert_eq!(mismatch.structure, "Pair");
        assert_eq!(mismatch.undeclared_written, ["warm_started"]);
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
    }

    #[test]
    fn a_declared_field_left_unwritten_is_named() {
        let mismatch = key_set_parity(&pair_registry(), &pair_writing(&["a"]), &[])
            .expect_err("an unwritten declared field must break parity");
        assert_eq!(mismatch.structure, "Pair");
        assert_eq!(mismatch.declared_unwritten, ["b"]);
        assert!(mismatch.undeclared_written.is_empty(), "{mismatch:?}");
    }

    #[test]
    fn a_passed_undeclared_write_is_admitted() {
        assert_eq!(
            key_set_parity(
                &modal_result_registry(),
                &instance_writing("ModalResult", &["modes", "topology"]),
                &[TOPOLOGY]
            ),
            Ok(())
        );
    }

    #[test]
    fn with_no_entries_an_undeclared_write_is_named() {
        let mismatch = key_set_parity(
            &modal_result_registry(),
            &instance_writing("ModalResult", &["modes", "topology"]),
            &[],
        )
        .expect_err("with no entry passed, topology is an undeclared write");
        assert_eq!(mismatch.undeclared_written, ["topology"]);
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
        assert!(mismatch.stale_undeclared_writes.is_empty(), "{mismatch:?}");
    }

    #[test]
    fn an_entry_for_another_structure_admits_nothing() {
        let mismatch = key_set_parity(
            &pair_registry(),
            &pair_writing(&["a", "b", "topology"]),
            &[TOPOLOGY],
        )
        .expect_err("a ModalResult entry must not admit a Pair write");
        assert_eq!(mismatch.structure, "Pair");
        assert_eq!(mismatch.undeclared_written, ["topology"]);
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
        assert!(
            mismatch.stale_undeclared_writes.is_empty(),
            "entries filter by structure, so a ModalResult entry is not stale on a Pair: \
             {mismatch:?}"
        );
    }

    #[test]
    fn a_passed_entry_whose_field_is_now_declared_is_stale() {
        let mismatch = key_set_parity(
            &registry_declaring("ModalResult", &["modes", "topology"]),
            &instance_writing("ModalResult", &["modes", "topology"]),
            &[TOPOLOGY],
        )
        .expect_err("an entry for a declared field must be reported stale");
        assert_eq!(mismatch.stale_undeclared_writes, [TOPOLOGY]);
        assert!(mismatch.undeclared_written.is_empty(), "{mismatch:?}");
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
    }

    #[test]
    fn a_passed_entry_the_value_does_not_write_is_stale() {
        let mismatch = key_set_parity(
            &modal_result_registry(),
            &instance_writing("ModalResult", &["modes"]),
            &[TOPOLOGY],
        )
        .expect_err("an entry admitting nothing must be reported stale");
        assert_eq!(mismatch.stale_undeclared_writes, [TOPOLOGY]);
        assert!(mismatch.undeclared_written.is_empty(), "{mismatch:?}");
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
    }

    #[test]
    fn a_stale_entry_renders_its_field_and_owner() {
        let mismatch = key_set_parity(
            &modal_result_registry(),
            &instance_writing("ModalResult", &["modes"]),
            &[TOPOLOGY],
        )
        .expect_err("an entry admitting nothing must be reported stale");
        assert_eq!(
            mismatch.to_string(),
            "ModalResult: written but undeclared [], declared but unwritten [], \
             stale undeclared-write entries [topology (#7097)]"
        );
    }

    #[test]
    fn a_layout_lacking_a_written_field_names_it_undeclared() {
        let seeded = registry_with_layout(&pair_registry(), "Pair", |layout| {
            layout.retain(|(name, _)| name != "b")
        });
        let mismatch = key_set_parity(&seeded, &pair_writing(&["a", "b"]), &[])
            .expect_err("a field the seeded layout drops must break parity");
        assert_eq!(mismatch.undeclared_written, ["b"]);
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
        assert!(mismatch.stale_undeclared_writes.is_empty(), "{mismatch:?}");
    }

    #[test]
    fn a_layout_adding_a_field_names_it_unwritten() {
        let seeded = registry_with_layout(&pair_registry(), "Pair", |layout| {
            layout.push(("c".to_string(), Type::Bool))
        });
        let mismatch = key_set_parity(&seeded, &pair_writing(&["a", "b"]), &[])
            .expect_err("a field the seeded layout adds must break parity");
        assert_eq!(mismatch.declared_unwritten, ["c"]);
        assert!(mismatch.undeclared_written.is_empty(), "{mismatch:?}");
        assert!(mismatch.stale_undeclared_writes.is_empty(), "{mismatch:?}");
    }

    #[test]
    #[should_panic(expected = "Missing")]
    fn a_layout_for_an_unregistered_structure_panics_naming_it() {
        registry_with_layout(&pair_registry(), "Missing", |_| {});
    }

    #[test]
    fn a_passed_list_admits_only_its_own_entries() {
        let mismatch = key_set_parity(
            &modal_result_registry(),
            &instance_writing("ModalResult", &["modes", "topology", "warm_started"]),
            &[TOPOLOGY],
        )
        .expect_err("a write the passed entries do not name must break parity");
        assert_eq!(mismatch.structure, "ModalResult");
        assert_eq!(mismatch.undeclared_written, ["warm_started"]);
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
    }

    #[test]
    fn a_declaration_dispositioning_every_registered_field_partitions_it() {
        assert_eq!(
            disposition_partition(&registry_declaring("Res", &["a", "b", "c"]), &DECL),
            Ok(())
        );
    }

    #[test]
    fn a_registered_field_the_declaration_omits_is_missing() {
        let err = disposition_partition(&registry_declaring("Res", &["a", "b", "c", "d"]), &DECL)
            .expect_err("a registered field with no disposition must break the partition");
        assert_eq!(err.missing, ["d"]);
        assert!(
            err.overlapping.is_empty() && err.stale.is_empty(),
            "{err:?}"
        );
    }

    /// A declaration dispositioning every field the prelude's
    /// `MassProperties` declares (`mass`, `com`, `inertia`).
    #[rustfmt::skip]
    const MASS_PROPERTIES: FieldDispositionDeclaration = FieldDispositionDeclaration {
        producer: "test::producer",
        structure: "MassProperties",
        populated: &["mass", "com", "inertia"],
        degraded: &[],
        allowlisted: &[],
    };

    #[test]
    fn a_declaration_dispositioning_every_prelude_field_partitions_it() {
        assert_eq!(prelude_disposition_partition(&MASS_PROPERTIES), Ok(()));
    }

    #[test]
    fn a_prelude_field_the_declaration_omits_is_missing() {
        const OMITS_INERTIA: FieldDispositionDeclaration = FieldDispositionDeclaration {
            populated: &["mass", "com"],
            ..MASS_PROPERTIES
        };
        let err = prelude_disposition_partition(&OMITS_INERTIA)
            .expect_err("a prelude field with no disposition must break the partition");
        assert_eq!(err.missing, ["inertia"]);
        assert!(
            err.overlapping.is_empty() && err.stale.is_empty(),
            "{err:?}"
        );
    }

    #[test]
    fn writing_exactly_the_prelude_fields_is_parity() {
        assert_eq!(
            prelude_key_set_parity(
                &instance_writing("MassProperties", &["mass", "com", "inertia"]),
                &[]
            ),
            Ok(())
        );
    }

    #[test]
    fn an_undeclared_write_against_the_prelude_is_named() {
        let mismatch = prelude_key_set_parity(
            &instance_writing("MassProperties", &["mass", "com", "inertia", "density"]),
            &[],
        )
        .expect_err("a field the prelude does not declare must break parity");
        assert_eq!(mismatch.structure, "MassProperties");
        assert_eq!(mismatch.undeclared_written, ["density"]);
        assert!(mismatch.declared_unwritten.is_empty(), "{mismatch:?}");
        assert!(mismatch.stale_undeclared_writes.is_empty(), "{mismatch:?}");
    }

    #[test]
    #[should_panic(expected = "Missing")]
    fn a_declaration_for_an_unregistered_structure_panics_naming_it() {
        const UNREGISTERED: FieldDispositionDeclaration = FieldDispositionDeclaration {
            structure: "Missing",
            ..DECL
        };
        let _ = disposition_partition(&registry_declaring("Res", &["a", "b", "c"]), &UNREGISTERED);
    }
}
