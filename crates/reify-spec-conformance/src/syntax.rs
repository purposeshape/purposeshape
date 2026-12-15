#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HarnessError;
    use reify_core::Severity;

    const FILE: &str = "crates/reify-spec-conformance/fixtures/9.2/probe.ri";

    fn errors(text: &str) -> Vec<HarnessError> {
        parse_lines(FILE, text).1
    }

    fn only_error(text: &str) -> HarnessError {
        let errs = errors(text);
        assert_eq!(errs.len(), 1, "expected exactly one error, got {errs:#?}");
        errs.into_iter().next().unwrap()
    }

    #[test]
    fn header_directives_are_collected_with_their_lines() {
        let (parsed, errs) = parse_lines(
            FILE,
            "// leading comment\n\n//@ tier: fast\n//@ anchors: sc-f3d1cd, sc-000001\nlet x = 1\n",
        );
        assert!(errs.is_empty(), "{errs:#?}");
        assert_eq!(
            parsed.directives,
            vec![
                DirectiveLine { key: "tier".into(), value: "fast".into(), line: 3 },
                DirectiveLine {
                    key: "anchors".into(),
                    value: "sc-f3d1cd, sc-000001".into(),
                    line: 4,
                },
            ]
        );
    }

    #[test]
    fn directive_after_the_first_source_line_is_misplaced() {
        match only_error("//@ tier: fast\nlet x = 1\n\n//@ mode: accept\n") {
            HarnessError::MisplacedDirective { file, line } => {
                assert_eq!((file.as_str(), line), (FILE, 4));
            }
            other => panic!("expected MisplacedDirective, got {other:?}"),
        }
    }

    #[test]
    fn malformed_directive_lines_are_reported_with_their_lines() {
        for (text, bad_line) in [
            ("//@tier: fast\n", 1),        // no space after //@
            ("\n//@ Tier: fast\n", 2),     // uppercase key
            ("//@ tier fast\n", 1),        // missing colon
            ("//@ tier:\n", 1),            // empty value
            ("//@ tier:   \n", 1),         // whitespace-only value
            ("// x\n//@ : fast\n", 2),     // empty key
        ] {
            match only_error(text) {
                HarnessError::MalformedDirective { file, line, .. } => {
                    assert_eq!((file.as_str(), line), (FILE, bad_line), "{text:?}");
                }
                other => panic!("{text:?}: expected MalformedDirective, got {other:?}"),
            }
        }
    }

    #[test]
    fn trailing_annotation_binds_to_its_own_line() {
        let (parsed, errs) = parse_lines(FILE, "let a = 1\nlet b = f(a) //~ ERROR E_X\n");
        assert!(errs.is_empty(), "{errs:#?}");
        assert_eq!(
            parsed.annotations,
            vec![RawAnnotation {
                severity: Severity::Error,
                mnemonic: "E_X".into(),
                bound_line: 2,
                line: 2,
            }]
        );
    }

    #[test]
    fn standalone_annotation_binds_to_the_nearest_preceding_source_line() {
        let text = "\
let a = 1
let b = f(a) //~ ERROR E_FIRST

// an ordinary comment
//~ WARN W_SECOND
   //~ ERROR E_THIRD
let c = 2
//~ WARN W_FOURTH
";
        let (parsed, errs) = parse_lines(FILE, text);
        assert!(errs.is_empty(), "{errs:#?}");
        let bound: Vec<(&str, usize, usize)> = parsed
            .annotations
            .iter()
            .map(|a| (a.mnemonic.as_str(), a.bound_line, a.line))
            .collect();
        assert_eq!(
            bound,
            vec![("E_FIRST", 2, 2), ("W_SECOND", 2, 5), ("E_THIRD", 2, 6), ("W_FOURTH", 7, 8)]
        );
        assert_eq!(parsed.annotations[1].severity, Severity::Warning);
    }

    #[test]
    fn annotation_before_any_source_line_is_unbound() {
        match only_error("//@ tier: fast\n//~ ERROR E_X\nlet a = 1\n") {
            HarnessError::UnboundAnnotation { file, line } => {
                assert_eq!((file.as_str(), line), (FILE, 2));
            }
            other => panic!("expected UnboundAnnotation, got {other:?}"),
        }
    }

    #[test]
    fn malformed_annotations_are_reported_with_their_lines() {
        for (text, bad_line) in [
            ("let a = 1\n//~ ERR E_X\n", 2),           // unknown severity word
            ("let a = 1 //~ ERROR e_x\n", 1),          // lowercase mnemonic
            ("let a = 1\n//~ ERROR\n", 2),             // no mnemonic
            ("let a = 1 //~ ERROR E_X trailing\n", 1), // trailing junk
            ("let a = 1\n//~ERROR E_X\n", 2),          // no space after //~
            ("let a = 1 //~ ERROR X_FOO\n", 1),        // not an E_/W_ mnemonic
        ] {
            match only_error(text) {
                HarnessError::MalformedAnnotation { file, line, .. } => {
                    assert_eq!((file.as_str(), line), (FILE, bad_line), "{text:?}");
                }
                other => panic!("{text:?}: expected MalformedAnnotation, got {other:?}"),
            }
        }
    }

    #[test]
    fn severity_word_must_match_the_mnemonic_prefix() {
        for (text, mnemonic) in [
            ("let a = 1 //~ ERROR W_FOO\n", "W_FOO"),
            ("let a = 1\n//~ WARN E_BAR\n", "E_BAR"),
        ] {
            match only_error(text) {
                HarnessError::SeverityPrefixMismatch { file, mnemonic: m, .. } => {
                    assert_eq!((file.as_str(), m.as_str()), (FILE, mnemonic));
                }
                other => panic!("{text:?}: expected SeverityPrefixMismatch, got {other:?}"),
            }
        }
    }

    #[test]
    fn every_error_is_collected_not_just_the_first() {
        let errs = errors("//@tier: fast\n//~ ERROR E_X\nlet a = 1\n//@ mode: accept\n");
        assert_eq!(errs.len(), 3, "{errs:#?}");
    }

    #[test]
    fn evidence_fixture_yields_seven_directives_and_two_bound_annotations() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/prd-gate/fixtures/spec_conformance_directive_block.ri"
        );
        let text = std::fs::read_to_string(path).expect("evidence fixture is readable");
        let (parsed, errs) = parse_lines("tests/prd-gate/fixtures/spec_conformance_directive_block.ri", &text);
        assert!(errs.is_empty(), "{errs:#?}");
        assert_eq!(parsed.directives.len(), 7);
        let solid_line = text
            .lines()
            .position(|l| l.contains("let solid = box(w, w, w)"))
            .expect("the evidence fixture's box line")
            + 1;
        assert_eq!(parsed.annotations.len(), 2);
        assert!(parsed.annotations.iter().all(|a| a.bound_line == solid_line));
    }
}
