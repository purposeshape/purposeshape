//! Behaviour tests for PVAC, the INV-PD-2 result-field vacuity gate, driven
//! only through the public `reify_audit::pvac::check` entry point.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pvac`
//!
//! Each case builds a [`RepoFixture`] over a tempdir: the stdlib `.ri` file
//! whose structures declare the result fields, the C1′ declarations and C1′-2
//! registry entries PVAC reads, and the tracked listing `check` is handed.
//! Without a status source no owner's liveness is checked, so each allowlist
//! and registry entry is a Low naming its owner; the owner-lane cases supply
//! a census and corpus through `tests/common/task_store.rs`.

mod common;

use reify_audit::kind::{Kind, PvacKind};
use reify_audit::pvac::{self, PvacRun};
use reify_audit::test_support::RepoFixture;
use reify_audit::{EvidenceRef, Finding, Pattern, Severity, Subject};
use tempfile::TempDir;

const STDLIB_RES: &str = "crates/reify-compiler/stdlib/res.ri";
const DECL: &str = "crates/demo/src/decl.rs";

/// The stdlib: `Res` (a, b, c) at line 1 and `Other` (x) at line 7.
const RES_RI: &str = "structure def Res {\n\
    \x20   param a : Int = 1\n\
    \x20   param b : Int = 2\n\
    \x20   param c : Int = 3\n\
    }\n\
    \n\
    structure def Other {\n\
    \x20   param x : Int = 1\n\
    }\n";

/// The CLEAN declaration of `demo::produce` for `Res`, its header at line 4:
/// `a` populated, `b` degraded (no upgrade), `c` allowlisted to #1.
const CLEAN_DECL: &str = r#"use reify_ir::field_disposition::{AllowlistedField, DegradedField, FieldDispositionDeclaration};

#[rustfmt::skip]
pub(crate) const DEMO_RES_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "demo::produce",
    structure: "Res",
    populated: &[
        "a",
    ],
    degraded: &[
        DegradedField { field: "b", reason: "the demo solve never computes it", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "c", owner: 1 },
    ],
};
"#;

/// The declaration's header line in [`CLEAN_DECL`].
const HEADER: usize = 4;
/// The line of the degraded `b` entry in [`CLEAN_DECL`].
const B_LINE: usize = 11;
/// The line of the allowlisted `c` entry in [`CLEAN_DECL`].
const C_LINE: usize = 14;

/// `base` with `from` replaced by `to`; `from` must occur in it exactly once.
fn edited(base: &str, from: &str, to: &str) -> String {
    assert_eq!(
        base.matches(from).count(),
        1,
        "the fixture edit {from:?} must match exactly once"
    );
    base.replacen(from, to, 1)
}

/// Every finding is a PVAC finding.
fn assert_all_pvac(findings: &[Finding]) {
    for finding in findings {
        assert_eq!(finding.pattern(), Pattern::PVac, "{finding:?}");
    }
}

/// The High findings.
fn highs(findings: &[Finding]) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.severity() == Severity::High)
        .collect()
}

/// The findings of `kind`.
fn of_kind(findings: &[Finding], kind: PvacKind) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.kind() == Kind::PVac(kind))
        .collect()
}

/// PVAC over `stdlib` (as the one stdlib file) and `decl` (as [`DECL`]),
/// with no status source.
fn run_structural(stdlib: &str, decl: &str) -> Vec<Finding> {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(STDLIB_RES, stdlib).write(DECL, decl);
    let run: PvacRun = fixture.run(pvac::check);
    assert_all_pvac(&run.findings);
    run.findings
}

/// The one High of `findings`, which must be of `kind`, at line `line` of
/// [`DECL`], with a detail naming every one of `named`.
fn assert_only_high(findings: &[Finding], kind: PvacKind, line: usize, named: &[&str]) {
    let highs = highs(findings);
    assert_eq!(highs.len(), 1, "exactly one High: {findings:#?}");
    let finding = highs[0];
    assert_eq!(finding.kind(), Kind::PVac(kind), "{finding:#?}");
    assert_eq!(finding.subject(), &Subject::Path(DECL.to_string()));
    assert_eq!(finding.line(), Some(line), "{finding:#?}");
    for name in named {
        assert!(
            finding.detail().contains(name),
            "the {} detail must name {name:?}: {:?}",
            kind.token(),
            finding.detail()
        );
    }
}

