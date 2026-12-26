//! Running a run's selected detectors over its context: [`dispatch`] and
//! [`pre_done`], one `run_detector` per row, and the stderr reporting of a
//! row whose run-level sources were degraded. It imports only the detector
//! table and the seams below it, and writes every line to the run's stderr
//! seam through [`write_line`].

use std::cell::OnceCell;
use std::io::Write;

use super::detectors::{Check, DETECTORS, Detector, DetectorOutput, ScanReport};
use super::seams::write_line;
use crate::{
    AuditContext, EnumerationError, Finding, Severity, TrackedFiles,
    task_rows::{Degradation, runs_db_degraded, tasks_db_degraded},
    jcodemunch_seam::SeamUnavailable,
    kind::{Kind, Pattern},
    p5_phantom_done, pattern_flag,
};

// -----------------------------------------------------------------------
// §6.7 amendment — the run's status source and the opt-in requirement
// -----------------------------------------------------------------------

/// The `--require-tasks-db` refusal for a run whose task statuses are
/// unavailable to a status-reading detector. One renderer, so the fast path
/// and the dispatcher's per-row refusal read alike.
pub(super) fn tasks_db_refusal(cause: &str) -> String {
    format!(
        "--require-tasks-db: task statuses unavailable — {cause}; refusing rather \
         than letting the status-reading lanes report a vacuous clean"
    )
}

/// The fail-soft breadcrumb for one status-reading row whose run had no
/// census.
fn tasks_db_degraded_breadcrumb(token: &str, cause: &str) -> String {
    format!(
        "reify-audit: {token}: task statuses unavailable — {cause}; its status \
         lanes degraded, so its findings are NOT a clean bill of health"
    )
}

/// The breadcrumb for one status-reading row that ran none of its status
/// lanes although the census was open. Deliberately free of the "statuses
/// unavailable" and "lanes degraded" phrases, which consumers read as "no
/// census".
fn status_lanes_not_run_breadcrumb(token: &str) -> String {
    format!(
        "reify-audit: {token}: its status lanes did not run although task statuses \
         were available; its findings are NOT a clean bill of health"
    )
}

/// The breadcrumb for one status-reading row whose query against an open
/// census failed. No status lane reports a failed query today.
fn status_query_failed_breadcrumb(token: &str, cause: &str) -> String {
    format!(
        "reify-audit: {token}: a task-status query failed — {cause}; its findings \
         are NOT a clean bill of health"
    )
}

/// How every runs.db breadcrumb ends: P5 still ran its git legs.
const RUNS_DB_DEGRADED_TAIL: &str =
    "its runs.db corroboration degraded, so its findings are NOT a clean bill of health";

/// A run-level source a detector row reads, so one reporter renders either's
/// [`Degradation`].
#[derive(Clone, Copy)]
enum RunSource {
    /// The run's task statuses ([`AuditContext::status_source`]).
    TaskStatuses,
    /// The run's runs.db handle ([`AuditContext::runs_db`]).
    RunsDb,
}

/// The one stderr line for a row of `token` whose `source` is degraded. The
/// runs.db lanes-not-run wording is deliberately free of the "runs.db
/// unavailable" and "a runs.db query failed" phrases, which name a source
/// that could not answer.
fn degradation_breadcrumb(source: RunSource, token: &str, degradation: Degradation<'_>) -> String {
    match (source, degradation) {
        (RunSource::TaskStatuses, Degradation::SourceUnavailable { cause }) => {
            tasks_db_degraded_breadcrumb(token, cause)
        }
        (RunSource::TaskStatuses, Degradation::LanesNotRun) => {
            status_lanes_not_run_breadcrumb(token)
        }
        (RunSource::TaskStatuses, Degradation::QueryFailed { cause }) => {
            status_query_failed_breadcrumb(token, cause)
        }
        (RunSource::RunsDb, Degradation::SourceUnavailable { cause }) => {
            format!("reify-audit: {token}: runs.db unavailable — {cause}; {RUNS_DB_DEGRADED_TAIL}")
        }
        (RunSource::RunsDb, Degradation::QueryFailed { cause }) => {
            format!(
                "reify-audit: {token}: a runs.db query failed — {cause}; {RUNS_DB_DEGRADED_TAIL}"
            )
        }
        (RunSource::RunsDb, Degradation::LanesNotRun) => format!(
            "reify-audit: {token}: its runs.db lanes did not run although runs.db was \
             open; its findings are NOT a clean bill of health"
        ),
    }
}

