//! Behaviour tests for PSPEC, driven only through the public
//! `reify_audit::pspec::check` entry point over a [`RepoFixture`] mini repo:
//! a spec with numbered headings and anchors, its tombstone sidecar, section
//! fixtures under `crates/reify-spec-conformance/fixtures/`, the coverage
//! waivers and the divergence baseline.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pspec`
//!
//! Kind assertions filter on the kind, so one kind's findings cannot perturb
//! another's counts.

mod common;

use common::task_store::open;
use reify_audit::kind::{Kind, PspecKind, PtodoKind};
use reify_audit::task_rows::DbUse;
use reify_audit::test_support::RepoFixture;
use reify_audit::{AuditContext, Finding, Pattern, Severity, TrackedFiles, pspec, ptodo};

const SPEC: &str = "docs/reify-language-spec.md";
const TOMBSTONES: &str = "docs/reify-language-spec.tombstones";
const WAIVERS: &str = "crates/reify-spec-conformance/coverage-waivers.txt";
const BASELINE: &str = "crates/reify-spec-conformance/divergence-baseline.txt";
const FIXTURES: &str = "crates/reify-spec-conformance/fixtures";

/// `pspec::check` composed as the CLI dispatcher composes it: PTODO's
/// liveness verdicts over the baseline handed in as the owner verdicts.
fn pspec_check(ctx: &AuditContext, tracked: &TrackedFiles) -> (Vec<Finding>, DbUse) {
    pspec::check(
        ctx,
        tracked,
        ptodo::ledger_liveness(ctx, tracked, pspec::OWNER_LEDGER),
    )
}

/// Lines: sc-000001 at 5 (attached to 9.2), sc-000002 at 8, sc-000003 at 11,
/// sc-000004 at 14; 9.3 and 10 hold no anchor.
const SPEC_TEXT: &str = "\
# Spec

## 9. Semantics

<!-- sc-anchor: sc-000001 -->
### 9.2 `undef` Semantics

<!-- sc-anchor: sc-000002 -->
A covered paragraph.

<!-- sc-anchor: sc-000003 -->
An uncovered paragraph.

<!-- sc-anchor: sc-000004 -->
A waived paragraph.

### 9.3 `auto`

## 10. Other
";

const TOMBSTONES_TEXT: &str = "# retired ids\nsc-0dead0 2026-08-27 retired for the test\n";
const WAIVERS_TEXT: &str = "# waivers\nsc-000004 :: needs the kernel tier\n";
const BASELINE_TEXT: &str = "# Divergence baseline.\n";

/// A section fixture whose anchors line (line 2) cites `anchors`.
fn fixture(anchors: &str) -> String {
    format!(
        "// a fixture\n//@ anchors: {anchors}\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n"
    )
}

/// The clean mini repo: one fixture citing sc-000001 and sc-000002.
fn clean_repo(root: &std::path::Path) -> RepoFixture<'_> {
    repo_with_baseline(root, BASELINE_TEXT)
}

/// The clean mini repo with `baseline` as its divergence baseline. Written
/// once: [`RepoFixture::write`] tracks a path again when it overwrites it, and
/// PTODO reads every tracked listing entry.
fn repo_with_baseline<'a>(root: &'a std::path::Path, baseline: &str) -> RepoFixture<'a> {
    let mut repo = RepoFixture::new(root);
    repo.write(SPEC, SPEC_TEXT)
        .write(TOMBSTONES, TOMBSTONES_TEXT)
        .write(WAIVERS, WAIVERS_TEXT)
        .write(BASELINE, baseline)
        .write(
            &format!("{FIXTURES}/9.2/clean.ri"),
            &fixture("sc-000001, sc-000002"),
        );
    repo
}

/// PSPEC over the fixture's default context (no status source).
fn findings_of(repo: &RepoFixture<'_>) -> Vec<Finding> {
    let (findings, db) = repo.run(pspec_check);
    assert_eq!(db, DbUse::NotRead, "no status source, so no status read");
    findings
}

