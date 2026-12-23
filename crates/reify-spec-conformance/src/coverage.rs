//! Spec coverage: which anchored paragraphs of `docs/reify-language-spec.md`
//! the fixture corpus cites, derived ONCE here for its two consumers —
//! reify-audit's PSPEC coverage lane and the `coverage.json` run artifact.
//!
//! * [`SpecOutline::parse`] reads the spec's numbered headings (`##`–`####`,
//!   e.g. `### 9.2 …`) and places every anchor in a section. An anchor line
//!   directly followed by a heading belongs to that heading; any other anchor
//!   belongs to the current heading. Anchors are recognized by
//!   [`anchors::anchor_on_line`] over [`anchors::unfenced_lines`], the same
//!   recognizer and fence walk the [`AnchorIndex`](crate::anchors::AnchorIndex)
//!   reads, so the outline's anchors are exactly the live set.
//! * [`Waivers::parse`] is the one parser of
//!   [`COVERAGE_WAIVERS_PATH`](crate::layout::COVERAGE_WAIVERS_PATH): rows
//!   `sc-xxxxxx :: <reason>`, sorted by id, the reason mandatory.
//! * [`derive`] reports, per section, the covered, uncovered and waived
//!   anchors, plus the numbered sections that hold no anchor at all.
//!
//! "Covered" means cited by at least one corpus fixture's `anchors:`, and it
//! is quantified over ANCHORED paragraphs only (PRD D3): a section with no
//! anchor is listed as unanchored, never as uncovered. Coverage is report-only
//! until the ψ wave, #6789, turns it into a gate.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::anchors::{self, is_anchor_id};

/// A numbered spec heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// `9.2.3`, without any trailing `.`.
    pub number: String,
    /// The count of leading `#`.
    pub level: usize,
    /// 1-based spec line.
    pub line: usize,
}

/// A live anchor and the section it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineAnchor {
    pub id: String,
    /// 1-based spec line of the anchor comment.
    pub line: usize,
    /// The deepest numbered heading the anchor sits under; `None` before the
    /// first numbered heading or under an unnumbered top-level one.
    pub section: Option<String>,
}

/// The spec's numbered headings and where each anchor sits among them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpecOutline {
    sections: Vec<Heading>,
    anchors: Vec<OutlineAnchor>,
    /// Every numbered section holding an anchor in its span.
    anchored: BTreeSet<String>,
}

/// `(level, number)` of an ATX heading line; the number only for a `##`–`####`
/// heading whose first word is a section number.
fn heading(line: &str) -> Option<(usize, Option<&str>)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = line[level..].strip_prefix(' ')?;
    let word = rest.split_whitespace().next().unwrap_or_default();
    let word = word.strip_suffix('.').unwrap_or(word);
    let numbered = (2..=4).contains(&level)
        && !word.is_empty()
        && word
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    Some((level, numbered.then_some(word)))
}

impl SpecOutline {
    pub fn parse(spec: &str) -> SpecOutline {
        let lines: Vec<(usize, &str)> = anchors::unfenced_lines(spec).collect();
        let mut outline = SpecOutline::default();
        // The open headings, outermost first: (level, number if numbered).
        let mut open: Vec<(usize, Option<String>)> = Vec::new();
        // Anchors waiting for the heading on their next line.
        let mut attached: Vec<(String, usize)> = Vec::new();
        for (i, &(line_no, line)) in lines.iter().enumerate() {
            if let Some(id) = anchors::anchor_on_line(line) {
                let next_is_heading = lines.get(i + 1).is_some_and(|&(next_no, next)| {
                    next_no == line_no + 1 && heading(next).is_some()
                });
                if next_is_heading {
                    attached.push((id.to_string(), line_no));
                } else {
                    outline.place(id.to_string(), line_no, &open);
                }
                continue;
            }
            if let Some((level, number)) = heading(line) {
                open.retain(|(open_level, _)| *open_level < level);
                open.push((level, number.map(str::to_string)));
                if let Some(number) = number {
                    outline.sections.push(Heading {
                        number: number.to_string(),
                        level,
                        line: line_no,
                    });
                }
                for (id, anchor_line) in std::mem::take(&mut attached) {
                    outline.place(id, anchor_line, &open);
                }
            }
        }
        outline
    }

    /// Record an anchor under the open headings: it belongs to the deepest
    /// numbered one, and every open numbered heading's span holds it.
    fn place(&mut self, id: String, line: usize, open: &[(usize, Option<String>)]) {
        let numbered: Vec<&String> = open.iter().filter_map(|(_, n)| n.as_ref()).collect();
        self.anchored.extend(numbered.iter().map(|n| n.to_string()));
        self.anchors.push(OutlineAnchor {
            id,
            line,
            section: numbered.last().map(|n| n.to_string()),
        });
    }

