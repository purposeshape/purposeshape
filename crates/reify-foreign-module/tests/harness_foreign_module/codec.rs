//! The header codec and its value types, through the public API: one renderer
//! and one parser for a generated module's `// reify:` records, and the
//! body-sha256 integrity check they share.

use reify_core::ModulePath;
use reify_foreign_module::{
    DigestParseError, FreshnessKey, GENERATOR_VERSION, GeneratedModule, HEADER_FORMAT, HeaderError,
    IdentityTable, Integrity, ModuleHeader, OccurrenceRecord, OmittedRecord, ProductKey,
    ProductRecord, ReaderVersion, ReaderVersionParseError, Rematch, RematchedRecord, RetiredRecord,
    Sha256Digest, render_module,
};

/// FIPS 180-2 appendix B.1: SHA-256("abc").
const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

/// A vendor product name holding every character a hand-written field
/// grammar would trip on: a space, `@`, `#`, `=`, a double quote, non-ASCII.
const AWKWARD_PRODUCT: &str = "Bolt \"M8\" @ #2 = Gehäuse";
const AWKWARD_INSTANCE: &str = "Ecke @ 1 # = \"a\" ü";

const BODY: &str = "module site.generated.container\n\npub structure def Assembly {\n}\n";

fn key(name: &str, dedupe: u32) -> ProductKey {
    ProductKey {
        name: name.to_string(),
        dedupe,
    }
}

fn sample_header() -> ModuleHeader {
    ModuleHeader {
        format: HEADER_FORMAT,
        generator: GENERATOR_VERSION,
        reader: ReaderVersion { major: 7, minor: 8 },
        module: ModulePath::from_dotted("site.generated.container").unwrap(),
        source: "../vendor/container.step".to_string(),
        source_sha256: Sha256Digest::of(b"container step bytes"),
        occt_soname: "7.8".to_string(),
        regenerated_at: "2026-12-04T00:00:00Z".to_string(),
    }
}

/// One record of every kind, every name awkward.
fn sample_identity() -> IdentityTable {
    let container = key("Container", 1);
    let awkward = key(AWKWARD_PRODUCT, 1);
    IdentityTable {
        products: vec![
            ProductRecord {
                structure: "Container".to_string(),
                product: container.clone(),
                diagonal_mm: None,
            },
            ProductRecord {
                structure: "Bolt_M8_2_Geh_use".to_string(),
                product: awkward.clone(),
                diagonal_mm: Some(268.05),
            },
        ],
        occurrences: vec![OccurrenceRecord {
            scope: container.clone(),
            id: "ecke_1".to_string(),
            instance: AWKWARD_INSTANCE.to_string(),
            product: awkward.clone(),
            at_mm: [0.0, 800.0, -12.5],
        }],
        retired: vec![
            RetiredRecord::Occurrence {
                scope: container.clone(),
                id: "corner_casting_4".to_string(),
                instance: "CornerCasting-4 = old @ #".to_string(),
                product: awkward.clone(),
                retired_at: "2026-11-01T00:00:00Z".to_string(),
            },
            RetiredRecord::Product {
                structure: "Old_Part".to_string(),
                product: key("Old \"Part\"", 2),
                retired_at: "2026-11-01T00:00:00Z".to_string(),
            },
        ],
        rematched: vec![
            RematchedRecord {
                scope: container.clone(),
                id: "ecke_1".to_string(),
                reason: Rematch::ByPlacement { distance_mm: 0.0 },
                previous_instance: "Ecke-1".to_string(),
                instance: AWKWARD_INSTANCE.to_string(),
                previous_at_mm: [0.0, 800.0, -12.5],
                at_mm: [0.0, 800.0, -12.5],
                rematched_at: "2026-11-02T00:00:00Z".to_string(),
            },
            RematchedRecord {
                scope: container,
                id: "corner_casting_2".to_string(),
                reason: Rematch::MovedBeyondBound {
                    distance_mm: 500.0,
                    bound_mm: 268.05,
                },
                previous_instance: "CornerCasting-2".to_string(),
                instance: "CornerCasting-2".to_string(),
                previous_at_mm: [1000.0, 0.0, 0.0],
                at_mm: [1500.0, 0.0, 0.0],
                rematched_at: "2026-11-02T00:00:00Z".to_string(),
            },
        ],
        omitted: vec![OmittedRecord {
            product: key("Label", 1),
        }],
    }
}

