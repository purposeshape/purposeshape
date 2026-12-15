#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HarnessError;
    use crate::layout::BASELINE_PATH;

    const FP_A: &str = "crates/reify-spec-conformance/fixtures/9.2/a.ri@silent-accept:check";
    const FP_B: &str = "crates/reify-spec-conformance/fixtures/9.2/b.ri@missing-diagnostic:ERROR:E_FALLBACK_TYPE";

    fn canonical() -> String {
        format!(
            "# Divergence baseline.\n# A comment naming #1234 and SEEDING_MARKER is prose.\n\nSEEDING_MARKER\n\
             {FP_A} :: sc-f3d1cd :: #6908 :: comparison with undef accepted silently\n\
             {FP_B} :: sc-000001 :: #6909 :: fallback type unreported :: l2: esc-6909-4\n"
        )
    }

    fn malformed_line(text: &str) -> usize {
        let errs = BaselineFile::parse(text).expect_err(text);
        assert_eq!(errs.len(), 1, "{text:?}: {errs:#?}");
        match &errs[0] {
            HarnessError::MalformedArtifact { path, line, .. } => {
                assert_eq!(path, BASELINE_PATH);
                *line
            }
            other => panic!("{text:?}: expected MalformedArtifact, got {other:?}"),
        }
    }

    #[test]
    fn canonical_file_parses_and_round_trips() {
        let text = canonical();
        let file = BaselineFile::parse(&text).expect("canonical baseline");
        assert!(file.marker);
        assert_eq!(file.header.len(), 3);
        assert_eq!(
            file.rows[0],
            BaselineRow {
                fingerprint: FP_A.into(),
                anchor: "sc-f3d1cd".into(),
                owner: 6908,
                description: "comparison with undef accepted silently".into(),
                l2: None,
            }
        );
        assert_eq!(file.rows[1].l2, Some(EscId("esc-6909-4".into())));
        assert_eq!(file.render(), text);
    }

    #[test]
    fn an_unseeded_zero_row_file_round_trips() {
        let text = "# header only\n#\n# SEEDING_MARKER is named here, in prose.\n";
        let file = BaselineFile::parse(text).expect("header-only baseline");
        assert!(!file.marker);
        assert!(file.rows.is_empty());
        assert_eq!(file.render(), text);
    }

    #[test]
    fn malformed_rows_name_their_line() {
        let row = |s: &str| format!("# h\n{s}\n");
        assert_eq!(malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #6908"))), 2);
        assert_eq!(malformed_line(&row(&format!("{FP_A} :: 9.2.2 :: #6908 :: d"))), 2);
        assert_eq!(malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: 6908 :: d"))), 2);
        assert_eq!(malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #69x8 :: d"))), 2);
        assert_eq!(malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #6908 ::  "))), 2);
        assert_eq!(malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #6908 :: d :: l2: esc-x"))), 2);
        assert_eq!(malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #6908 :: d :: note"))), 2);
        assert_eq!(malformed_line(&row(" :: sc-f3d1cd :: #6908 :: d")), 2);
    }

    #[test]
    fn rows_must_be_sorted_and_unique() {
        let unsorted = format!(
            "{FP_B} :: sc-000001 :: #6909 :: d\n{FP_A} :: sc-f3d1cd :: #6908 :: d\n"
        );
        assert_eq!(malformed_line(&unsorted), 2);
        let dup = format!(
            "{FP_A} :: sc-000001 :: #6909 :: d\n{FP_A} :: sc-f3d1cd :: #6908 :: d\n"
        );
        assert_eq!(malformed_line(&dup), 2);
    }

    #[test]
    fn comments_and_blanks_are_ignored_anywhere() {
        let text = format!(
            "{FP_A} :: sc-f3d1cd :: #6908 :: d\n\n# between rows, naming #4444\n{FP_B} :: sc-000001 :: #6909 :: d\n"
        );
        let file = BaselineFile::parse(&text).expect("interleaved comments");
        assert_eq!(file.rows.len(), 2);
    }

    #[test]
    fn the_marker_is_one_exact_line_before_every_row() {
        let after_row = format!("{FP_A} :: sc-f3d1cd :: #6908 :: d\nSEEDING_MARKER\n");
        assert_eq!(malformed_line(&after_row), 2);
        assert_eq!(malformed_line("SEEDING_MARKER\nSEEDING_MARKER\n"), 2);
        let commented = "# SEEDING_MARKER\n";
        assert!(!BaselineFile::parse(commented).unwrap().marker);
        assert!(BaselineFile::parse("# h\nSEEDING_MARKER\n").unwrap().marker);
    }

    #[test]
    fn owner_cites_read_only_the_owner_field_of_data_rows() {
        let cites = owner_cites(&canonical());
        assert_eq!(
            cites,
            vec![
                (5, 6908, format!("{FP_A} :: sc-f3d1cd :: #6908 :: comparison with undef accepted silently")),
                (
                    6,
                    6909,
                    format!("{FP_B} :: sc-000001 :: #6909 :: fallback type unreported :: l2: esc-6909-4")
                ),
            ]
        );
        let in_description = format!("{FP_A} :: sc-f3d1cd :: #6908 :: see #4444 for context\n");
        let ids: Vec<u32> = owner_cites(&in_description).into_iter().map(|(_, id, _)| id).collect();
        assert_eq!(ids, vec![6908]);
    }
}