fn of_kind(findings: &[Finding], kind: PspecKind) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.kind() == Kind::PSpec(kind))
        .collect()
}

fn highs(findings: &[Finding]) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.severity() == Severity::High)
        .collect()
}

#[test]
fn every_finding_is_a_pspec_finding() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = clean_repo(tmp.path());
    repo.write(&format!("{FIXTURES}/9.2/bad.ri"), &fixture("sc-999999"));
    let findings = findings_of(&repo);
    assert!(!findings.is_empty());
    for f in &findings {
        assert_eq!(f.pattern(), Pattern::PSpec, "{f:?}");
    }
}

#[test]
fn seeded_fire_a_dangling_cite_is_one_high_at_the_anchors_line() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = clean_repo(tmp.path());
    let bad = format!("{FIXTURES}/9.2/dangling.ri");
    repo.write(&bad, &fixture("sc-000002, sc-999999"));
    let findings = findings_of(&repo);
    let dangling = of_kind(&findings, PspecKind::DanglingAnchorCite);
    assert_eq!(dangling.len(), 1, "{findings:#?}");
    let f = dangling[0];
    assert_eq!(f.severity(), Severity::High);
    assert_eq!(f.subject_key(), bad);
    assert_eq!(f.line(), Some(2), "the fixture's `//@ anchors:` line");
    assert!(
        f.summary().starts_with("dangling-anchor-cite: "),
        "{}",
        f.summary()
    );
    assert!(f.detail().contains("sc-999999"), "{}", f.detail());
    assert_eq!(highs(&findings).len(), 1, "{findings:#?}");
}

#[test]
fn seeded_fire_a_tombstoned_cite_is_one_high() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = clean_repo(tmp.path());
    let bad = format!("{FIXTURES}/9.2/tombstoned.ri");
    repo.write(&bad, &fixture("sc-0dead0"));
    let findings = findings_of(&repo);
    let tombstoned = of_kind(&findings, PspecKind::TombstonedAnchorCite);
    assert_eq!(tombstoned.len(), 1, "{findings:#?}");
    let f = tombstoned[0];
    assert_eq!(f.severity(), Severity::High);
    assert_eq!(f.subject_key(), bad);
    assert_eq!(f.line(), Some(2));
    assert!(f.detail().contains("sc-0dead0"), "{}", f.detail());
    assert!(of_kind(&findings, PspecKind::DanglingAnchorCite).is_empty());
    assert_eq!(highs(&findings).len(), 1, "{findings:#?}");
}

#[test]
fn clean_control_has_no_high() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = clean_repo(tmp.path());
    let findings = findings_of(&repo);
    assert!(highs(&findings).is_empty(), "{findings:#?}");
}

#[test]
fn an_uncovered_anchor_is_low_at_its_spec_line() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = clean_repo(tmp.path());
    let findings = findings_of(&repo);
    let uncovered = of_kind(&findings, PspecKind::UncoveredAnchor);
    assert_eq!(uncovered.len(), 1, "only sc-000003: {findings:#?}");
    let f = uncovered[0];
    assert_eq!(f.severity(), Severity::Low);
    assert_eq!(f.subject_key(), SPEC);
    assert_eq!(f.line(), Some(11));
    assert!(f.detail().contains("sc-000003"), "{}", f.detail());
}

#[test]
fn a_waived_anchor_yields_no_uncovered_finding() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = clean_repo(tmp.path());
    let findings = findings_of(&repo);
    assert!(
        !findings.iter().any(|f| f.detail().contains("sc-000004")),
        "{findings:#?}"
    );
}

#[test]
fn unanchored_sections_are_one_low_finding_naming_them() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = clean_repo(tmp.path());
    let findings = findings_of(&repo);
    let unanchored = of_kind(&findings, PspecKind::UnanchoredSections);
    assert_eq!(unanchored.len(), 1, "{findings:#?}");
    let f = unanchored[0];
    assert_eq!(f.severity(), Severity::Low);
    assert_eq!(f.subject_key(), SPEC);
    assert!(f.detail().contains("9.3, 10"), "{}", f.detail());
    assert!(
        !f.detail().contains("9.2"),
        "9.2 holds anchors: {}",
        f.detail()
    );
}

