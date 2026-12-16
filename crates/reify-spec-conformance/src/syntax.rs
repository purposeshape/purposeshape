//! The fixture LINE grammar: `//@ key: value` directive lines and `//~`
//! annotations, with their placement rules. No key, anchor or mnemonic
//! resolution happens here — that is `fixture.rs`'s job — so this layer
//! accepts any well-formed key and any `[EW]_[A-Z0-9_]+` mnemonic.
//!
//! * The HEADER is the run of leading lines that are blank or `//` comments.
//!   A directive is a header line matching `^//@ [a-z-]+: <non-empty value>`;
//!   a `//@` line after the first source line is misplaced.
//! * A TRAILING annotation `<code> //~ ERROR E_X` binds to its own line. A
//!   STANDALONE one `^\s*//~ (ERROR|WARN) [EW]_[A-Z0-9_]+` binds to the nearest
//!   preceding source line (blank, comment-only and annotation-only lines are
//!   not source lines). `ERROR` takes an `E_` mnemonic and `WARN` a `W_` one.

use reify_core::Severity;

use crate::error::HarnessError;

/// One `//@ key: value` line of a fixture's header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectiveLine {
    pub key: String,
    pub value: String,
    /// 1-based.
    pub line: usize,
}

/// One `//~` annotation, before mnemonic resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAnnotation {
    pub severity: Severity,
    pub mnemonic: String,
    /// The 1-based source line the expectation applies to.
    pub bound_line: usize,
    /// The 1-based line the annotation is written on.
    pub line: usize,
}

/// Everything the line grammar extracts from one fixture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedLines {
    pub directives: Vec<DirectiveLine>,
    pub annotations: Vec<RawAnnotation>,
}

/// Parse `text` (the fixture at repo-relative `file`) into directive lines and
/// bound annotations, collecting every error rather than stopping at the first.
pub fn parse_lines(file: &str, text: &str) -> (ParsedLines, Vec<HarnessError>) {
    let mut parsed = ParsedLines::default();
    let mut errors = Vec::new();
    let mut in_header = true;
    let mut last_source: Option<usize> = None;

    for (idx, raw) in text.lines().enumerate() {
        let line = idx + 1;
        let trimmed = raw.trim();

        if let Some(pos) = raw.find("//~") {
            let code = raw[..pos].trim();
            let standalone = code.is_empty();
            if !standalone && code.starts_with("//") {
                errors.push(HarnessError::MalformedAnnotation {
                    file: file.to_string(),
                    line,
                    why: "`//~` inside a comment fits neither the trailing nor the standalone \
                          placement"
                        .to_string(),
                });
                continue;
            }
            if !standalone {
                in_header = false;
                last_source = Some(line);
            }
            let (severity, mnemonic) = match parse_annotation(&raw[pos + 3..]) {
                Ok(pair) => pair,
                Err(why) => {
                    errors.push(HarnessError::MalformedAnnotation {
                        file: file.to_string(),
                        line,
                        why,
                    });
                    continue;
                }
            };
            let prefix_ok = match severity {
                Severity::Error => mnemonic.starts_with("E_"),
                _ => mnemonic.starts_with("W_"),
            };
            if !prefix_ok {
                errors.push(HarnessError::SeverityPrefixMismatch {
                    file: file.to_string(),
                    line,
                    severity: severity_word(severity).to_string(),
                    mnemonic,
                });
                continue;
            }
            match last_source {
                Some(bound_line) => parsed.annotations.push(RawAnnotation {
                    severity,
                    mnemonic,
                    bound_line,
                    line,
                }),
                None => errors.push(HarnessError::UnboundAnnotation {
                    file: file.to_string(),
                    line,
                }),
            }
            continue;
        }

        if trimmed.starts_with("//@") {
            if !in_header {
                errors.push(HarnessError::MisplacedDirective {
                    file: file.to_string(),
                    line,
                });
                continue;
            }
            match parse_directive(raw) {
                Ok((key, value)) => parsed.directives.push(DirectiveLine { key, value, line }),
                Err(why) => errors.push(HarnessError::MalformedDirective {
                    file: file.to_string(),
                    line,
                    why,
                }),
            }
            continue;
        }

        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        in_header = false;
        last_source = Some(line);
    }
    (parsed, errors)
}

