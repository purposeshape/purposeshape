//! The E_*/W_* mnemonic ↔ `DiagnosticCode` bridge (spec-conformance ι, #6907).
//!
//! Two layers:
//!
//! * **The table** — `DiagnosticCode::MNEMONICS` is the ONE bridge table.
//!   `mnemonic()` returns a code's first row (its primary spelling) and
//!   `from_mnemonic()` accepts any row. A code may carry several rows (a
//!   severity-dependent spelling such as `ShellTooThick`'s `E_`/`W_`), but a
//!   mnemonic string names exactly one code.
//! * **The reconciler** — the mnemonics predate the bridge as prose in each
//!   variant's doc comment, and the table is hand-seeded from that prose
//!   (names cannot generate it: `Shadowing` is `W_SHADOW`). `reconcile` binds
//!   the two together on TOKEN SETS only: it reads the `[EW]_[A-Z0-9_]+`
//!   identifiers of each variant's `///` block and never compares wording, so
//!   rewording or rewrapping a doc never reds it; adding, removing or renaming
//!   a mnemonic identifier does.
//!
//! Rules (each seeded-fire below):
//!   R1 every mnemonic the table maps to `v` appears in `v`'s doc tokens;
//!   R2 every doc token of `v` is mapped to `v`, mapped to another variant
//!      (a cross-reference), or listed in [`DOC_MENTIONS_NOT_CODES`];
//!   R3 every ledger entry is live: its token is still in that variant's doc
//!      AND is mapped to no variant (a stale entry reds, so the ledger shrinks);
//!   R4 the parsed variant-name set equals the expected universe (parser
//!      anti-vacuity: a parse that silently skips variants would pass R1–R3).

use std::collections::{BTreeMap, BTreeSet};

use reify_core::DiagnosticCode;
use strum::VariantArray;

/// Doc tokens that look like mnemonics but name no `DiagnosticCode`.
/// `(variant, token, reason)`. R3 keeps every entry live.
const DOC_MENTIONS_NOT_CODES: &[(&str, &str, &str)] = &[
    (
        "UnresolvedFunction",
        "E_UNRESOLVED_FUNCTION",
        "future Error spelling once #5997 flips the severity; today the code is W_UNRESOLVED_FUNCTION",
    ),
    (
        "RelateStaticUnverifiable",
        "W_RELATE_NO_AUTO",
        "a dropped mnemonic the doc names only to disambiguate; no variant carries it",
    ),
];

// ── Table-level checks ──────────────────────────────────────────────────────

fn is_mnemonic_shaped(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 2
        && (b[0] == b'E' || b[0] == b'W')
        && b[1] == b'_'
        && b[2..]
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'_')
}