fn sample_text() -> String {
    render_module(&sample_header(), &sample_identity(), BODY)
}

/// Replaces `from` with `to` inside the one line that contains `marker`,
/// leaving every other line byte-identical.
fn edit_line(text: &str, marker: &str, from: &str, to: &str) -> String {
    let mut hits = 0;
    let edited: Vec<String> = text
        .split_inclusive('\n')
        .map(|line| {
            if line.contains(marker) {
                hits += 1;
                assert!(line.contains(from), "{from:?} not on the {marker:?} line");
                line.replacen(from, to, 1)
            } else {
                line.to_string()
            }
        })
        .collect();
    assert_eq!(hits, 1, "exactly one line must contain {marker:?}");
    edited.concat()
}

fn remove_line(text: &str, marker: &str) -> String {
    let kept: Vec<&str> = text
        .split_inclusive('\n')
        .filter(|line| !line.contains(marker))
        .collect();
    assert_eq!(
        kept.len() + 1,
        text.split_inclusive('\n').count(),
        "exactly one line must contain {marker:?}"
    );
    kept.concat()
}

/// The 0-based index of the first line containing `marker`.
fn line_index(lines: &[&str], marker: &str) -> usize {
    lines
        .iter()
        .position(|line| line.contains(marker))
        .unwrap_or_else(|| panic!("no line contains {marker:?}"))
}

/// `text` with a copy of the line containing `copied` inserted after the
/// line containing `after`, and the copy's 1-based line number.
fn with_copied_line(text: &str, copied: &str, after: &str) -> (String, usize) {
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    let copy = lines[line_index(&lines, copied)];
    let at = line_index(&lines, after) + 1;
    lines.insert(at, copy);
    (lines.concat(), at + 1)
}

fn parse_err(text: &str) -> HeaderError {
    match GeneratedModule::parse(text) {
        Ok(_) => panic!("expected a HeaderError, but the text parsed:\n{text}"),
        Err(error) => error,
    }
}

#[test]
fn sha256_of_abc_is_the_fips_vector_and_round_trips_through_its_hex() {
    let digest = Sha256Digest::of(b"abc");
    assert_eq!(digest.to_string(), ABC_SHA256);
    assert_eq!(ABC_SHA256.parse::<Sha256Digest>(), Ok(digest));
}

#[test]
fn sha256_hex_must_be_exactly_64_lowercase_hex_characters() {
    let short = &ABC_SHA256[..63];
    let long = format!("{ABC_SHA256}0");
    let non_hex = format!("{}z", &ABC_SHA256[..63]);
    let uppercase = ABC_SHA256.to_uppercase();
    for input in [
        short,
        long.as_str(),
        non_hex.as_str(),
        uppercase.as_str(),
        "",
    ] {
        let error: DigestParseError = input
            .parse::<Sha256Digest>()
            .expect_err(&format!("{input:?} must be rejected"));
        assert_eq!(error.input, input);
        assert!(error.to_string().contains(input), "{error}");
    }
}

#[test]
fn reader_version_keeps_major_minor_of_a_version_or_soname_suffix() {
    assert_eq!(
        "7.8".parse::<ReaderVersion>(),
        Ok(ReaderVersion { major: 7, minor: 8 })
    );
    assert_eq!(
        "7.9.3".parse::<ReaderVersion>(),
        Ok(ReaderVersion { major: 7, minor: 9 })
    );
    assert_eq!(ReaderVersion { major: 7, minor: 8 }.to_string(), "7.8");
}

