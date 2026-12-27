//! INV-PD-2's C1′ declaration: each Rust producer states, per result
//! structure it constructs, which declared fields it populates, which it
//! degrades to the honest `Undef` form (and why), and which are allowlisted
//! to a live owner, so no declared result field is vacuous and unowned. PRD:
//! `docs/prds/v0_6/result-field-vacuity-closure.md` §4 (C1′–C4′).

use std::collections::BTreeSet;
use std::fmt;

use crate::declared_partition::{Partition, write_offenders};

/// What one producer does with every declared field of one result structure.
///
/// Written as a `#[rustfmt::skip]` `const` literal, one entry per line,
/// beside the producer's result builder. Its sets hold for the producer as a
/// whole: there is no path axis. A structure built by two producers carries
/// one declaration per producer (C1′-4).
#[derive(Debug, Clone, Copy)]
pub struct FieldDispositionDeclaration {
    /// The producing `@optimized` compute target id, e.g. `modal::free_vibration`.
    pub producer: &'static str,
    pub structure: &'static str,
    /// Fields written with their real value whenever one exists on the path;
    /// an input-conditional absence writes the honest `Undef` form.
    pub populated: &'static [&'static str],
    pub degraded: &'static [DegradedField],
    pub allowlisted: &'static [AllowlistedField],
}

/// A declared field the producer always writes as the honest `Undef` form.
#[derive(Debug, Clone, Copy)]
pub struct DegradedField {
    pub field: &'static str,
    /// One line: why this producer cannot populate the field.
    pub reason: &'static str,
    /// The task owning a future upgrade to a populated value, if any.
    pub upgrade: Option<u32>,
}

impl DegradedField {
    /// The reason is one line free of `{` and `}`, so the declaration
    /// literal's delimiters stay unambiguous to a textual reader (PRD §12 OQ1).
    fn has_well_formed_reason(&self) -> bool {
        !self.reason.contains(['{', '}', '\n', '\r'])
    }
}

/// A declared field not yet real on this producer; `owner` is the task
/// number that will make it so.
#[derive(Debug, Clone, Copy)]
pub struct AllowlistedField {
    pub field: &'static str,
    pub owner: u32,
}

/// C1′ invariant 1 broken: the declaration's three sets are not a partition
/// of the structure's declared fields, or a degraded reason breaks the form
/// that lets a textual reader see those sets (PRD §12 OQ1).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDispositionPartitionError {
    pub producer: &'static str,
    pub structure: &'static str,
    /// Fields listed more than once across populated / degraded / allowlisted.
    pub overlapping: Vec<String>,
    /// Structure fields the declaration does not disposition.
    pub missing: Vec<String>,
    /// Dispositioned fields the structure does not declare.
    pub stale: Vec<String>,
    /// Degraded fields whose reason is not one line free of `{` and `}`.
    pub malformed_reasons: Vec<String>,
}

impl FieldDispositionDeclaration {
    /// C1′ invariant 1: populated, degraded and allowlisted are disjoint and
    /// their union equals `declared_fields`; and every degraded reason keeps
    /// the form in which a textual reader sees those same sets.
    // G-allow: gate-only check of C1′ invariant 1 over const data, so its consumer is test-time by design: each declaration's partition test via reify-test-support's result_parity::disposition_partition. PVAC reads declarations as source text and re-derives the same rule in crates/reify-audit/src/pvac.rs (Partition); change both together
    pub fn check_partition(
        &self,
        declared_fields: &[&str],
    ) -> Result<(), Box<FieldDispositionPartitionError>> {
        let listed = self
            .populated
            .iter()
            .copied()
            .chain(self.degraded.iter().map(|d| d.field))
            .chain(self.allowlisted.iter().map(|a| a.field));
        let malformed_reasons: BTreeSet<&str> = self
            .degraded
            .iter()
            .filter(|d| !d.has_well_formed_reason())
            .map(|d| d.field)
            .collect();
        let error = |Partition {
                         overlapping,
                         missing,
                         stale,
                     }| {
            Box::new(FieldDispositionPartitionError {
                producer: self.producer,
                structure: self.structure,
                overlapping,
                missing,
                stale,
                malformed_reasons: malformed_reasons.iter().map(|r| r.to_string()).collect(),
            })
        };
        Partition::of(listed, declared_fields).exact_or(error)?;
        if malformed_reasons.is_empty() {
            Ok(())
        } else {
            Err(error(Partition::default()))
        }
    }
}