#[test]
fn a_waiver_row_with_no_reason_is_medium() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = clean_repo(tmp.path());
    repo.write(WAIVERS, "# waivers\nsc-000004 ::\n");
    let findings = findings_of(&repo);
    let invalid = of_kind(&findings, PspecKind::CoverageWaiverInvalid);
    assert_eq!(invalid.len(), 1, "{findings:#?}");
    let f = invalid[0];
    assert_eq!(f.severity(), Severity::Medium);
    assert_eq!(f.subject_key(), WAIVERS);
    assert!(f.detail().contains("line 2"), "{}", f.detail());
}

#[test]
fn a_waiver_of_a_cited_or_non_live_anchor_is_medium() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = clean_repo(tmp.path());
    repo.write(
        WAIVERS,
        "sc-000002 :: cited anyway\nsc-000004 :: needs the kernel tier\nsc-0dead0 :: retired\n",
    );
    let findings = findings_of(&repo);
    let invalid = of_kind(&findings, PspecKind::CoverageWaiverInvalid);
    assert_eq!(invalid.len(), 2, "{findings:#?}");
    assert!(invalid[0].detail().contains("sc-000002"), "{invalid:#?}");
    assert!(invalid[1].detail().contains("sc-0dead0"), "{invalid:#?}");
}

#[test]
fn an_unreadable_waiver_file_is_medium_and_coverage_still_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = RepoFixture::new(tmp.path());
    repo.write(SPEC, SPEC_TEXT)
        .write(TOMBSTONES, TOMBSTONES_TEXT)
        .write(BASELINE, BASELINE_TEXT)
        .write(&format!("{FIXTURES}/9.2/clean.ri"), &fixture("sc-000001"));
    let findings = findings_of(&repo);
    let invalid = of_kind(&findings, PspecKind::CoverageWaiverInvalid);
    assert_eq!(invalid.len(), 1, "{findings:#?}");
    assert_eq!(invalid[0].severity(), Severity::Medium);
    assert!(!of_kind(&findings, PspecKind::UncoveredAnchor).is_empty());
}

#[test]
fn an_absent_tombstones_file_is_the_single_spec_unreadable_finding() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = RepoFixture::new(tmp.path());
    repo.write(SPEC, SPEC_TEXT)
        .write(WAIVERS, WAIVERS_TEXT)
        .write(BASELINE, BASELINE_TEXT)
        .write(&format!("{FIXTURES}/9.2/bad.ri"), &fixture("sc-999999"));
    let findings = findings_of(&repo);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let f = &findings[0];
    assert_eq!(f.kind(), Kind::PSpec(PspecKind::SpecUnreadable));
    assert_eq!(f.severity(), Severity::High);
    assert!(f.detail().contains(TOMBSTONES), "{}", f.detail());
}

#[test]
fn a_malformed_tombstone_row_or_absent_spec_is_spec_unreadable() {
    for (spec, tombstones) in [
        (Some(SPEC_TEXT), "sc-0dead0 not-a-date retired\n"),
        (None, TOMBSTONES_TEXT),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let mut repo = RepoFixture::new(tmp.path());
        if let Some(spec) = spec {
            repo.write(SPEC, spec);
        }
        repo.write(TOMBSTONES, tombstones)
            .write(WAIVERS, WAIVERS_TEXT)
            .write(&format!("{FIXTURES}/9.2/clean.ri"), &fixture("sc-000001"));
        let findings = findings_of(&repo);
        assert_eq!(findings.len(), 1, "{findings:#?}");
        assert_eq!(findings[0].kind(), Kind::PSpec(PspecKind::SpecUnreadable));
        assert_eq!(findings[0].severity(), Severity::High);
    }
}