    /// The numbered headings, in spec order.
    #[cfg(test)]
    fn sections(&self) -> &[Heading] {
        &self.sections
    }

    /// The live anchors, in spec order.
    pub fn anchors(&self) -> &[OutlineAnchor] {
        &self.anchors
    }

    /// The section `id` belongs to; `None` for an id that is not a live anchor
    /// or that sits under no numbered heading.
    pub fn section_of(&self, id: &str) -> Option<&str> {
        self.anchors
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| a.section.as_deref())
    }

    /// The numbered sections whose span (up to the next heading of the same or
    /// a higher level) holds no anchor, in spec order.
    fn unanchored_sections(&self) -> Vec<&str> {
        self.sections
            .iter()
            .map(|h| h.number.as_str())
            .filter(|n| !self.anchored.contains(*n))
            .collect()
    }
}

/// One coverage-waiver row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiver {
    pub id: String,
    pub reason: String,
    /// 1-based line in the waiver file.
    pub line: usize,
}

/// Why a waiver row is unusable, naming its line in the waiver file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaiverProblem {
    pub line: usize,
    pub why: String,
}

/// The waived anchors: paragraphs no fixture is expected to cite.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Waivers {
    rows: Vec<Waiver>,
}

impl Waivers {
    /// Parse `sc-xxxxxx :: <reason>` rows; `#` comment lines and blank lines
    /// are ignored anywhere. Rows are sorted by id, each id once, and every
    /// row has a reason. Every problem is reported, each naming its line.
    pub fn parse(text: &str) -> Result<Waivers, Vec<WaiverProblem>> {
        let mut rows: Vec<Waiver> = Vec::new();
        let mut problems = Vec::new();
        for (idx, line) in text.lines().enumerate() {
            let line_no = idx + 1;
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            match parse_waiver_row(line) {
                Ok((id, reason)) => {
                    if let Some(prev) = rows.last()
                        && prev.id.as_str() >= id
                    {
                        problems.push(WaiverProblem {
                            line: line_no,
                            why: format!(
                                "`{id}` follows `{}`: rows are sorted by id, each id once",
                                prev.id
                            ),
                        });
                        continue;
                    }
                    rows.push(Waiver {
                        id: id.to_string(),
                        reason: reason.to_string(),
                        line: line_no,
                    });
                }
                Err(why) => problems.push(WaiverProblem { line: line_no, why }),
            }
        }
        if problems.is_empty() {
            Ok(Waivers { rows })
        } else {
            Err(problems)
        }
    }

    /// The rows, in file order (which is id order).
    pub fn rows(&self) -> &[Waiver] {
        &self.rows
    }
}

/// `sc-xxxxxx :: <reason>` → `(id, reason)`.
fn parse_waiver_row(line: &str) -> Result<(&str, &str), String> {
    let Some((id, rest)) = line.split_once(" ::") else {
        return Err(format!("`{line}` is not `sc-xxxxxx :: <reason>`"));
    };
    if !is_anchor_id(id) {
        return Err(format!("`{id}` is not an sc-[0-9a-f]{{6}} anchor id"));
    }
    let reason = match rest.strip_prefix(' ') {
        Some(reason) => reason.trim(),
        None if rest.is_empty() => "",
        None => return Err(format!("`{line}` is not `sc-xxxxxx :: <reason>`")),
    };
    if reason.is_empty() {
        return Err(format!("the waiver of {id} has no reason"));
    }
    Ok((id, reason))
}

/// One section's anchors by coverage state, each list in spec order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SectionCoverage {
    pub section: Option<String>,
    pub covered: Vec<String>,
    pub uncovered: Vec<String>,
    pub waived: Vec<String>,
}

/// Coverage of the spec's anchored paragraphs by the corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CoverageReport {
    /// The sections that hold an anchor of their own, in spec order.
    pub sections: Vec<SectionCoverage>,
    /// The numbered sections whose span (up to the next heading of the same
    /// or a higher level) holds no anchor, in spec order.
    pub unanchored_sections: Vec<String>,
    /// A waiver of an anchor that is not live, or that a fixture cites. Not
    /// rendered into `coverage.json`: it is PSPEC's to report.
    #[serde(skip)]
    pub waiver_problems: Vec<WaiverProblem>,
}

