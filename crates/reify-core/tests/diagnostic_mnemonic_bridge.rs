//! The E_*/W_* mnemonic ↔ `DiagnosticCode` bridge (spec-conformance ι, #6907).
//!
//! `DiagnosticCode::MNEMONICS` is the ONE home of the PRD-prose mnemonics.
//! `mnemonic()` returns a code's first row (its primary spelling) and
//! `from_mnemonic()` accepts any row. A code may carry several rows (a
//! severity-dependent spelling such as `ShellTooThick`'s `E_`/`W_` pair), but
//! a mnemonic string names exactly one code. These tests pin the table: each
//! mnemonic maps to one code, every row is mnemonic-shaped and resolves, and
//! `mnemonic()` round-trips through `from_mnemonic()`.

use std::collections::BTreeMap;

use reify_core::DiagnosticCode;
use strum::VariantArray;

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