#[test]
fn reader_version_rejects_text_that_is_not_major_dot_minor() {
    for input in ["7", "x.8", "", "7.", ".8", "7.8.x"] {
        let error: ReaderVersionParseError = input
            .parse::<ReaderVersion>()
            .expect_err(&format!("{input:?} must be rejected"));
        assert_eq!(error.input, input);
    }
}

#[test]
fn render_then_parse_returns_the_same_header_and_identity_table() {
    let header = sample_header();
    let identity = sample_identity();
    let text = render_module(&header, &identity, BODY);

    let module = GeneratedModule::parse(&text).expect("a rendered module parses");
    assert_eq!(module.header(), &header);
    assert_eq!(module.identity(), &identity);
    assert_eq!(module.integrity(), Integrity::Intact);
    assert_eq!(
        module.freshness_key(),
        FreshnessKey {
            source_sha256: header.source_sha256,
            generator: GENERATOR_VERSION,
            reader: ReaderVersion { major: 7, minor: 8 },
        }
    );
    assert_eq!(module.module_key(), &header.module);
    assert_eq!(module.source(), "../vendor/container.step");
}

#[test]
fn rendered_module_is_banner_then_records_then_a_blank_line_then_the_body() {
    let text = sample_text();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("// "), "{}", lines[0]);
    assert!(!lines[0].starts_with("// reify:"), "{}", lines[0]);
    assert!(lines[1].starts_with("// reify: {"), "{}", lines[1]);
    assert!(lines[1].contains("\"record\":\"preamble\""), "{}", lines[1]);
    assert!(
        lines[2].contains("\"record\":\"body-sha256\""),
        "{}",
        lines[2]
    );
    assert!(text.ends_with(&format!("\n\n{BODY}")), "{text}");
}

#[test]
fn rendering_is_deterministic() {
    assert_eq!(sample_text(), sample_text());
}

#[test]
fn an_edited_body_byte_is_reported_with_both_digests() {
    let text = sample_text();
    let edited = edit_line(&text, "pub structure def Assembly", "Assembly", "Assemblx");
    let module = GeneratedModule::parse(&edited).expect("an edited body still parses");
    match module.integrity() {
        Integrity::Edited { recorded, actual } => assert_ne!(recorded, actual),
        Integrity::Intact => panic!("a changed body byte must not be Intact"),
    }
}

#[test]
fn an_edited_identity_record_is_inside_the_hashed_region() {
    let text = sample_text();
    let edited = edit_line(&text, "\"record\":\"occurrence\"", "800.0", "801.0");
    let module = GeneratedModule::parse(&edited).expect("the edited record still decodes");
    assert!(
        matches!(module.integrity(), Integrity::Edited { .. }),
        "an identity record edit must be detected"
    );
}

#[test]
fn the_preamble_is_outside_the_hashed_region() {
    let text = sample_text();
    let edited = edit_line(
        &text,
        "\"record\":\"preamble\"",
        "2026-12-04T00:00:00Z",
        "2026-12-05T00:00:00Z",
    );
    let module = GeneratedModule::parse(&edited).expect("the edited preamble decodes");
    assert_eq!(module.integrity(), Integrity::Intact);
    assert_eq!(module.header().regenerated_at, "2026-12-05T00:00:00Z");
}

#[test]
fn a_module_checked_out_with_crlf_line_endings_is_intact() {
    let crlf = sample_text().replace('\n', "\r\n");
    let module = GeneratedModule::parse(&crlf).expect("a CRLF module parses");
    assert_eq!(module.integrity(), Integrity::Intact);
    assert_eq!(module.header(), &sample_header());
    assert_eq!(module.identity(), &sample_identity());
}