/// Coverage of `outline`'s anchors by the `cited` ids, with `waivers` applied.
/// A cited anchor is covered whatever the waivers say; its waiver is a
/// problem, as is a waiver of an id the outline does not hold.
pub fn derive(
    outline: &SpecOutline,
    cited: &BTreeSet<String>,
    waivers: &Waivers,
) -> CoverageReport {
    let live: BTreeSet<&str> = outline.anchors().iter().map(|a| a.id.as_str()).collect();
    let mut waiver_problems = Vec::new();
    let mut waived: BTreeSet<&str> = BTreeSet::new();
    for w in waivers.rows() {
        let why = if !live.contains(w.id.as_str()) {
            format!("waives {}, which is not a live anchor of the spec", w.id)
        } else if cited.contains(&w.id) {
            format!(
                "waives {}, which a fixture cites: a cited anchor is covered, so drop the waiver",
                w.id
            )
        } else {
            waived.insert(w.id.as_str());
            continue;
        };
        waiver_problems.push(WaiverProblem { line: w.line, why });
    }

    let mut sections: Vec<SectionCoverage> = Vec::new();
    for anchor in outline.anchors() {
        let at = match sections.iter().position(|s| s.section == anchor.section) {
            Some(at) => at,
            None => {
                sections.push(SectionCoverage {
                    section: anchor.section.clone(),
                    covered: vec![],
                    uncovered: vec![],
                    waived: vec![],
                });
                sections.len() - 1
            }
        };
        let entry = &mut sections[at];
        let id = anchor.id.clone();
        if cited.contains(&anchor.id) {
            entry.covered.push(id);
        } else if waived.contains(anchor.id.as_str()) {
            entry.waived.push(id);
        } else {
            entry.uncovered.push(id);
        }
    }

    CoverageReport {
        sections,
        unanchored_sections: outline
            .unanchored_sections()
            .into_iter()
            .map(str::to_string)
            .collect(),
        waiver_problems,
    }
}