/// Report one row's [`Degradation`] of one `source`. Only a missing census is
/// refused under `require_tasks_db`, as the rendered `Err`; every other reason
/// is one stderr breadcrumb, and runs.db is never a refusal.
fn report_degradation(
    source: RunSource,
    token: &str,
    degradation: Option<Degradation<'_>>,
    require_tasks_db: bool,
    stderr: &mut dyn Write,
) -> Result<(), String> {
    let Some(degradation) = degradation else {
        return Ok(());
    };
    if let (RunSource::TaskStatuses, Degradation::SourceUnavailable { cause }) =
        (source, degradation)
        && require_tasks_db
    {
        return Err(tasks_db_refusal(cause));
    }
    write_line(stderr, "stderr", degradation_breadcrumb(source, token, degradation));
    Ok(())
}

/// Report how `detector`'s run used both run-level sources: the task
/// statuses ([`tasks_db_degraded`]) and runs.db ([`runs_db_degraded`]).
fn report_degradations(
    detector: &Detector,
    ctx: &AuditContext<'_>,
    output: &DetectorOutput,
    require_tasks_db: bool,
    stderr: &mut dyn Write,
) -> Result<(), String> {
    report_degradation(
        RunSource::TaskStatuses,
        detector.token,
        tasks_db_degraded(
            detector.reads_tasks_db(),
            ctx.status_source(),
            &output.tasks_db,
        ),
        require_tasks_db,
        stderr,
    )?;
    report_degradation(
        RunSource::RunsDb,
        detector.token,
        runs_db_degraded(detector.reads_runs_db(), ctx.runs_db(), &output.runs_db),
        require_tasks_db,
        stderr,
    )
}

/// The `--pre-done` run: P5's single-task check of `task_id`, its runs.db
/// degradation reported as the P5 row's.
pub(super) fn pre_done(
    ctx: &AuditContext<'_>,
    task_id: &str,
    require_tasks_db: bool,
    stderr: &mut dyn Write,
) -> Result<Vec<Finding>, String> {
    write_line(
        stderr,
        "stderr",
        format_args!("reify-audit: pre-done posture: refusal={}", ctx.pre_done_posture()),
    );
    let p5 = DETECTORS
        .iter()
        .find(|detector| detector.token == pattern_flag::P5)
        .expect("DETECTORS holds the P5 row");
    let output = DetectorOutput::reading_runs_db(p5_phantom_done::check_pre_done(ctx, task_id));
    report_degradations(p5, ctx, &output, require_tasks_db, stderr)?;
    Ok(output.findings)
}

/// The run's one enumeration of the tracked tree, made on first need.
type Enumeration = OnceCell<Result<TrackedFiles, EnumerationError>>;

/// What a sweep's dispatch produced: every finding in dispatch order, and
/// the scan report of each row that made one, keyed by its token, in the
/// same order.
#[derive(Debug)]
pub(super) struct Dispatched {
    pub(super) findings: Vec<Finding>,
    pub(super) scans: Vec<(&'static str, ScanReport)>,
}

/// Run `detectors` over `ctx` in order and collect their findings, each
/// followed by its jcodemunch-unexamined record when `seam_unavailable`,
/// and the scan report of each row whose check made one.
///
/// The tracked tree is enumerated once, when the first [`Check::Tree`] row
/// actually runs, and every Tree row reads that one listing. A row that is
/// not backed by a run-level source it reads is handled by
/// [`report_degradations`]: a missing census is refused under
/// `--require-tasks-db`, as the rendered `Err` returned before any findings
/// are reported; anything else gets one stderr breadcrumb.
pub(super) fn dispatch<'d>(
    detectors: impl IntoIterator<Item = &'d Detector>,
    ctx: &AuditContext<'_>,
    require_tasks_db: bool,
    seam_unavailable: Option<&SeamUnavailable>,
    stderr: &mut dyn Write,
) -> Result<Dispatched, String> {
    let enumeration = Enumeration::new();
    let mut findings = Vec::new();
    let mut scans = Vec::new();
    for detector in detectors {
        let output = run_detector(detector, ctx, &enumeration, stderr);
        report_degradations(detector, ctx, &output, require_tasks_db, stderr)?;
        findings.extend(output.findings);
        scans.extend(output.scan.map(|scan| (detector.token, scan)));
        if let Some(reason) = seam_unavailable
            && let Some(unexamined) = detector.unexamined(ctx, &reason.to_string())
        {
            findings.push(unexamined);
        }
    }
    Ok(Dispatched { findings, scans })
}

