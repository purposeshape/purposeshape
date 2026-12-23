//! PSPEC: the Ring-1 language-spec conformance suite
//! (`docs/prds/v0_6/spec-conformance-suite.md`) read statically — the anchor
//! cites of its fixtures, the spec coverage they give, and the liveness of the
//! divergence baseline's owners.
//!
//! # Lanes and kinds
//!
//! Each kind is a stable summary prefix.
//!
//! 1. **Cite lane.** Every id a section fixture's `//@ anchors:` lists is
//!    resolved against the spec's live anchors and its tombstone sidecar.
//!    - `dangling-anchor-cite:` (High, at the fixture's anchors line): no spec
//!      anchor and no tombstone carries the id.
//!    - `tombstoned-anchor-cite:` (High, same line): the id is retired.
//! 2. **Coverage lane** (report-only until the ψ wave, #6789). Coverage is
//!    derived by `reify_spec_conformance::coverage::derive`, the derivation the
//!    suite's `coverage.json` artifact also renders, so the two never differ.
//!    - `uncovered-anchor:` (Low, at the spec's anchor line): no fixture cites
//!      the live anchor and no waiver names it.
//!    - `unanchored-sections:` (Low, the spec): at most one per run, naming
//!      the numbered sections that hold no anchor, so coverage cannot reach
//!      them.
//!    - `coverage-waiver-invalid:` (Medium, the waiver file): the file cannot
//!      be read, a row breaks its grammar or order, or a row waives an anchor
//!      that is not live or that a fixture cites.
//! 3. **Baseline-owner lane.** `baseline-owner-not-live:` (at the baseline
//!    row's line) restates PTODO's liveness verdict on a divergence-baseline
//!    row: the finding keeps PTODO's severity and evidence, and its detail
//!    names PTODO's kind (`orphaned`, `parked-on-anchor`, `unknown-id`). The
//!    determination is PTODO's: the dispatcher computes
//!    `ptodo::ledger_liveness` over [`OWNER_LEDGER`] and hands the verdicts
//!    to [`check`], so this module neither owns a liveness rule nor imports
//!    its peer detector. A run without a status census reports nothing here.
//!
//! `spec-unreadable:` (High, the unreadable file): the spec or its tombstone
//! sidecar is absent, unreadable or malformed. The cite and coverage lanes,
//! which read the spec, then report nothing else, so a broken input never
//! reads as clean. The baseline-owner lane still runs: it reads the baseline
//! and the statuses, not the spec, and the dispatcher holds a status-reading
//! row to reading them on every run.
//!
//! # Inputs
//!
//! The spec, the tombstones, the waivers and the baseline come through
//! `ctx.read_relative`; the baseline is read only as a tracked path, as PTODO
//! reads it. The fixtures are the tracked paths the suite's
//! `layout::section_of` places in a section (`fixtures/<section>/<name>.ri`),
//! so a `fixtures/_*/` resident and an untracked file are never read. A
//! fixture's cites come from `fixture::cited_anchors`, unresolved, because a
//! fixture with a bad cite would not load as a typed fixture at all. Task
//! statuses come from the run's status source. It never calls git or
//! jcodemunch.
//!
//! # Why opt-in
//!
//! The CLI's exit code is the High count, and the cite lane's Highs track a
//! corpus that changes with every wave, so PSPEC stays out of the bare sweep
//! as PDIAG, PDOCCOVER and PDCHECK do. Its merge-time posture comes from the
//! suite's infra wrapper, which runs `--pattern PSPEC`.

use std::collections::BTreeSet;

use reify_spec_conformance::anchors::{AnchorIndex, AnchorStatus, SPEC_PATH, TOMBSTONES_PATH};
use reify_spec_conformance::coverage::{self, CoverageReport, SpecOutline, Waivers};
use reify_spec_conformance::fixture::cited_anchors;
use reify_spec_conformance::layout::{BASELINE_PATH, COVERAGE_WAIVERS_PATH, section_of};

use crate::capped_list::join_capped;
use crate::kind::{Kind, PspecKind};
use crate::task_rows::DbUse;
use crate::{AuditContext, Finding, Severity, TrackedFiles};

/// The cite ledger whose owner cites the baseline-owner lane restates: the
/// divergence baseline, which PTODO registers as a cite ledger.
pub const OWNER_LEDGER: &str = BASELINE_PATH;

/// The cite and coverage findings (or the spec fault in their place) and the
/// baseline-owner findings, sorted; plus whether the status census was read.
///
/// `owner_verdicts` is PTODO's liveness determination over the divergence
/// baseline, `ptodo::ledger_liveness(ctx, tracked, OWNER_LEDGER)`, which the
/// caller computes (`None` when the run has no status census). It is passed
/// in, not reached for, so a detector never imports a peer detector (the
/// `reify-audit-peer-detector-import` adoption-ratchet row).
pub fn check(
    ctx: &AuditContext,
    tracked: &TrackedFiles,
    owner_verdicts: Option<Vec<Finding>>,
) -> (Vec<Finding>, DbUse) {
    let mut findings = match load_spec(ctx) {
        Ok((index, outline)) => spec_lanes(ctx, tracked, &index, &outline),
        Err(fault) => vec![fault],
    };
    let tasks_db = match owner_verdicts {
        Some(verdicts) => {
            findings.extend(verdicts.iter().filter_map(restate_owner_verdict));
            DbUse::Read
        }
        None => DbUse::NotRead,
    };
    findings.sort_by_cached_key(Finding::sort_key);
    (findings, tasks_db)
}