/// `coverage.json`: pretty JSON with a trailing newline, sections in spec order.
// G-allow: test-facing pub fn (sole external caller: tests/real_corpus.rs, which writes target/spec-conformance/coverage.json beside results.json); the bins register no fast-tier runner, so no non-test caller writes run artifacts
pub fn render_json(report: &CoverageReport) -> String {
    let mut text = serde_json::to_string_pretty(report).expect("CoverageReport always serializes");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const SPEC: &str = "\
# Title

## 9. Semantics

<!-- sc-anchor: sc-000001 -->
### 9.2 `undef` Semantics

Para.

<!-- sc-anchor: sc-000002 -->
Paragraph anchor.

#### 9.2.1 Arithmetic

```text
<!-- sc-anchor: sc-ffffff -->
### 9.9 Fenced heading
```

<!-- sc-anchor: sc-000003 -->
#### 9.2.2 Comparison

### 9.3 `auto`

## 10. Other
";

    fn cited(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn a_heading_attached_anchor_takes_the_headings_number() {
        let outline = SpecOutline::parse(SPEC);
        assert_eq!(outline.section_of("sc-000001"), Some("9.2"));
        assert_eq!(outline.section_of("sc-000003"), Some("9.2.2"));
    }

    #[test]
    fn a_paragraph_anchor_takes_the_current_headings_number() {
        let outline = SpecOutline::parse(SPEC);
        assert_eq!(outline.section_of("sc-000002"), Some("9.2"));
    }

    #[test]
    fn anchors_and_headings_inside_fences_are_skipped() {
        let outline = SpecOutline::parse(SPEC);
        assert_eq!(outline.section_of("sc-ffffff"), None);
        let ids: Vec<&str> = outline.anchors().iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["sc-000001", "sc-000002", "sc-000003"]);
        let numbers: Vec<&str> = outline
            .sections()
            .iter()
            .map(|h| h.number.as_str())
            .collect();
        assert_eq!(numbers, ["9", "9.2", "9.2.1", "9.2.2", "9.3", "10"]);
    }

    #[test]
    fn each_anchor_records_its_spec_line() {
        let outline = SpecOutline::parse(SPEC);
        let lines: Vec<(&str, usize)> = outline
            .anchors()
            .iter()
            .map(|a| (a.id.as_str(), a.line))
            .collect();
        assert_eq!(
            lines,
            [("sc-000001", 5), ("sc-000002", 10), ("sc-000003", 20)]
        );
    }

    #[test]
    fn unanchored_sections_are_those_whose_span_holds_no_anchor() {
        let outline = SpecOutline::parse(SPEC);
        // `9` is anchored through 9.2, inside its span; 9.2.1's span ends at
        // 9.2.2's heading, whose attached anchor belongs to 9.2.2.
        assert_eq!(outline.unanchored_sections(), ["9.2.1", "9.3", "10"]);
    }

    #[test]
    fn an_unnumbered_heading_keeps_its_numbered_ancestors_section() {
        let spec = "\
### 4.1 Entities

#### `param` -- Value Parameters

<!-- sc-anchor: sc-00000a -->
A paragraph under an unnumbered heading.

## Appendix

<!-- sc-anchor: sc-00000b -->
Under an unnumbered top-level heading.
";
        let outline = SpecOutline::parse(spec);
        assert_eq!(outline.section_of("sc-00000a"), Some("4.1"));
        assert_eq!(outline.section_of("sc-00000b"), None);
        assert!(outline.unanchored_sections().is_empty());
    }

    #[test]
    fn sorted_waiver_rows_and_comments_parse() {
        let text = "# header naming sc-000009 is a comment\n\
                    sc-000002 :: needs the kernel tier\n\
                    \n\
                    sc-000005 :: tooling, not semantics\n";
        let waivers = Waivers::parse(text).expect("valid waivers");
        let rows: Vec<(&str, &str, usize)> = waivers
            .rows()
            .iter()
            .map(|w| (w.id.as_str(), w.reason.as_str(), w.line))
            .collect();
        assert_eq!(
            rows,
            [
                ("sc-000002", "needs the kernel tier", 2),
                ("sc-000005", "tooling, not semantics", 4),
            ]
        );
    }

    #[test]
    fn malformed_waiver_files_are_rejected_naming_the_line() {
        for (text, bad_line, needle) in [
            ("sc-000002 :: \n", 1, "reason"),
            ("sc-000002 ::\n", 1, "reason"),
            ("# c\nsc-000005 :: b\nsc-000002 :: a\n", 3, "sorted"),
            ("sc-000002 :: a\nsc-000002 :: b\n", 2, "sorted"),
            ("sc-XYZ :: why\n", 1, "sc-"),
            ("sc-000002 why\n", 1, "::"),
        ] {
            let problems = Waivers::parse(text).expect_err(text);
            assert_eq!(problems.len(), 1, "{text:?}: {problems:#?}");
            assert_eq!(problems[0].line, bad_line, "{text:?}");
            assert!(
                problems[0].why.contains(needle),
                "{text:?}: `{}` must mention {needle}",
                problems[0].why
            );
        }
    }

    #[test]
    fn derive_reports_covered_uncovered_and_waived_per_section() {
        let outline = SpecOutline::parse(SPEC);
        let waivers = Waivers::parse("sc-000003 :: needs a kernel\n").expect("valid");
        let report = derive(&outline, &cited(&["sc-000001", "sc-999999"]), &waivers);
        assert_eq!(
            report.sections,
            vec![
                SectionCoverage {
                    section: Some("9.2".to_string()),
                    covered: vec!["sc-000001".to_string()],
                    uncovered: vec!["sc-000002".to_string()],
                    waived: vec![],
                },
                SectionCoverage {
                    section: Some("9.2.2".to_string()),
                    covered: vec![],
                    uncovered: vec![],
                    waived: vec!["sc-000003".to_string()],
                },
            ]
        );
        assert_eq!(report.unanchored_sections, ["9.2.1", "9.3", "10"]);
        assert!(report.waiver_problems.is_empty(), "{report:#?}");
    }

    #[test]
    fn a_waiver_of_a_non_live_or_cited_anchor_is_a_waiver_problem() {
        let outline = SpecOutline::parse(SPEC);
        let waivers = Waivers::parse("sc-000001 :: cited anyway\nsc-0dead0 :: not in the spec\n")
            .expect("valid grammar");
        let report = derive(&outline, &cited(&["sc-000001"]), &waivers);
        let problems: Vec<(usize, bool, bool)> = report
            .waiver_problems
            .iter()
            .map(|p| {
                (
                    p.line,
                    p.why.contains("sc-000001"),
                    p.why.contains("sc-0dead0"),
                )
            })
            .collect();
        assert_eq!(problems, [(1, true, false), (2, false, true)]);
        // A cited anchor counts as covered, never as waived.
        assert_eq!(report.sections[0].covered, ["sc-000001"]);
        assert!(report.sections.iter().all(|s| s.waived.is_empty()));
    }

    #[test]
    fn render_json_is_stable_and_per_section() {
        let outline = SpecOutline::parse(SPEC);
        let waivers = Waivers::parse("sc-000003 :: needs a kernel\n").expect("valid");
        let report = derive(&outline, &cited(&["sc-000001"]), &waivers);
        let text = render_json(&report);
        assert!(text.ends_with('\n'));
        assert_eq!(text, render_json(&report), "rendering is deterministic");
        let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(
            value,
            serde_json::json!({
                "sections": [
                    {
                        "section": "9.2",
                        "covered": ["sc-000001"],
                        "uncovered": ["sc-000002"],
                        "waived": [],
                    },
                    {
                        "section": "9.2.2",
                        "covered": [],
                        "uncovered": [],
                        "waived": ["sc-000003"],
                    },
                ],
                "unanchored_sections": ["9.2.1", "9.3", "10"],
            })
        );
    }
}