/// Every mnemonic the table maps to more than one code, with those codes.
fn duplicate_mnemonics(
    table: &[(DiagnosticCode, &'static str)],
) -> Vec<(&'static str, Vec<DiagnosticCode>)> {
    let mut by_mnemonic: BTreeMap<&'static str, Vec<DiagnosticCode>> = BTreeMap::new();
    for (code, m) in table {
        let codes = by_mnemonic.entry(m).or_default();
        if !codes.contains(code) {
            codes.push(*code);
        }
    }
    by_mnemonic
        .into_iter()
        .filter(|(_, codes)| codes.len() > 1)
        .collect()
}

#[test]
fn real_table_maps_each_mnemonic_to_one_code() {
    let dups = duplicate_mnemonics(DiagnosticCode::MNEMONICS);
    assert!(
        dups.is_empty(),
        "mnemonics bridged to several codes: {dups:?}"
    );
}

#[test]
fn duplicate_detector_fires_on_a_synthetic_collision() {
    let table: &[(DiagnosticCode, &'static str)] = &[
        (DiagnosticCode::GeometryUnbounded, "E_SAME"),
        (DiagnosticCode::FallbackType, "E_SAME"),
        (DiagnosticCode::FallbackType, "E_FALLBACK_TYPE"),
    ];
    let dups = duplicate_mnemonics(table);
    assert_eq!(
        dups,
        vec![(
            "E_SAME",
            vec![
                DiagnosticCode::GeometryUnbounded,
                DiagnosticCode::FallbackType
            ]
        )]
    );
}

#[test]
fn every_row_is_mnemonic_shaped() {
    assert!(
        !DiagnosticCode::MNEMONICS.is_empty(),
        "the bridge table is empty"
    );
    for (code, m) in DiagnosticCode::MNEMONICS {
        assert!(
            is_mnemonic_shaped(m),
            "{code:?} row `{m}` is not ^[EW]_[A-Z0-9_]+$"
        );
    }
}

#[test]
fn from_mnemonic_resolves_every_row() {
    for (code, m) in DiagnosticCode::MNEMONICS {
        assert_eq!(DiagnosticCode::from_mnemonic(m), Some(*code), "row `{m}`");
    }
}

#[test]
fn mnemonic_round_trips_and_is_the_first_row() {
    let mut bridged = 0usize;
    for v in DiagnosticCode::VARIANTS {
        let first_row = DiagnosticCode::MNEMONICS
            .iter()
            .find(|(c, _)| c == v)
            .map(|(_, m)| *m);
        assert_eq!(
            v.mnemonic(),
            first_row,
            "{v:?}: mnemonic() is not its first row"
        );
        if let Some(m) = v.mnemonic() {
            bridged += 1;
            assert_eq!(
                DiagnosticCode::from_mnemonic(m),
                Some(*v),
                "{v:?} via `{m}`"
            );
        }
    }
    assert!(bridged > 0, "no variant is bridged");
}

#[test]
fn spot_pairs_resolve() {
    for (m, code) in [
        ("E_GEOMETRY_UNBOUNDED", DiagnosticCode::GeometryUnbounded),
        (
            "E_SHADOWED_NAME_TRAIT_OBLIGATION",
            DiagnosticCode::ShadowedNameTraitObligation,
        ),
        ("E_FALLBACK_TYPE", DiagnosticCode::FallbackType),
        ("W_SHADOW", DiagnosticCode::Shadowing),
        ("E_SHELL_TOO_THICK", DiagnosticCode::ShellTooThick),
        ("W_SHELL_TOO_THICK", DiagnosticCode::ShellTooThick),
    ] {
        assert_eq!(DiagnosticCode::from_mnemonic(m), Some(code), "`{m}`");
    }
    assert_eq!(
        DiagnosticCode::ShellTooThick.mnemonic(),
        Some("E_SHELL_TOO_THICK")
    );
    assert_eq!(DiagnosticCode::from_mnemonic("E_NO_SUCH_MNEMONIC"), None);
}

// ── The doc-comment reconciler ──────────────────────────────────────────────

/// `[EW]_[A-Z0-9_]+` identifiers in `line`, with regex `\b` semantics on both
/// sides (word chars are ASCII alphanumerics and `_`).
fn mnemonic_tokens(line: &str) -> Vec<String> {
    let b = line.as_bytes();
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let starts = (b[i] == b'E' || b[i] == b'W')
            && i + 2 < b.len()
            && b[i + 1] == b'_'
            && (i == 0 || !is_word(b[i - 1]));
        if starts {
            let mut j = i + 2;
            while j < b.len()
                && (b[j].is_ascii_uppercase() || b[j].is_ascii_digit() || b[j] == b'_')
            {
                j += 1;
            }
            if j > i + 2 && (j == b.len() || !is_word(b[j])) {
                out.push(line[i..j].to_string());
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// Parse the `pub enum DiagnosticCode { ... }` block of `source` into
/// variant name → the mnemonic tokens of its preceding `///` lines.
fn parse_enum_docs(source: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    let mut lines = source.lines();
    for line in lines.by_ref() {
        if line.starts_with("pub enum DiagnosticCode") {
            break;
        }
    }
    let mut doc: BTreeSet<String> = BTreeSet::new();
    for line in lines {
        if line == "}" {
            break;
        }
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("///") {
            doc.extend(mnemonic_tokens(rest));
            continue;
        }
        if t.is_empty() || t.starts_with("//") || t.starts_with("#[") {
            continue;
        }
        let name = t.trim_end_matches(',');
        if !name.is_empty()
            && name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && name.chars().all(|c| c.is_ascii_alphanumeric())
        {
            out.insert(name.to_string(), std::mem::take(&mut doc));
        }
    }
    out
}

#[derive(Debug, PartialEq)]
enum Violation {
    /// R1: the table maps `mnemonic` to `variant`, but its doc names only `doc`.
    TableNotInDoc {
        variant: String,
        mnemonic: String,
        doc: Vec<String>,
    },
    /// R2: `variant`'s doc names `token`, which no row maps and no ledger entry excuses.
    DocTokenUnbridged { variant: String, token: String },
    /// R3: a ledger entry whose token left the doc or became a real mnemonic.
    StaleLedgerEntry {
        variant: String,
        token: String,
        why: &'static str,
    },
    /// R4: the parse and the expected universe disagree on the variant set.
    ParseMismatch {
        missing: Vec<String>,
        unexpected: Vec<String>,
    },
}

fn reconcile(
    source: &str,
    table: &[(DiagnosticCode, &'static str)],
    ledger: &[(&str, &str, &str)],
    universe: &[DiagnosticCode],
) -> Vec<Violation> {
    let parsed = parse_enum_docs(source);
    let name_of = |c: &DiagnosticCode| format!("{c:?}");
    let universe_names: BTreeSet<String> = universe.iter().map(name_of).collect();
    let mapped: BTreeMap<&str, String> = table.iter().map(|(c, m)| (*m, name_of(c))).collect();
    let mut out = Vec::new();

    // R4
    let parsed_names: BTreeSet<String> = parsed.keys().cloned().collect();
    let missing: Vec<String> = universe_names.difference(&parsed_names).cloned().collect();
    let unexpected: Vec<String> = parsed_names.difference(&universe_names).cloned().collect();
    if !missing.is_empty() || !unexpected.is_empty() {
        out.push(Violation::ParseMismatch {
            missing,
            unexpected,
        });
    }

    for (variant, doc) in &parsed {
        if !universe_names.contains(variant) {
            continue;
        }
        // R1
        for (code, m) in table {
            if &name_of(code) == variant && !doc.contains(*m) {
                out.push(Violation::TableNotInDoc {
                    variant: variant.clone(),
                    mnemonic: m.to_string(),
                    doc: doc.iter().cloned().collect(),
                });
            }
        }
        // R2
        for token in doc {
            let bridged = mapped.contains_key(token.as_str());
            let excused = ledger.iter().any(|(v, t, _)| v == variant && t == token);
            if !bridged && !excused {
                out.push(Violation::DocTokenUnbridged {
                    variant: variant.clone(),
                    token: token.clone(),
                });
            }
        }
    }

    // R3
    for (variant, token, _reason) in ledger {
        let in_doc = parsed.get(*variant).is_some_and(|d| d.contains(*token));
        if !in_doc {
            out.push(Violation::StaleLedgerEntry {
                variant: variant.to_string(),
                token: token.to_string(),
                why: "the token is no longer in that variant's doc",
            });
        } else if mapped.contains_key(token) {
            out.push(Violation::StaleLedgerEntry {
                variant: variant.to_string(),
                token: token.to_string(),
                why: "the token is now a bridged mnemonic",
            });
        }
    }
    out
}

const DIAGNOSTICS_RS: &str = include_str!("../src/diagnostics.rs");

#[test]
fn real_docs_reconcile_with_the_bridge() {
    let violations = reconcile(
        DIAGNOSTICS_RS,
        DiagnosticCode::MNEMONICS,
        DOC_MENTIONS_NOT_CODES,
        DiagnosticCode::VARIANTS,
    );
    assert!(
        violations.is_empty(),
        "doc comments and DiagnosticCode::MNEMONICS disagree:\n{violations:#?}"
    );
}

#[test]
fn real_parse_is_not_vacuous() {
    let parsed = parse_enum_docs(DIAGNOSTICS_RS);
    assert_eq!(parsed.len(), DiagnosticCode::VARIANTS.len());
    assert!(
        parsed.values().any(|d| !d.is_empty()),
        "no variant doc carries a token"
    );
}

const SNIPPET: &str = "\
pub enum DiagnosticCode {
    /// The PRD-prose mnemonic is `E_GEOMETRY_UNBOUNDED`.
    GeometryUnbounded,
    // a section comment naming W_NOT_A_DOC is not a doc line
    /// Mnemonic `E_FALLBACK_TYPE`; see also `E_GEOMETRY_UNBOUNDED`.
    FallbackType,
}
";

const SNIPPET_UNIVERSE: &[DiagnosticCode] = &[
    DiagnosticCode::GeometryUnbounded,
    DiagnosticCode::FallbackType,
];

#[test]
fn synthetic_clean_snippet_reconciles() {
    let table: &[(DiagnosticCode, &'static str)] = &[
        (DiagnosticCode::GeometryUnbounded, "E_GEOMETRY_UNBOUNDED"),
        (DiagnosticCode::FallbackType, "E_FALLBACK_TYPE"),
    ];
    assert_eq!(reconcile(SNIPPET, table, &[], SNIPPET_UNIVERSE), vec![]);
}

#[test]
fn r1_fires_when_the_table_disagrees_with_the_doc() {
    let table: &[(DiagnosticCode, &'static str)] = &[
        (DiagnosticCode::GeometryUnbounded, "E_GEOMETRY_UNBOUNDEDX"),
        (DiagnosticCode::FallbackType, "E_FALLBACK_TYPE"),
    ];
    let v = reconcile(SNIPPET, table, &[], SNIPPET_UNIVERSE);
    assert!(
        v.contains(&Violation::TableNotInDoc {
            variant: "GeometryUnbounded".into(),
            mnemonic: "E_GEOMETRY_UNBOUNDEDX".into(),
            doc: vec!["E_GEOMETRY_UNBOUNDED".into()],
        }),
        "{v:#?}"
    );
}

#[test]
fn r2_fires_on_an_unbridged_doc_token() {
    let table: &[(DiagnosticCode, &'static str)] =
        &[(DiagnosticCode::FallbackType, "E_FALLBACK_TYPE")];
    let v = reconcile(SNIPPET, table, &[], SNIPPET_UNIVERSE);
    assert!(
        v.contains(&Violation::DocTokenUnbridged {
            variant: "GeometryUnbounded".into(),
            token: "E_GEOMETRY_UNBOUNDED".into(),
        }),
        "{v:#?}"
    );
    // The cross-reference in FallbackType's doc is unbridged too.
    assert!(v.contains(&Violation::DocTokenUnbridged {
        variant: "FallbackType".into(),
        token: "E_GEOMETRY_UNBOUNDED".into(),
    }));
}

#[test]
fn r2_accepts_a_ledgered_mention() {
    let table: &[(DiagnosticCode, &'static str)] =
        &[(DiagnosticCode::FallbackType, "E_FALLBACK_TYPE")];
    let ledger: &[(&str, &str, &str)] = &[
        ("GeometryUnbounded", "E_GEOMETRY_UNBOUNDED", "synthetic"),
        ("FallbackType", "E_GEOMETRY_UNBOUNDED", "synthetic"),
    ];
    assert_eq!(reconcile(SNIPPET, table, ledger, SNIPPET_UNIVERSE), vec![]);
}

#[test]
fn r3_fires_on_a_stale_ledger_entry() {
    let table: &[(DiagnosticCode, &'static str)] = &[
        (DiagnosticCode::GeometryUnbounded, "E_GEOMETRY_UNBOUNDED"),
        (DiagnosticCode::FallbackType, "E_FALLBACK_TYPE"),
    ];
    // Token absent from the doc.
    let gone: &[(&str, &str, &str)] = &[("FallbackType", "W_LONG_GONE", "synthetic")];
    let v = reconcile(SNIPPET, table, gone, SNIPPET_UNIVERSE);
    assert!(
        matches!(v.as_slice(), [Violation::StaleLedgerEntry { variant, token, .. }]
            if variant == "FallbackType" && token == "W_LONG_GONE"),
        "{v:#?}"
    );
    // Token now bridged.
    let bridged: &[(&str, &str, &str)] = &[("FallbackType", "E_FALLBACK_TYPE", "synthetic")];
    let v = reconcile(SNIPPET, table, bridged, SNIPPET_UNIVERSE);
    assert!(
        matches!(v.as_slice(), [Violation::StaleLedgerEntry { token, why, .. }]
            if token == "E_FALLBACK_TYPE" && why.contains("bridged")),
        "{v:#?}"
    );
}

#[test]
fn r4_fires_when_the_parse_misses_a_variant() {
    let table: &[(DiagnosticCode, &'static str)] = &[
        (DiagnosticCode::GeometryUnbounded, "E_GEOMETRY_UNBOUNDED"),
        (DiagnosticCode::FallbackType, "E_FALLBACK_TYPE"),
    ];
    let universe = &[
        DiagnosticCode::GeometryUnbounded,
        DiagnosticCode::FallbackType,
        DiagnosticCode::Shadowing,
    ];
    let v = reconcile(SNIPPET, table, &[], universe);
    assert_eq!(
        v,
        vec![Violation::ParseMismatch {
            missing: vec!["Shadowing".into()],
            unexpected: vec![]
        }]
    );
}

#[test]
fn section_comments_are_not_doc_lines() {
    let parsed = parse_enum_docs(SNIPPET);
    assert!(parsed.values().all(|d| !d.contains("W_NOT_A_DOC")));
}

#[test]
fn token_scanner_uses_word_boundaries() {
    assert_eq!(
        mnemonic_tokens("`E_FOO_BAR`: and W_BAZ."),
        vec!["E_FOO_BAR", "W_BAZ"]
    );
    assert!(mnemonic_tokens("XE_FOO E_Foo E_").is_empty());
    assert_eq!(mnemonic_tokens("(E_A1_2)"), vec!["E_A1_2"]);
}