/// The cite lane and the coverage lane.
fn spec_lanes(
    ctx: &AuditContext,
    tracked: &TrackedFiles,
    index: &AnchorIndex,
    outline: &SpecOutline,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut cited: BTreeSet<String> = BTreeSet::new();
    for path in tracked.paths().iter().filter(|p| is_section_fixture(p)) {
        let Some(text) = ctx.read_relative(path) else {
            continue;
        };
        for (line, id) in cited_anchors(&text) {
            match index.resolve(&id) {
                AnchorStatus::Live => {
                    cited.insert(id);
                }
                AnchorStatus::Tombstoned => findings.push(Finding::at_line(
                    Kind::PSpec(PspecKind::TombstonedAnchorCite),
                    Severity::High,
                    path.as_str(),
                    line,
                    None,
                    format!("{id} is retired in {TOMBSTONES_PATH}; cite the clause's live anchor"),
                )),
                AnchorStatus::Missing => findings.push(Finding::at_line(
                    Kind::PSpec(PspecKind::DanglingAnchorCite),
                    Severity::High,
                    path.as_str(),
                    line,
                    None,
                    format!(
                        "{id} is neither an anchor of {SPEC_PATH} nor retired in {TOMBSTONES_PATH}"
                    ),
                )),
            }
        }
    }

    let (waivers, waiver_fault) = load_waivers(ctx);
    findings.extend(waiver_fault);
    let report = coverage::derive(outline, &cited, &waivers);
    findings.extend(coverage_findings(outline, &report));
    findings
}

/// A tracked `fixtures/<section>/<name>.ri` path.
fn is_section_fixture(path: &str) -> bool {
    path.ends_with(".ri") && section_of(path).is_some()
}

fn load_spec(ctx: &AuditContext) -> Result<(AnchorIndex, SpecOutline), Finding> {
    let read = |rel: &'static str| {
        ctx.read_relative(rel).ok_or_else(|| {
            spec_fault(
                rel,
                format!("{rel} cannot be read (absent, unreadable or not UTF-8)"),
            )
        })
    };
    let spec = read(SPEC_PATH)?;
    let tombstones = read(TOMBSTONES_PATH)?;
    let index = AnchorIndex::parse(&spec, &tombstones).map_err(|errors| {
        spec_fault(
            TOMBSTONES_PATH,
            format!(
                "{TOMBSTONES_PATH} is malformed: {}",
                join_capped(errors.iter())
            ),
        )
    })?;
    Ok((index, SpecOutline::parse(&spec)))
}

fn spec_fault(path: &str, reason: String) -> Finding {
    Finding::at_path(
        Kind::PSpec(PspecKind::SpecUnreadable),
        Severity::High,
        path,
        format!(
            "{reason}; PSPEC checked no cite this run, \
             so the absence of other findings is not a clean result"
        ),
    )
}

/// The waivers, or none plus the finding saying why they could not be used.
fn load_waivers(ctx: &AuditContext) -> (Waivers, Option<Finding>) {
    let Some(text) = ctx.read_relative(COVERAGE_WAIVERS_PATH) else {
        return (
            Waivers::default(),
            Some(waiver_finding(format!(
                "{COVERAGE_WAIVERS_PATH} cannot be read (absent, unreadable or not UTF-8); \
                 coverage ran with no waiver"
            ))),
        );
    };
    match Waivers::parse(&text) {
        Ok(waivers) => (waivers, None),
        Err(problems) => (
            Waivers::default(),
            Some(waiver_finding(format!(
                "{}; coverage ran with no waiver",
                join_capped(
                    problems
                        .iter()
                        .map(|p| format!("line {}: {}", p.line, p.why))
                )
            ))),
        ),
    }
}

fn waiver_finding(detail: String) -> Finding {
    Finding::at_path(
        Kind::PSpec(PspecKind::CoverageWaiverInvalid),
        Severity::Medium,
        COVERAGE_WAIVERS_PATH,
        detail,
    )
}

fn coverage_findings(outline: &SpecOutline, report: &CoverageReport) -> Vec<Finding> {
    let mut out: Vec<Finding> = report
        .waiver_problems
        .iter()
        .map(|p| waiver_finding(format!("line {}: {}", p.line, p.why)))
        .collect();
    let uncovered: BTreeSet<&str> = report
        .sections
        .iter()
        .flat_map(|s| s.uncovered.iter().map(String::as_str))
        .collect();
    for anchor in outline
        .anchors()
        .iter()
        .filter(|a| uncovered.contains(a.id.as_str()))
    {
        let section = anchor.section.as_deref().unwrap_or("no numbered section");
        out.push(Finding::at_line(
            Kind::PSpec(PspecKind::UncoveredAnchor),
            Severity::Low,
            SPEC_PATH,
            anchor.line,
            None,
            format!(
                "{} (§{section}) is cited by no corpus fixture and not waived in \
                 {COVERAGE_WAIVERS_PATH}",
                anchor.id
            ),
        ));
    }
    if !report.unanchored_sections.is_empty() {
        out.push(Finding::at_path(
            Kind::PSpec(PspecKind::UnanchoredSections),
            Severity::Low,
            SPEC_PATH,
            format!(
                "{} numbered sections hold no sc-anchor, so no fixture can cover them: {}",
                report.unanchored_sections.len(),
                join_capped(report.unanchored_sections.iter())
            ),
        ));
    }
    out
}

/// PTODO's verdict on a baseline row, restated as PSPEC's: same line,
/// severity and evidence, PTODO's kind named in the detail.
fn restate_owner_verdict(verdict: &Finding) -> Option<Finding> {
    let line = verdict.line()?;
    Some(
        Finding::at_line(
            Kind::PSpec(PspecKind::BaselineOwnerNotLive),
            verdict.severity(),
            verdict.subject_key(),
            line,
            None,
            format!("PTODO `{}`: {}", verdict.kind().token(), verdict.detail()),
        )
        .with_all_evidence(verdict.evidence().iter().skip(1).cloned()),
    )
}
