//! Spec coverage (step-1 RED: the tests below name the surface step 2 builds).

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
        let waivers =
            Waivers::parse("sc-000001 :: cited anyway\nsc-0dead0 :: not in the spec\n")
                .expect("valid grammar");
        let report = derive(&outline, &cited(&["sc-000001"]), &waivers);
        let problems: Vec<(usize, bool, bool)> = report
            .waiver_problems
            .iter()
            .map(|p| (p.line, p.why.contains("sc-000001"), p.why.contains("sc-0dead0")))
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
