//! The divergence baseline (`crates/reify-spec-conformance/divergence-baseline.txt`):
//! its row grammar, its seeding marker and the one parser every consumer uses.
//!
//! A data row is
//!
//! ```text
//! <fingerprint> :: <sc-xxxxxx> :: #<owner task> :: <description>[ :: l2: esc-N-N]
//! ```
//!
//! where the fingerprint is a [`crate::verdict::Mismatch`] fingerprint (it can
//! contain neither ` :: ` nor `#`, so splitting and owner extraction are
//! unambiguous). Data rows are sorted by LC_ALL=C byte order of the whole line
//! and fingerprints are unique; [`BaselineFile::parse`] holds the committed
//! file to that, and [`BaselineFile::parse_any_order`] is the regenerator's
//! way to repair a misplaced row. `#` comment lines and blank lines are ignored
//! anywhere. `SEEDING_MARKER`, as an exact non-comment line before every data
//! row, arms lane (d) (see `seeding.rs`); a comment that names the token never
//! does.
//!
//! [`owner_cites`] is what reify-audit's PTODO cite ledger calls for lane (c),
//! so the row grammar has exactly one parser.

use crate::anchors::is_anchor_id;
use crate::error::HarnessError;
use crate::layout::BASELINE_PATH;

/// The exact line that arms lane (d).
pub const SEEDING_MARKER: &str = "SEEDING_MARKER";

const SEP: &str = " :: ";

/// An escalation id carried by an L2-ratified post-seed addition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscId(pub String);

/// One baselined divergence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselineRow {
    pub fingerprint: String,
    pub anchor: String,
    pub owner: u32,
    pub description: String,
    pub l2: Option<EscId>,
}

impl BaselineRow {
    /// The row as written in the file.
    pub fn render(&self) -> String {
        let mut line = format!(
            "{}{SEP}{}{SEP}#{}{SEP}{}",
            self.fingerprint, self.anchor, self.owner, self.description
        );
        if let Some(EscId(esc)) = &self.l2 {
            line.push_str(&format!("{SEP}l2: {esc}"));
        }
        line
    }
}

/// A parsed baseline in canonical form: the leading comment/blank header, the
/// marker, then the rows. Comments after the header are accepted but not kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaselineFile {
    pub header: Vec<String>,
    pub marker: bool,
    pub rows: Vec<BaselineRow>,
}

fn is_ignored(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with('#')
}

fn parse_owner(field: &str) -> Option<u32> {
    let digits = field.strip_prefix('#')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn is_esc_id(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("esc-") else {
        return false;
    };
    let mut parts = rest.split('-');
    let ok =
        |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

fn parse_row(line: &str) -> Result<BaselineRow, String> {
    let fields: Vec<&str> = line.split(SEP).collect();
    if !(4..=5).contains(&fields.len()) {
        return Err(format!(
            "expected `fingerprint :: anchor :: #owner :: description[ :: l2: esc-N-N]`, found {} field(s)",
            fields.len()
        ));
    }
    let fingerprint = fields[0];
    if fingerprint.is_empty() || !fingerprint.contains('@') || fingerprint.contains('#') {
        return Err(format!(
            "`{fingerprint}` is not a divergence fingerprint (<fixture>@<kind>…)"
        ));
    }
    if !is_anchor_id(fields[1]) {
        return Err(format!(
            "`{}` is not an sc-[0-9a-f]{{6}} anchor id",
            fields[1]
        ));
    }
    let owner = parse_owner(fields[2])
        .ok_or_else(|| format!("owner `{}` is not a canonical #NNNN task cite", fields[2]))?;
    if fields[3].trim().is_empty() {
        return Err("the description is empty".to_string());
    }
    let l2 = match fields.get(4) {
        None => None,
        Some(f) => match f.strip_prefix("l2: ").filter(|e| is_esc_id(e)) {
            Some(esc) => Some(EscId(esc.to_string())),
            None => return Err(format!("trailing field `{f}` is not `l2: esc-N-N`")),
        },
    };
    Ok(BaselineRow {
        fingerprint: fingerprint.to_string(),
        anchor: fields[1].to_string(),
        owner,
        description: fields[3].to_string(),
        l2,
    })
}

/// Whether [`BaselineFile`] parsing requires the rows in canonical order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowOrder {
    MustBeSorted,
    Any,
}

impl BaselineFile {
    /// Parse a baseline, collecting every malformed line. Rows out of
    /// canonical order are malformed: the committed file is held sorted.
    pub fn parse(text: &str) -> Result<BaselineFile, Vec<HarnessError>> {
        BaselineFile::parse_with(text, RowOrder::MustBeSorted)
    }

    /// [`Self::parse`] that accepts data rows in any order and returns them in
    /// canonical order, so `divergence-baseline-gen --write` can repair a row
    /// added by hand in the wrong place. Every other rule still holds.
    pub fn parse_any_order(text: &str) -> Result<BaselineFile, Vec<HarnessError>> {
        let mut file = BaselineFile::parse_with(text, RowOrder::Any)?;
        file.rows.sort_by_key(BaselineRow::render);
        Ok(file)
    }

    fn parse_with(text: &str, order: RowOrder) -> Result<BaselineFile, Vec<HarnessError>> {
        let mut file = BaselineFile::default();
        let mut errors = Vec::new();
        let mut in_header = true;
        let mut seen_row = false;
        let mut prev_row: Option<&str> = None;
        let mut fingerprints = std::collections::BTreeSet::new();
        let mut err = |line: usize, why: String| {
            errors.push(HarnessError::MalformedArtifact {
                path: BASELINE_PATH.to_string(),
                line,
                why,
            });
        };

        for (idx, raw) in text.lines().enumerate() {
            let line = idx + 1;
            if is_ignored(raw) {
                if in_header {
                    file.header.push(raw.to_string());
                }
                continue;
            }
            in_header = false;
            if raw == SEEDING_MARKER {
                if file.marker {
                    err(line, "SEEDING_MARKER appears twice".to_string());
                } else if seen_row {
                    err(
                        line,
                        "SEEDING_MARKER must precede every data row".to_string(),
                    );
                } else {
                    file.marker = true;
                }
                continue;
            }
            seen_row = true;
            let row = match parse_row(raw) {
                Ok(row) => row,
                Err(why) => {
                    err(line, why);
                    continue;
                }
            };
            if order == RowOrder::MustBeSorted
                && prev_row.is_some_and(|prev| raw.as_bytes() < prev.as_bytes())
            {
                err(
                    line,
                    "data rows are not sorted (LC_ALL=C byte order of the whole line)".to_string(),
                );
            } else if !fingerprints.insert(row.fingerprint.clone()) {
                err(
                    line,
                    format!("fingerprint `{}` is baselined twice", row.fingerprint),
                );
            }
            prev_row = Some(raw);
            file.rows.push(row);
        }
        if errors.is_empty() {
            Ok(file)
        } else {
            Err(errors)
        }
    }

    /// The canonical text: header, marker, rows, each newline-terminated.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for line in &self.header {
            out.push_str(line);
            out.push('\n');
        }
        if self.marker {
            out.push_str(SEEDING_MARKER);
            out.push('\n');
        }
        for row in &self.rows {
            out.push_str(&row.render());
            out.push('\n');
        }
        out
    }
}