/// The CLEAN declaration partitions `Res`: no High, and its one allowlisted
/// field is the one Low, naming `Res.c` and its owner, unchecked.
#[test]
fn a_clean_declaration_reports_only_its_allowlist_entry() {
    let findings = run_structural(RES_RI, CLEAN_DECL);
    assert!(highs(&findings).is_empty(), "{findings:#?}");
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let entry = &findings[0];
    assert_eq!(entry.kind(), Kind::PVac(PvacKind::AllowlistEntry));
    assert_eq!(entry.severity(), Severity::Low);
    assert_eq!(entry.subject(), &Subject::Path(DECL.to_string()));
    assert_eq!(entry.line(), Some(C_LINE));
    for name in ["Res.c", "#1", "not checked"] {
        assert!(entry.detail().contains(name), "{name:?}: {:?}", entry.detail());
    }
}

/// V1 (mode a): a declared field no set names reds at the header, its symbol
/// the field, citing the structure def.
#[test]
fn v1_a_field_in_no_set_is_field_in_no_set_at_the_header() {
    let decl = edited(CLEAN_DECL, "        \"a\",\n", "");
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::FieldInNoSet,
        HEADER,
        &["demo::produce", "Res.a", STDLIB_RES],
    );
    let finding = highs(&findings)[0];
    assert_eq!(
        finding.evidence().first(),
        Some(&EvidenceRef::FileLine {
            path: DECL.to_string(),
            line: HEADER,
            symbol: Some("Res.a".to_string()),
        })
    );
    assert!(
        finding.evidence().contains(&EvidenceRef::FileLine {
            path: STDLIB_RES.to_string(),
            line: 1,
            symbol: Some("Res".to_string()),
        }),
        "a field-in-no-set finding cites the structure def: {:#?}",
        finding.evidence()
    );
}

/// V2 (mode b): a listed field the structure does not declare reds at the
/// entry's line.
#[test]
fn v2_a_listed_field_the_structure_lacks_is_field_not_on_structure() {
    let decl = edited(CLEAN_DECL, "        \"a\",\n", "        \"a\",\n        \"z\",\n");
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::FieldNotOnStructure,
        HEADER + 5,
        &["demo::produce", "Res.z", "populated"],
    );
}

/// V2 (mode b): an allowlisted field the structure lost reds at its entry.
#[test]
fn v2_an_allowlisted_field_the_structure_lost_is_field_not_on_structure() {
    let stdlib = edited(RES_RI, "    param c : Int = 3\n", "");
    let findings = run_structural(&stdlib, CLEAN_DECL);
    assert_only_high(
        &findings,
        PvacKind::FieldNotOnStructure,
        C_LINE,
        &["Res.c", "allowlisted"],
    );
}

/// V5 (mode d): a field in two sets reds at the header, naming both sets
/// and their lines.
#[test]
fn v5_a_field_in_two_sets_is_sets_overlap() {
    let decl = edited(CLEAN_DECL, "        \"a\",\n", "        \"a\",\n        \"b\",\n");
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::SetsOverlap,
        HEADER,
        &[
            "Res.b",
            &format!("populated (line {})", HEADER + 5),
            &format!("degraded (line {})", B_LINE + 1),
        ],
    );
}

/// A declaration for a structure the stdlib lacks reds at its header.
#[test]
fn a_declaration_for_a_structure_the_stdlib_lacks_is_structure_not_in_stdlib() {
    let decl = edited(CLEAN_DECL, "structure: \"Res\"", "structure: \"Missing\"");
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::StructureNotInStdlib,
        HEADER,
        &["demo::produce", "Missing"],
    );
}

/// A degraded reason holding a brace breaks α's one-line, brace-free form.
#[test]
fn a_degraded_reason_holding_a_brace_is_reason_malformed() {
    let decl = edited(
        CLEAN_DECL,
        "reason: \"the demo solve never computes it\"",
        "reason: \"the demo solve never computes {it}\"",
    );
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(&findings, PvacKind::ReasonMalformed, B_LINE, &["Res.b"]);
}