/// The annotation's severity word as written (`ERROR` / `WARN`).
pub fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "ERROR",
        _ => "WARN",
    }
}

/// `^//@ [a-z-]+: <non-empty value>` → (key, trimmed value).
fn parse_directive(raw: &str) -> Result<(String, String), String> {
    let line = raw.trim_end();
    let rest = line.strip_prefix("//@ ").ok_or_else(|| {
        "a directive starts at column 0 with `//@ ` (one space after `//@`)".to_string()
    })?;
    let (key, value) = rest
        .split_once(':')
        .ok_or_else(|| "expected `//@ key: value` (no `:` found)".to_string())?;
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
        return Err(format!(
            "directive key `{key}` is not lowercase kebab ([a-z-]+)"
        ));
    }
    let value = value
        .strip_prefix(' ')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("directive `{key}` has no value after `: `"))?;
    Ok((key.to_string(), value.to_string()))
}

/// The text after `//~` → (severity, mnemonic), or why it is malformed.
fn parse_annotation(after: &str) -> Result<(Severity, String), String> {
    let body = after.strip_prefix(' ').ok_or_else(|| {
        "expected `//~ ERROR E_*` or `//~ WARN W_*` (one space after `//~`)".to_string()
    })?;
    let mut words = body.split_whitespace();
    let severity = match words.next() {
        Some("ERROR") => Severity::Error,
        Some("WARN") => Severity::Warning,
        Some(other) => return Err(format!("severity `{other}` is neither ERROR nor WARN")),
        None => return Err("no severity after `//~`".to_string()),
    };
    let mnemonic = words
        .next()
        .ok_or_else(|| "no mnemonic after the severity".to_string())?;
    if !is_mnemonic(mnemonic) {
        return Err(format!("`{mnemonic}` is not an [EW]_[A-Z0-9_]+ mnemonic"));
    }
    if let Some(junk) = words.next() {
        return Err(format!("unexpected text `{junk}` after the mnemonic"));
    }
    Ok((severity, mnemonic.to_string()))
}

/// `^[EW]_[A-Z0-9_]+$`.
pub fn is_mnemonic(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 2
        && (b[0] == b'E' || b[0] == b'W')
        && b[1] == b'_'
        && b[2..]
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'_')
}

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
                DirectiveLine {
                    key: "tier".into(),
                    value: "fast".into(),
                    line: 3
                },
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
            ("//@tier: fast\n", 1),    // no space after //@
            ("\n//@ Tier: fast\n", 2), // uppercase key
            ("//@ tier fast\n", 1),    // missing colon
            ("//@ tier:\n", 1),        // empty value
            ("//@ tier:   \n", 1),     // whitespace-only value
            ("// x\n//@ : fast\n", 2), // empty key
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
            vec![
                ("E_FIRST", 2, 2),
                ("W_SECOND", 2, 5),
                ("E_THIRD", 2, 6),
                ("W_FOURTH", 7, 8)
            ]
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
                HarnessError::SeverityPrefixMismatch {
                    file, mnemonic: m, ..
                } => {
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
        let (parsed, errs) = parse_lines(
            "tests/prd-gate/fixtures/spec_conformance_directive_block.ri",
            &text,
        );
        assert!(errs.is_empty(), "{errs:#?}");
        assert_eq!(parsed.directives.len(), 7);
        let solid_line = text
            .lines()
            .position(|l| l.contains("let solid = box(w, w, w)"))
            .expect("the evidence fixture's box line")
            + 1;
        assert_eq!(parsed.annotations.len(), 2);
        assert!(
            parsed
                .annotations
                .iter()
                .all(|a| a.bound_line == solid_line)
        );
    }
}