impl fmt::Display for FieldDispositionPartitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the {} field-disposition declaration for {} is not a partition of its fields:",
            self.producer, self.structure
        )?;
        write_offenders(
            f,
            [
                ("listed in more than one set", &self.overlapping),
                ("not dispositioned", &self.missing),
                ("not fields of the structure", &self.stale),
                ("reason not one brace-free line", &self.malformed_reasons),
            ],
        )
    }
}

impl std::error::Error for FieldDispositionPartitionError {}

/// C1′-2's registry entry: a field a producer writes although its structure
/// does not declare it, admitted until the task `owner` resolves it by
/// declaring the field in the `.ri` or deleting the write. Separate from the
/// field dispositions: it is keyed to a write, not to a declared field, so it
/// never counts toward [`FieldDispositionDeclaration::check_partition`]'s
/// equality. Keyed by structure, because its one result builder is the one
/// writer for every producer of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UndeclaredWrite {
    pub structure: &'static str,
    pub field: &'static str,
    pub owner: u32,
}

/// C1′-2 broken: an [`UndeclaredWrite`] whose structure now declares its
/// field, so it admits nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaleUndeclaredWrite {
    pub entry: UndeclaredWrite,
}

impl UndeclaredWrite {
    /// `Ok` while `declared_fields`, the structure's declared field set, does
    /// not name this entry's field.
    // G-allow: gate-only staleness check over const data, so its consumer is test-time by design: reify-test-support's result_parity::key_set_parity, over the undeclared-write registry entries its caller passes. PVAC reads registry entries as source text and re-derives the same rule in crates/reify-audit/src/pvac.rs (check_undeclared_write); change both together
    pub fn check_undeclared(&self, declared_fields: &[&str]) -> Result<(), StaleUndeclaredWrite> {
        if declared_fields.contains(&self.field) {
            Err(StaleUndeclaredWrite { entry: *self })
        } else {
            Ok(())
        }
    }
}

impl fmt::Display for UndeclaredWrite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (#{})", self.field, self.owner)
    }
}

impl fmt::Display for StaleUndeclaredWrite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let UndeclaredWrite {
            structure,
            field,
            owner,
        } = self.entry;
        write!(
            f,
            "{structure} now declares {field}, so its undeclared-write entry (owner #{owner}) \
             is stale"
        )
    }
}

impl std::error::Error for StaleUndeclaredWrite {}

#[cfg(test)]
mod tests {
    use super::*;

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

    // ── check_partition() ────────────────────────────────────────────────

    #[test]
    fn a_declaration_covering_exactly_the_fields_partitions_them() {
        assert_eq!(DECL.check_partition(&["a", "b", "c"]), Ok(()));
        assert_eq!(DECL.check_partition(&["c", "b", "a"]), Ok(()));
    }

    #[test]
    fn an_undispositioned_structure_field_is_missing() {
        let err = DECL.check_partition(&["a", "b", "c", "d"]).unwrap_err();
        assert_eq!(err.missing, vec!["d".to_string()]);
        assert!(
            err.overlapping.is_empty() && err.stale.is_empty(),
            "{err:?}"
        );
    }

    #[test]
    fn a_dispositioned_field_the_structure_lacks_is_stale() {
        let err = DECL.check_partition(&["a", "b"]).unwrap_err();
        assert_eq!(err.stale, vec!["c".to_string()]);
        assert!(
            err.overlapping.is_empty() && err.missing.is_empty(),
            "{err:?}"
        );
    }

    #[test]
    fn a_field_in_two_sets_is_overlapping() {
        #[rustfmt::skip]
        const POPULATED_AND_DEGRADED: FieldDispositionDeclaration = FieldDispositionDeclaration {
            populated: &["a", "b"],
            ..DECL
        };
        #[rustfmt::skip]
        const DEGRADED_AND_ALLOWLISTED: FieldDispositionDeclaration = FieldDispositionDeclaration {
            allowlisted: &[
                AllowlistedField { field: "b", owner: 1234 },
                AllowlistedField { field: "c", owner: 1234 },
            ],
            ..DECL
        };
        let err = POPULATED_AND_DEGRADED
            .check_partition(&["a", "b", "c"])
            .unwrap_err();
        assert_eq!(err.overlapping, vec!["b".to_string()]);
        let err = DEGRADED_AND_ALLOWLISTED
            .check_partition(&["a", "b", "c"])
            .unwrap_err();
        assert_eq!(err.overlapping, vec!["b".to_string()]);
    }