/// Run one detector. In order:
/// 1. A detector that refuses an empty task corpus is not run on one: the
///    breadcrumb marks its zero findings as unchecked.
/// 2. A [`Check::Tree`] detector is not run when the tree cannot be
///    enumerated: one High run-level [`Kind::Unexamined`] finding records it.
/// 3. Otherwise its check runs.
fn run_detector(
    detector: &Detector,
    ctx: &AuditContext<'_>,
    enumeration: &Enumeration,
    stderr: &mut dyn Write,
) -> DetectorOutput {
    if detector.refuses_empty_task_corpus && ctx.task_metadata().is_empty() {
        write_line(
            stderr,
            "stderr",
            format_args!(
                "reify-audit: {} skipped — the task corpus is empty; \
                 this is NOT a clean bill of health",
                detector.token
            ),
        );
        return Vec::new().into();
    }
    match detector.check {
        Check::Corpus(check) => check(ctx),
        Check::Tree(pattern, check) => match enumeration.get_or_init(|| ctx.git().ls_files()) {
            Ok(tracked) => check(ctx, tracked),
            Err(cause) => vec![tree_unexamined(detector.token, pattern, cause)].into(),
        },
    }
}

/// The record that the `token` detector, of `pattern`, examined nothing
/// because the tree could not be enumerated.
fn tree_unexamined(token: &str, pattern: Pattern, cause: &EnumerationError) -> Finding {
    Finding::run_level(
        Kind::Unexamined { pattern },
        Severity::High,
        format!(
            "{token} examined nothing this run: {cause}; zero {token} findings are not \
             a clean result — run it inside a git worktree whose `git ls-files` lists \
             the tree"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::super::detectors::test_helpers::run_set;
    use super::*;
    use crate::task_rows::{DbUse, RunsDb, StatusSource};
    use crate::{
        ChangedSymbol, DeclSuppression, DoneProvenance, GitMethod, MockGitOps,
        MockJCodemunchOps, TaskMetadata,
    };
    use std::collections::{BTreeSet, HashMap};
    use std::path::PathBuf;

    const NOW: i64 = 1_700_000_000;
    const DAY: i64 = 86_400;
    const ROOT: &str = "/nonexistent/reify-audit-dispatch";

    /// A task done 15 days ago, past P1's grace window.
    fn done_task(id: &str) -> TaskMetadata {
        TaskMetadata {
            task_id: id.to_string(),
            status: "done".into(),
            files: vec![],
            done_provenance: Some(DoneProvenance {
                kind: Some("merged".to_string()),
                commit: Some(format!("sha_{id}")),
                note: None,
            }),
            title: "Wire foo into bar".to_string(),
            prd: Some("docs/x.md".to_string()),
            consumer_ref: None,
            audit_foundation: None,
            done_at: Some(NOW - 15 * DAY),
            dependencies: vec![],
            has_old_core_release: false,
            has_deferred_watch: false,
            trigger_met: false,
            do_not_complete: false,
            delivered_checks: vec![],
        }
    }

    /// A jcodemunch seam on which task `id` introduced one public symbol
    /// nothing references: a P1 producer-orphan.
    fn orphan_producer(id: &str) -> MockJCodemunchOps {
        let sha = format!("sha_{id}");
        let mut jc = MockJCodemunchOps::new();
        jc.set_changed_symbols(
            &format!("{sha}^1"),
            &sha,
            vec![ChangedSymbol {
                name: "new_widget".to_string(),
                file: "crates/reify-x/src/widget.rs".to_string(),
                line: 42,
                suppression: Some(DeclSuppression::default()),
            }],
        );
        jc.set_find_references("new_widget", vec![]);
        jc
    }

    fn run(pattern: &str, ctx: &AuditContext<'_>) -> Vec<Finding> {
        dispatched(pattern, ctx).findings
    }

    fn dispatched(pattern: &str, ctx: &AuditContext<'_>) -> Dispatched {
        dispatch(run_set(Some(pattern)).detectors(), ctx, false, None, &mut Vec::new())
            .expect("no --require-tasks-db refusal")
    }

    fn unexamined(findings: &[Finding]) -> Vec<&Finding> {
        findings
            .iter()
            .filter(|f| matches!(f.kind(), Kind::Unexamined { .. }))
            .collect()
    }

    #[test]
    fn a_failed_enumeration_records_each_tree_row_unexamined_and_runs_the_rest() {
        let mut git = MockGitOps::new();
        git.fail(GitMethod::LsFiles);
        let jc = orphan_producer("7001");
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc)
            .with_tasks(HashMap::from([("7001".to_string(), done_task("7001"))]))
            .at_time(NOW);

        let findings = run("P1,PTODO,PCITE,PPRDSTATUS", &ctx);

        let records = unexamined(&findings);
        let patterns: BTreeSet<Pattern> = records.iter().map(|f| f.pattern()).collect();
        assert_eq!(records.len(), 3, "{findings:#?}");
        assert_eq!(
            patterns,
            BTreeSet::from([Pattern::PTodo, Pattern::PManifestCite, Pattern::PPrdStatus]),
        );
        for (record, token) in records.iter().zip(["PTODO", "PCITE", "PPRDSTATUS"]) {
            assert_eq!(record.severity(), Severity::High, "{record:?}");
            assert_eq!(record.subject(), &crate::Subject::Run, "{record:?}");
            // The mock's injected stderr is text only the cause carries:
            // `tree_unexamined`'s fixed suffix names `git ls-files` too.
            assert!(
                record.detail().contains(token) && record.detail().contains("injected failure"),
                "the detail must name the detector and the enumeration's cause: {record:?}"
            );
        }
        assert!(
            findings.iter().any(|f| f.kind() == Kind::P1ProducerOrphan),
            "P1 needs no enumeration, so it must still run: {findings:#?}"
        );
        assert_eq!(
            findings
                .iter()
                .filter(|f| f.severity() == Severity::High)
                .count(),
            3,
            "only the three unexamined records are High: {findings:#?}"
        );
    }

    #[test]
    fn an_empty_enumeration_names_its_cause() {
        let git = MockGitOps::new();
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

        let findings = run("PCITE", &ctx);

        let records = unexamined(&findings);
        assert_eq!(records.len(), 1, "{findings:#?}");
        assert!(
            records[0]
                .detail()
                .contains(&EnumerationError::Empty.to_string()),
            "the detail must carry the empty enumeration's cause: {:?}",
            records[0]
        );
    }

    #[test]
    fn the_empty_corpus_skip_precedes_the_enumeration_rule() {
        let mut git = MockGitOps::new();
        git.fail(GitMethod::LsFiles);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

        let findings = run("PCITE,PPRDSTATUS", &ctx);

        let patterns: Vec<Pattern> = unexamined(&findings).iter().map(|f| f.pattern()).collect();
        assert_eq!(patterns, [Pattern::PManifestCite], "{findings:#?}");
    }

    #[test]
    fn a_run_set_without_a_tree_row_never_enumerates() {
        let mut git = MockGitOps::new();
        git.fail(GitMethod::LsFiles);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

        let findings = run("P1,P5", &ctx);

        assert!(unexamined(&findings).is_empty(), "{findings:#?}");
        assert_eq!(git.ls_files_calls(), 0);
    }

    /// A row's scan report comes back keyed by its token, and a row whose
    /// check makes none contributes nothing to the list.
    #[test]
    fn dispatch_returns_each_reporting_rows_scan_under_its_token() {
        let mut git = MockGitOps::new();
        git.set_ls_files(vec!["a.rs".to_string()]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

        let dispatched = dispatched("PTODO,PDSSENTINEL,PVAC", &ctx);

        assert_eq!(
            dispatched.scans,
            [(pattern_flag::PVAC, crate::pvac::PvacStats::default().counts())],
            "only PVAC reports a scan, and over a tree with no input every count is zero"
        );
    }

    #[test]
    fn tree_rows_share_one_enumeration() {
        let mut git = MockGitOps::new();
        git.set_ls_files(vec!["a.rs".to_string()]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc);

        let findings = run("PTODO,PCITE,PDSSENTINEL", &ctx);

        assert!(unexamined(&findings).is_empty(), "{findings:#?}");
        assert_eq!(git.ls_files_calls(), 1);
    }

    /// Under `--require-tasks-db`, a status-reading row of a run with no
    /// census is the rendered refusal, returned instead of any findings, and
    /// it prints no breadcrumb; without the flag the same row is one
    /// breadcrumb and the run goes on. `cli::run` refuses an unavailable
    /// source under the flag before it dispatches, so this pins the
    /// dispatcher's own half of that contract.
    #[test]
    fn require_tasks_db_refuses_a_status_reading_row_without_a_census() {
        let cause = "canned: no census";
        let mut git = MockGitOps::new();
        git.set_ls_files(vec!["a.rs".to_string()]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc)
            .with_status_source(StatusSource::Unavailable {
                cause: cause.to_string(),
            })
            .at_time(NOW);
        let reader = DETECTORS
            .iter()
            .find(|detector| detector.reads_tasks_db())
            .expect("DETECTORS holds a status-reading row");
        let breadcrumb = tasks_db_degraded_breadcrumb(reader.token, cause);

        let mut stderr = Vec::new();
        let refusal = dispatch([reader], &ctx, true, None, &mut stderr)
            .expect_err("--require-tasks-db must refuse a row with no census");
        assert_eq!(refusal, tasks_db_refusal(cause));
        let stderr = String::from_utf8(stderr).expect("stderr is UTF-8");
        assert!(
            !stderr.contains(&breadcrumb),
            "a refused row prints no breadcrumb; stderr:\n{stderr}"
        );

        let mut stderr = Vec::new();
        dispatch([reader], &ctx, false, None, &mut stderr)
            .expect("without the flag a row with no census degrades");
        let stderr = String::from_utf8(stderr).expect("stderr is UTF-8");
        assert_eq!(
            stderr.lines().filter(|line| *line == breadcrumb).count(),
            1,
            "without the flag the row gets its one breadcrumb; stderr:\n{stderr}"
        );
    }

    /// `Detector::reads_tasks_db` decides whether the run opens a status
    /// source and which rows [`tasks_db_degraded`] judges, while the `From`
    /// impl a row's check converts through reports whether it read the
    /// statuses. Nothing in the row's type ties the two together, so a row
    /// whose check stopped reading them would be reported degraded on every
    /// run, and a row that reads them undeclared would never be judged;
    /// this pins them to agree on every row under an open source.
    #[test]
    fn every_row_reports_tasks_db_iff_it_declares_reading_it() {
        let mut git = MockGitOps::new();
        git.set_ls_files(vec!["a.rs".to_string()]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc)
            .with_tasks(HashMap::from([("7001".to_string(), done_task("7001"))]))
            .with_status_source(StatusSource::Open(
                [("7001".to_string(), "done".to_string())].into_iter().collect(),
            ))
            .at_time(NOW);

        assert!(DETECTORS.iter().any(Detector::reads_tasks_db));
        for detector in DETECTORS {
            let output = run_detector(detector, &ctx, &Enumeration::new(), &mut Vec::new());
            assert_eq!(
                detector.reads_tasks_db(),
                output.tasks_db == DbUse::Read,
                "{}: `reads_tasks_db` must match whether its check reads the statuses",
                detector.token
            );
        }
    }

    /// `Detector::reads_runs_db` decides which rows [`runs_db_degraded`]
    /// judges, while a row's check reports whether it read runs.db. This
    /// pins them to agree on every row under an open runs.db.
    #[test]
    fn every_row_reports_runs_db_iff_it_declares_reading_it() {
        let seeded = rusqlite::Connection::open_in_memory().expect("in-memory sqlite");
        seeded
            .execute_batch("CREATE TABLE events (task_id TEXT, event_type TEXT);")
            .expect("create events table");
        let mut git = MockGitOps::new();
        git.set_ls_files(vec!["a.rs".to_string()]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from(ROOT), &git, &jc)
            .with_runs_db(RunsDb::from_connection(":memory:", seeded))
            .with_tasks(HashMap::from([("7001".to_string(), done_task("7001"))]))
            .at_time(NOW);

        assert!(DETECTORS.iter().any(Detector::reads_runs_db));
        for detector in DETECTORS {
            let output = run_detector(detector, &ctx, &Enumeration::new(), &mut Vec::new());
            assert_eq!(
                detector.reads_runs_db(),
                output.runs_db == DbUse::Read,
                "{}: `reads_runs_db` must match whether its check reads runs.db",
                detector.token
            );
        }
    }
}