#[test]
fn a_non_section_resident_is_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = clean_repo(tmp.path());
    repo.write(&format!("{FIXTURES}/_x/probe.ri"), &fixture("sc-999999"));
    let findings = findings_of(&repo);
    assert!(highs(&findings).is_empty(), "{findings:#?}");
}

#[test]
fn an_untracked_fixture_is_not_read() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = clean_repo(tmp.path());
    repo.write_untracked(&format!("{FIXTURES}/9.2/stray.ri"), &fixture("sc-999999"));
    let findings = findings_of(&repo);
    assert!(highs(&findings).is_empty(), "{findings:#?}");
}

/// A baseline whose one data row (line 3) is owned by #4444.
const BASELINE_WITH_ROW: &str = "# Divergence baseline.\n\
    \n\
    crates/reify-spec-conformance/fixtures/9.2/clean.ri@silent-accept:check :: sc-000001 :: #4444 :: x\n";

#[test]
fn a_baseline_row_owned_by_a_done_task_restates_ptodos_verdict() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with_baseline(tmp.path(), BASELINE_WITH_ROW);
    let ctx = repo.context().with_status_source(open(&[("4444", "done")]));
    let tracked = repo.listing();
    let (findings, db) = pspec_check(&ctx, &tracked);
    assert_eq!(db, DbUse::Read);
    let dead = of_kind(&findings, PspecKind::BaselineOwnerNotLive);
    assert_eq!(dead.len(), 1, "{findings:#?}");
    let f = dead[0];
    assert_eq!(f.subject_key(), BASELINE);
    assert_eq!(f.line(), Some(3));
    assert!(
        f.detail().contains("orphaned"),
        "names PTODO's kind: {}",
        f.detail()
    );
    assert!(
        f.detail().contains("#4444") || f.detail().contains("4444"),
        "{}",
        f.detail()
    );

    // The same determination PTODO makes, at the same severity.
    let ptodo = ptodo::check(&ctx, &tracked);
    let orphaned: Vec<&Finding> = ptodo
        .iter()
        .filter(|p| p.kind() == Kind::PTodo(PtodoKind::Orphaned) && p.subject_key() == BASELINE)
        .collect();
    assert_eq!(orphaned.len(), 1, "{ptodo:#?}");
    assert_eq!(orphaned[0].line(), f.line());
    assert_eq!(f.severity(), orphaned[0].severity());
}

#[test]
fn a_baseline_row_owned_by_a_live_task_is_silent() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with_baseline(tmp.path(), BASELINE_WITH_ROW);
    let ctx = repo
        .context()
        .with_status_source(open(&[("4444", "pending")]));
    let (findings, _) = pspec_check(&ctx, &repo.listing());
    assert!(
        of_kind(&findings, PspecKind::BaselineOwnerNotLive).is_empty(),
        "{findings:#?}"
    );
}

#[test]
fn the_baseline_lane_still_runs_when_the_spec_is_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = RepoFixture::new(tmp.path());
    repo.write(SPEC, SPEC_TEXT)
        .write(WAIVERS, WAIVERS_TEXT)
        .write(BASELINE, BASELINE_WITH_ROW);
    let ctx = repo.context().with_status_source(open(&[("4444", "done")]));
    let (findings, db) = pspec_check(&ctx, &repo.listing());
    assert_eq!(
        db,
        DbUse::Read,
        "a status-reading row reads them on every run"
    );
    let kinds: Vec<Kind> = findings.iter().map(Finding::kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::PSpec(PspecKind::BaselineOwnerNotLive),
            Kind::PSpec(PspecKind::SpecUnreadable),
        ],
        "the spec fault replaces the spec lanes only: {findings:#?}"
    );
}

#[test]
fn without_a_status_source_the_baseline_lane_is_silent() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with_baseline(tmp.path(), BASELINE_WITH_ROW);
    let findings = findings_of(&repo);
    assert!(
        of_kind(&findings, PspecKind::BaselineOwnerNotLive).is_empty(),
        "{findings:#?}"
    );
}