#[test]
fn an_edit_under_crlf_line_endings_is_still_detected() {
    let crlf = sample_text().replace('\n', "\r\n");
    let edited = edit_line(&crlf, "pub structure def Assembly", "Assembly", "Assemblx");
    let module = GeneratedModule::parse(&edited).expect("an edited body still parses");
    assert!(
        matches!(module.integrity(), Integrity::Edited { .. }),
        "an edit is an edit whatever the line endings"
    );
}

#[test]
fn a_hand_written_module_has_no_header() {
    let error = parse_err("module site.part\n\nstructure def Part {\n}\n");
    assert!(matches!(error, HeaderError::NoHeader), "{error:?}");
}

#[test]
fn a_record_line_whose_json_does_not_decode_is_rejected_with_its_line() {
    let text = format!("// banner\n// reify: {{not json\n\n{BODY}");
    let error = parse_err(&text);
    assert!(
        matches!(error, HeaderError::InvalidRecord { line: 2, .. }),
        "{error:?}"
    );
}

#[test]
fn a_missing_preamble_is_rejected() {
    let text = remove_line(&sample_text(), "\"record\":\"preamble\"");
    let error = parse_err(&text);
    assert!(
        matches!(error, HeaderError::PreambleNotFirst { .. }),
        "{error:?}"
    );
}

#[test]
fn a_preamble_that_is_not_the_first_record_is_rejected() {
    let text = sample_text();
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut swapped = lines.clone();
    swapped.swap(1, 2);
    let error = parse_err(&swapped.concat());
    assert!(
        matches!(error, HeaderError::PreambleNotFirst { .. }),
        "{error:?}"
    );
}

#[test]
fn a_missing_body_digest_is_rejected() {
    let text = remove_line(&sample_text(), "\"record\":\"body-sha256\"");
    let error = parse_err(&text);
    assert!(matches!(error, HeaderError::BodyDigestMissing), "{error:?}");
}

#[test]
fn an_identity_record_out_of_kind_order_is_misplaced() {
    let text = sample_text();
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    let occurrence = lines.remove(line_index(&lines, "\"record\":\"occurrence\""));
    lines.insert(line_index(&lines, "\"record\":\"product\""), occurrence);
    let first_product_line = line_index(&lines, "\"record\":\"product\"") + 1;

    let error = parse_err(&lines.concat());
    assert_eq!(
        error,
        HeaderError::MisplacedRecord {
            line: first_product_line
        }
    );
    assert!(
        error
            .to_string()
            .starts_with(&format!("line {first_product_line}:")),
        "{error}"
    );
}

#[test]
fn a_second_preamble_or_body_digest_is_misplaced() {
    for copied in ["\"record\":\"preamble\"", "\"record\":\"body-sha256\""] {
        let (text, line) = with_copied_line(&sample_text(), copied, "\"record\":\"product\"");
        assert_eq!(
            parse_err(&text),
            HeaderError::MisplacedRecord { line },
            "a second {copied} record"
        );
    }
}

#[test]
fn an_unknown_format_is_rejected_with_the_found_value() {
    let header = ModuleHeader {
        format: 99,
        ..sample_header()
    };
    let error = parse_err(&render_module(&header, &sample_identity(), BODY));
    assert!(
        matches!(error, HeaderError::UnsupportedFormat { found: 99 }),
        "{error:?}"
    );
}

#[test]
fn an_unknown_record_tag_is_rejected_with_the_tag() {
    let text = sample_text();
    let marker = "\"record\":\"omitted\"";
    let with_unknown = text
        .split_inclusive('\n')
        .flat_map(|line| {
            if line.contains(marker) {
                vec![
                    line.to_string(),
                    "// reify: {\"record\":\"mystery\"}\n".to_string(),
                ]
            } else {
                vec![line.to_string()]
            }
        })
        .collect::<String>();
    let error = parse_err(&with_unknown);
    match error {
        HeaderError::UnknownRecord { tag, .. } => assert_eq!(tag, "mystery"),
        other => panic!("expected UnknownRecord, got {other:?}"),
    }
}