    #[test]
    fn the_partition_error_names_its_producer_structure_and_every_offending_field() {
        #[rustfmt::skip]
        const BROKEN: FieldDispositionDeclaration = FieldDispositionDeclaration {
            populated: &["twice_f", "kept_f"],
            degraded: &[
                DegradedField { field: "twice_f", reason: "r", upgrade: None },
            ],
            allowlisted: &[
                AllowlistedField { field: "stale_f", owner: 2 },
            ],
            ..DECL
        };
        let err = BROKEN
            .check_partition(&["twice_f", "kept_f", "missing_f"])
            .unwrap_err();
        let shown = err.to_string();
        for needle in ["test::producer", "Res", "twice_f", "missing_f", "stale_f"] {
            assert!(shown.contains(needle), "{needle:?} missing from {shown:?}");
        }
    }

    #[test]
    fn a_degraded_reason_holding_a_brace_or_a_line_break_is_malformed() {
        #[rustfmt::skip]
        const BRACED: FieldDispositionDeclaration = FieldDispositionDeclaration {
            degraded: &[
                DegradedField { field: "b", reason: "no {b} on this path", upgrade: None },
            ],
            ..DECL
        };
        #[rustfmt::skip]
        const TWO_LINES: FieldDispositionDeclaration = FieldDispositionDeclaration {
            degraded: &[
                DegradedField { field: "b", reason: "no b\non this path", upgrade: None },
            ],
            ..DECL
        };
        for decl in [BRACED, TWO_LINES] {
            let err = decl.check_partition(&["a", "b", "c"]).unwrap_err();
            assert_eq!(err.malformed_reasons, vec!["b".to_string()]);
            assert!(
                err.overlapping.is_empty() && err.missing.is_empty() && err.stale.is_empty(),
                "{err:?}"
            );
            let shown = err.to_string();
            assert!(
                shown.contains("reason not one brace-free line: [b]"),
                "{shown:?}"
            );
        }
    }

    #[test]
    fn one_error_carries_both_a_partition_offence_and_a_malformed_reason() {
        #[rustfmt::skip]
        const BRACED: FieldDispositionDeclaration = FieldDispositionDeclaration {
            degraded: &[
                DegradedField { field: "b", reason: "no {b} on this path", upgrade: None },
            ],
            ..DECL
        };
        let err = BRACED.check_partition(&["a", "b", "c", "d"]).unwrap_err();
        assert_eq!(err.missing, vec!["d".to_string()]);
        assert_eq!(err.malformed_reasons, vec!["b".to_string()]);
    }

    #[test]
    fn two_producers_of_one_structure_declare_independently() {
        #[rustfmt::skip]
        const OTHER: FieldDispositionDeclaration = FieldDispositionDeclaration {
            producer: "test::other_producer",
            structure: "Res",
            populated: &["b"],
            degraded: &[
                DegradedField { field: "a", reason: "no a on the other path", upgrade: Some(4321) },
            ],
            allowlisted: &[
                AllowlistedField { field: "c", owner: 1234 },
            ],
        };
        assert_eq!(DECL.check_partition(&["a", "b", "c"]), Ok(()));
        assert_eq!(OTHER.check_partition(&["a", "b", "c"]), Ok(()));
    }

    // ── UndeclaredWrite::check_undeclared() ──────────────────────────────

    const TOPOLOGY: UndeclaredWrite = UndeclaredWrite {
        structure: "ModalResult",
        field: "topology",
        owner: 7097,
    };

    #[test]
    fn an_undeclared_write_of_an_undeclared_field_is_admitted() {
        assert_eq!(TOPOLOGY.check_undeclared(&["part", "modes"]), Ok(()));
    }

    #[test]
    fn an_undeclared_write_whose_field_is_now_declared_is_stale() {
        assert_eq!(
            TOPOLOGY.check_undeclared(&["part", "modes", "topology"]),
            Err(StaleUndeclaredWrite { entry: TOPOLOGY })
        );
    }

    #[test]
    fn a_stale_undeclared_write_names_its_structure_field_and_owner() {
        let shown = TOPOLOGY
            .check_undeclared(&["topology"])
            .unwrap_err()
            .to_string();
        for needle in ["ModalResult", "topology", "#7097"] {
            assert!(shown.contains(needle), "{needle:?} missing from {shown:?}");
        }
    }

    #[test]
    fn an_undeclared_write_renders_as_its_field_and_owner() {
        assert_eq!(TOPOLOGY.to_string(), "topology (#7097)");
    }
}
