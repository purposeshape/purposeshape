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
}