/// `(1-based line, owner task id, row text)` for every data row of a baseline
/// whose owner field is a canonical `#NNNN`. Lenient by design: structural
/// validation is the gate's job, and an owner cite on an otherwise malformed
/// row is still a cite whose liveness matters.
pub fn owner_cites(content: &str) -> Vec<(usize, u32, String)> {
    content
        .lines()
        .enumerate()
        .filter(|(_, raw)| !is_ignored(raw) && *raw != SEEDING_MARKER)
        .filter_map(|(idx, raw)| {
            let owner = raw.split(SEP).nth(2).and_then(parse_owner)?;
            Some((idx + 1, owner, raw.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HarnessError;
    use crate::layout::BASELINE_PATH;

    const FP_A: &str = "crates/reify-spec-conformance/fixtures/9.2/a.ri@silent-accept:check";
    const FP_B: &str =
        "crates/reify-spec-conformance/fixtures/9.2/b.ri@missing-diagnostic:ERROR:E_FALLBACK_TYPE";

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
        assert_eq!(
            malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #6908"))),
            2
        );
        assert_eq!(
            malformed_line(&row(&format!("{FP_A} :: 9.2.2 :: #6908 :: d"))),
            2
        );
        assert_eq!(
            malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: 6908 :: d"))),
            2
        );
        assert_eq!(
            malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #69x8 :: d"))),
            2
        );
        assert_eq!(
            malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #6908 ::  "))),
            2
        );
        assert_eq!(
            malformed_line(&row(&format!(
                "{FP_A} :: sc-f3d1cd :: #6908 :: d :: l2: esc-x"
            ))),
            2
        );
        assert_eq!(
            malformed_line(&row(&format!("{FP_A} :: sc-f3d1cd :: #6908 :: d :: note"))),
            2
        );
        assert_eq!(malformed_line(&row(" :: sc-f3d1cd :: #6908 :: d")), 2);
    }

    #[test]
    fn rows_must_be_sorted_and_unique() {
        let unsorted =
            format!("{FP_B} :: sc-000001 :: #6909 :: d\n{FP_A} :: sc-f3d1cd :: #6908 :: d\n");
        assert_eq!(malformed_line(&unsorted), 2);
        let dup = format!("{FP_A} :: sc-000001 :: #6909 :: d\n{FP_A} :: sc-f3d1cd :: #6908 :: d\n");
        assert_eq!(malformed_line(&dup), 2);
    }

    #[test]
    fn parse_any_order_sorts_rows_and_keeps_every_other_rule() {
        let a = format!("{FP_A} :: sc-f3d1cd :: #6908 :: d");
        let b = format!("{FP_B} :: sc-000001 :: #6909 :: d");
        let unsorted = format!("# h\nSEEDING_MARKER\n{b}\n{a}\n");
        let file = BaselineFile::parse_any_order(&unsorted).expect("order is repairable");
        assert_eq!(file.render(), format!("# h\nSEEDING_MARKER\n{a}\n{b}\n"));
        assert_eq!(
            BaselineFile::parse(&file.render()).expect("canonical after sorting"),
            file
        );

        let dup = format!("{b}\n{a}\n{}\n", a.replace("#6908", "#6909"));
        assert!(
            BaselineFile::parse_any_order(&dup).is_err(),
            "a duplicate fingerprint is not an ordering problem"
        );
        assert!(BaselineFile::parse_any_order(&format!("{a} :: note\n")).is_err());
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
                (
                    5,
                    6908,
                    format!(
                        "{FP_A} :: sc-f3d1cd :: #6908 :: comparison with undef accepted silently"
                    )
                ),
                (
                    6,
                    6909,
                    format!(
                        "{FP_B} :: sc-000001 :: #6909 :: fallback type unreported :: l2: esc-6909-4"
                    )
                ),
            ]
        );
        let in_description = format!("{FP_A} :: sc-f3d1cd :: #6908 :: see #4444 for context\n");
        let ids: Vec<u32> = owner_cites(&in_description)
            .into_iter()
            .map(|(_, id, _)| id)
            .collect();
        assert_eq!(ids, vec![6908]);
    }
}
