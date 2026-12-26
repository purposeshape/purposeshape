//! The detector table a run dispatches from: one [`Detector`] row per
//! `--pattern` token, the [`RunSet`] a run selects from it, and what one
//! detector run produced ([`DetectorOutput`]). A leaf: it imports no sibling.

use std::collections::BTreeSet;

use crate::{
    AuditContext, Finding, TrackedFiles,
    task_rows::DbUse,
    kind::Pattern,
    p1_producer_orphan, p2_consumer_stub, p5_phantom_done, pattern_flag, pcite, pdcheck,
    pdead_dead_code, pdiag, pdoccover, pdrop, pdssentinel, plinecite, poldcore, pprdstatus, pspec,
    ptodo, puntested, pvac,
};

/// One detector a sweep can dispatch. Every fact `cli::run` knows about a
/// detector is a field of its row, so selection, the jcodemunch connect
/// decision and the check it runs cannot drift apart.
pub(super) struct Detector {
    /// The [`pattern_flag`] token that selects it.
    pub(super) token: &'static str,
    /// Whether a pattern-less run includes it. The exit code is the
    /// High-severity count and every bare `reify-audit` invocation runs this
    /// sweep, so a detector whose High findings track a standing backlog or a
    /// drifting baseline (PDIAG, PDOCCOVER, PDCHECK) stays opt-in: in the
    /// sweep it would turn those invocations non-zero for reasons unrelated
    /// to the work under audit.
    pub(super) in_default_sweep: bool,
    /// Whether it treats an empty task corpus as a setup error rather than a
    /// clean result. A run of nothing else refuses an empty corpus with 125
    /// before printing any findings array ([`RunSet::task_corpus_only`]); in a
    /// mixed run `dispatch::run_detector` skips it with a "skipped" breadcrumb. Either
    /// way no caller can read the unchecked detector as clean.
    ///
    /// Set per row, never derived from [`Check::Corpus`]: PDEAD and PUNTESTED
    /// are corpus checks that read the jcodemunch index, not the task corpus,
    /// so an empty corpus leaves them nothing less to examine.
    pub(super) refuses_empty_task_corpus: bool,
    /// Whether it reads the run's task statuses, and so reports in
    /// [`DetectorOutput::tasks_db`] whether its status lanes read them.
    pub(super) reads_tasks_db: bool,
    /// Whether it reads the run's runs.db, and so reports in
    /// [`DetectorOutput::runs_db`] whether its runs.db lanes read it.
    pub(super) reads_runs_db: bool,
    pub(super) check: Check,
    /// Whether it queries jcodemunch, and how a run whose seam was unavailable
    /// records it.
    pub(super) jcodemunch: JcodemunchUse,
}

/// How a [`Detector`] runs: whether it needs the tracked tree, which
/// `dispatch::dispatch` enumerates for it.
#[derive(Clone, Copy)]
pub(super) enum Check {
    /// Reads the task corpus and the seams, never the tracked tree.
    Corpus(fn(&AuditContext<'_>) -> DetectorOutput),
    /// Scans the tracked tree it is handed. When the tree cannot be
    /// enumerated it does not run, and the run records it unexamined under
    /// this [`Pattern`].
    Tree(Pattern, fn(&AuditContext<'_>, &TrackedFiles) -> DetectorOutput),
}

/// How a [`Detector`] uses jcodemunch. Whether it queries the seam and how it
/// records a run in which the seam was unavailable are one fact, so they are
/// one variant.
#[derive(Clone, Copy)]
pub(super) enum JcodemunchUse {
    Never,
    /// It cannot produce a finding without querying jcodemunch. Selecting it
    /// makes the run connect (`Args::needs_jcodemunch`), and a run of nothing else
    /// hard-refuses an unusable index ([`RunSet::jcodemunch_only`]), so a
    /// structural detector marked `Required` would exit 125 on every stale
    /// index while never reading it. `unexamined` builds the run-level finding
    /// recording it as unexamined when the seam is unavailable.
    Required {
        unexamined: Option<fn(&str) -> Finding>,
    },
    /// Only some of its passes query jcodemunch. Selecting it makes the run
    /// connect, but an unusable index never refuses it (its other passes do
    /// not read the index). `unexamined` records the jcodemunch passes as
    /// unexamined when the seam is unavailable, and is not optional; it
    /// answers `None` when the sweep holds no task those passes would have
    /// queried for.
    InSomePasses {
        unexamined: fn(&AuditContext<'_>, &str) -> Option<Finding>,
    },
}

impl JcodemunchUse {
    pub(super) fn queries(self) -> bool {
        !matches!(self, JcodemunchUse::Never)
    }
}

impl Detector {
    /// The run-level finding that records this detector as unexamined in a
    /// run whose jcodemunch seam was unavailable for `reason`, if it records
    /// one.
    pub(super) fn unexamined(&self, ctx: &AuditContext<'_>, reason: &str) -> Option<Finding> {
        match self.jcodemunch {
            JcodemunchUse::Never | JcodemunchUse::Required { unexamined: None } => None,
            JcodemunchUse::Required {
                unexamined: Some(build),
            } => Some(build(reason)),
            JcodemunchUse::InSomePasses { unexamined } => unexamined(ctx, reason),
        }
    }

    pub(super) fn reads_tasks_db(&self) -> bool {
        self.reads_tasks_db
    }

    pub(super) fn reads_runs_db(&self) -> bool {
        self.reads_runs_db
    }
}

/// Every detector a sweep can dispatch, one row per [`pattern_flag::TOKENS`]
/// member in the same (`--help`) order, which is the order their findings are
/// emitted in.
#[rustfmt::skip]
pub(super) const DETECTORS: &[Detector] = &[
    Detector { token: pattern_flag::P1,          in_default_sweep: true,  refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| p1_producer_orphan::check(ctx).into()),                         jcodemunch: JcodemunchUse::Required { unexamined: Some(p1_producer_orphan::run_unexamined) } },
    Detector { token: pattern_flag::P2,          in_default_sweep: true,  refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| p2_consumer_stub::check(ctx).into()),                           jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::P5,          in_default_sweep: true,  refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: true,  check: Check::Corpus(p5_sweep),                                                            jcodemunch: JcodemunchUse::InSomePasses { unexamined: p5_phantom_done::live_path_run_unexamined } },
    Detector { token: pattern_flag::PDEAD,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| pdead_dead_code::check(ctx).into()),                            jcodemunch: JcodemunchUse::Required { unexamined: None } },
    Detector { token: pattern_flag::PUNTESTED,   in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| puntested::check(ctx).into()),                                  jcodemunch: JcodemunchUse::Required { unexamined: None } },
    Detector { token: pattern_flag::PTODO,       in_default_sweep: true,  refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PTodo, |ctx, tracked| ptodo::check_with_stats(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDSSENTINEL, in_default_sweep: true,  refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PDsSentinel, |ctx, tracked| pdssentinel::check(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDIAG,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PDiag, |ctx, tracked| pdiag::check(ctx, tracked).into()),           jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDOCCOVER,   in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PDocCover, |ctx, tracked| pdoccover::check(ctx, tracked).into()),   jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDCHECK,     in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PDeliveredCheckPath, |ctx, tracked| DetectorOutput::reading_task_statuses(pdcheck::check(ctx, tracked))), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PCITE,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PManifestCite, |ctx, tracked| pcite::check(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PPRDSTATUS,  in_default_sweep: false, refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PPrdStatus, |ctx, tracked| pprdstatus::check(ctx, tracked).into()), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PLINECITE,   in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: false, reads_runs_db: false, check: Check::Tree(Pattern::PLineCite, |ctx, tracked| plinecite::check(ctx, tracked).into()),   jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::POLDCORE,    in_default_sweep: false, refuses_empty_task_corpus: true,  reads_tasks_db: false, reads_runs_db: false, check: Check::Corpus(|ctx| poldcore::check(ctx).into()),                                   jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PSPEC,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PSpec, |ctx, tracked| DetectorOutput::reading_task_statuses(pspec::check(ctx, tracked, ptodo::ledger_liveness(ctx, tracked, pspec::OWNER_LEDGER)))), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PDROP,       in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PDrop, |ctx, tracked| DetectorOutput::reading_task_statuses(pdrop::check(ctx, tracked))), jcodemunch: JcodemunchUse::Never },
    Detector { token: pattern_flag::PVAC,        in_default_sweep: false, refuses_empty_task_corpus: false, reads_tasks_db: true,  reads_runs_db: false, check: Check::Tree(Pattern::PVac, |ctx, tracked| pvac::check(ctx, tracked).into()),         jcodemunch: JcodemunchUse::Never },
];

/// The [`DETECTORS`] rows a run dispatches, resolved from `--pattern` once, in
/// `args::parse_args`.
pub(super) enum RunSet {
    /// No `--pattern`: the rows with [`Detector::in_default_sweep`].
    DefaultSweep,
    /// The rows `--pattern` named, in [`DETECTORS`] order, each once. Never
    /// empty.
    Named(Vec<&'static Detector>),
}

impl RunSet {
    /// Resolve a `--pattern` value: comma-separated [`pattern_flag::TOKENS`]
    /// members, each trimmed. `Err` is the message `parse_args` reports.
    pub(super) fn from_pattern(value: &str) -> Result<RunSet, String> {
        let mut row_indices = BTreeSet::new();
        for tok in value.split(',') {
            let tok = tok.trim();
            if tok.is_empty() {
                return Err("empty --pattern token; remove the stray comma \
                            (e.g. use 'P1,P2' not 'P1,P2,')"
                    .to_string());
            }
            let Some(row_index) = DETECTORS.iter().position(|row| row.token == tok) else {
                return Err(format!(
                    "unknown --pattern value '{tok}'; expected one of: {}",
                    pattern_flag::TOKENS.join(", ")
                ));
            };
            row_indices.insert(row_index);
        }
        let rows: Vec<&'static Detector> = row_indices.into_iter().map(|i| &DETECTORS[i]).collect();
        debug_assert!(
            !rows.is_empty(),
            "--pattern {value:?} resolved to no rows; an empty RunSet::Named dispatches nothing"
        );
        Ok(RunSet::Named(rows))
    }

    /// The rows this run dispatches, in [`DETECTORS`] order.
    pub(super) fn detectors(&self) -> Vec<&'static Detector> {
        match self {
            RunSet::DefaultSweep => DETECTORS
                .iter()
                .filter(|detector| detector.in_default_sweep)
                .collect(),
            RunSet::Named(rows) => rows.clone(),
        }
    }

    /// Return true when EVERY detector selected by `--pattern` requires
    /// jcodemunch ([`JcodemunchUse::Required`]), i.e. a refusal costs the run
    /// nothing it could still have delivered.
    ///
    /// This is the blast-radius boundary for the §4.3 gate. `Args::needs_jcodemunch` is
    /// true for the pattern-less DEFAULT sweep, which also runs P2, PTODO and
    /// PDSSENTINEL — none of which consult jcodemunch at all — and P5, which
    /// consults it in its H2 pass only. Refusing the whole process there would
    /// kill four working detectors and P5's other passes over one unusable corpus,
    /// and §4.2 makes that the EXPECTED case rather than an anomaly: identity is
    /// now per-checkout, so every warm-lane/task worktree derives an id nothing
    /// has indexed. A default sweep from any such worktree with the serve up would
    /// exit 125 with zero findings.
    ///
    /// So the refusal is scoped: an all-jcodemunch run set has nothing to salvage
    /// and hard-refuses (the §4.3 contract, and what B4/B5/B6 pin); a mixed or
    /// default run set degrades the jcodemunch-backed passes to the Noop seam,
    /// records them as unexamined, and keeps going, which is exactly the shape
    /// the unreachable-serve fail-soft already has. Either way the corpus is never
    /// queried.
    ///
    /// `false` for a pattern-less run: the default sweep is mixed by definition.
    pub(super) fn jcodemunch_only(&self) -> bool {
        match self {
            RunSet::DefaultSweep => false,
            RunSet::Named(rows) => rows
                .iter()
                .all(|detector| matches!(detector.jcodemunch, JcodemunchUse::Required { .. })),
        }
    }

    /// Return true when EVERY detector selected by `--pattern` refuses an empty
    /// task corpus, so a refusal costs the run nothing it could still have
    /// delivered: the blast-radius boundary [`RunSet::jcodemunch_only`] draws for
    /// an unusable index, drawn for an empty corpus.
    ///
    /// `false` for a pattern-less run: the default sweep is mixed by definition.
    pub(super) fn task_corpus_only(&self) -> bool {
        match self {
            RunSet::DefaultSweep => false,
            RunSet::Named(rows) => rows
                .iter()
                .all(|detector| detector.refuses_empty_task_corpus),
        }
    }
}

/// What one detector run produced.
pub(super) struct DetectorOutput {
    pub(super) findings: Vec<Finding>,
    /// Whether the detector's status lanes read the run's task statuses;
    /// [`DbUse::NotRead`] for one that reads none or was not run. On a
    /// status-reading row with an open census, `NotRead` is
    /// [`crate::task_rows::Degradation::LanesNotRun`]: breadcrumbed, never refused.
    pub(super) tasks_db: DbUse,
    /// Whether the detector's runs.db lanes read the run's runs.db;
    /// [`DbUse::NotRead`] for one that reads none or was not run. Every
    /// runs.db degradation is breadcrumbed, never refused.
    pub(super) runs_db: DbUse,
    /// What the detector's scan read, for a detector that reports it; `None`
    /// for every other row, and for a row that was not run.
    pub(super) scan: Option<ScanReport>,
}

/// One detector run's scan report: labelled counts of what it read, in the
/// order `cli::emit` prints them on its `reify-audit: <TOKEN> scan:` stdout
/// line. The detector owns its labels and any floor over them; the
/// dispatcher only carries the report.
pub(super) type ScanReport = Vec<(&'static str, usize)>;

impl From<Vec<Finding>> for DetectorOutput {
    fn from(findings: Vec<Finding>) -> Self {
        DetectorOutput {
            findings,
            tasks_db: DbUse::NotRead,
            runs_db: DbUse::NotRead,
            scan: None,
        }
    }
}

impl From<(Vec<Finding>, ptodo::ScanStats)> for DetectorOutput {
    fn from((findings, stats): (Vec<Finding>, ptodo::ScanStats)) -> Self {
        DetectorOutput {
            findings,
            tasks_db: stats.tasks_db,
            runs_db: DbUse::NotRead,
            scan: None,
        }
    }
}

/// PVAC's run: its findings, whether its owner lane read the statuses, and
/// its scan counts, which the merge gate's runner re-asserts.
impl From<pvac::PvacRun> for DetectorOutput {
    fn from(run: pvac::PvacRun) -> Self {
        DetectorOutput {
            findings: run.findings,
            tasks_db: run.tasks_db,
            runs_db: DbUse::NotRead,
            scan: Some(run.stats.counts()),
        }
    }
}

/// A bare `(findings, DbUse)` names no source, so each source a detector can
/// read has its own constructor rather than a tuple `From` that would pick one.
impl DetectorOutput {
    /// A status-reading detector's output: its [`DbUse`] is the task statuses'.
    fn reading_task_statuses((findings, tasks_db): (Vec<Finding>, DbUse)) -> Self {
        DetectorOutput {
            findings,
            tasks_db,
            runs_db: DbUse::NotRead,
            scan: None,
        }
    }

    /// A runs.db-reading detector's output: its [`DbUse`] is runs.db's.
    pub(super) fn reading_runs_db((findings, runs_db): (Vec<Finding>, DbUse)) -> Self {
        DetectorOutput {
            findings,
            tasks_db: DbUse::NotRead,
            runs_db,
            scan: None,
        }
    }
}

/// The P5 row's check: the sweep, reporting how it used runs.db.
fn p5_sweep(ctx: &AuditContext<'_>) -> DetectorOutput {
    DetectorOutput::reading_runs_db(p5_phantom_done::check(ctx))
}

/// The tokens of every row that reads task statuses, for messages that name
/// what `--require-tasks-db` can guard.
pub(super) fn status_reading_tokens() -> String {
    DETECTORS
        .iter()
        .filter(|detector| detector.reads_tasks_db)
        .map(|detector| detector.token)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The run-set helpers the cli children's test modules share.
#[cfg(test)]
pub(super) mod test_helpers {
    use super::RunSet;

    /// The run set a `--pattern` value resolves to; `None` is the pattern-less
    /// default sweep.
    pub(in crate::cli) fn run_set(pattern: Option<&str>) -> RunSet {
        match pattern {
            None => RunSet::DefaultSweep,
            Some(p) => RunSet::from_pattern(p)
                .unwrap_or_else(|e| panic!("--pattern {p:?} must resolve: {e}")),
        }
    }

    /// The token of each detector a run set dispatches, in dispatch order.
    pub(in crate::cli) fn tokens(run_set: &RunSet) -> Vec<&'static str> {
        run_set
            .detectors()
            .into_iter()
            .map(|detector| detector.token)
            .collect()
    }

    /// Whether a run with this `--pattern` value dispatches `token`'s detector.
    pub(in crate::cli) fn selects(token: &str, pattern: Option<&str>) -> bool {
        tokens(&run_set(pattern)).contains(&token)
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::{run_set, selects, tokens};
    use super::*;

    /// Guard: PDEAD and PUNTESTED are opt-in only — neither may run in the
    /// default (no --pattern) all-detector sweep.  A future refactor that
    /// accidentally folds either into the default run will trip this test.
    #[test]
    fn pdead_and_puntested_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PDEAD, None),
            "PDEAD must be opt-in only (not part of the default sweep)"
        );
        assert!(
            selects(pattern_flag::PDEAD, Some("PDEAD")),
            "PDEAD must activate when --pattern PDEAD is given"
        );
        assert!(
            !selects(pattern_flag::PUNTESTED, None),
            "PUNTESTED must be opt-in only (not part of the default sweep)"
        );
        assert!(
            selects(pattern_flag::PUNTESTED, Some("PUNTESTED")),
            "PUNTESTED must activate when --pattern PUNTESTED is given"
        );
    }

    /// `cli::run` dispatches through `DETECTORS` alone, so this is what stops an
    /// accepted `--pattern` token from running nothing: one row per token, in
    /// `--help` order, and `--pattern <token>` selecting that row and no other.
    #[test]
    fn every_pattern_token_selects_exactly_its_own_detector() {
        let row_tokens: Vec<&str> = DETECTORS.iter().map(|detector| detector.token).collect();
        assert_eq!(
            row_tokens,
            pattern_flag::TOKENS,
            "DETECTORS must hold one row per --pattern token, in --help order"
        );
        for &token in pattern_flag::TOKENS {
            assert_eq!(
                tokens(&run_set(Some(token))),
                [token],
                "--pattern {token} must select exactly its own row"
            );
        }
    }

    /// The pattern-less sweep is what every bare `reify-audit` invocation, and
    /// the /audit skill, runs. The skill documents exactly these five.
    #[test]
    fn default_sweep_is_exactly_p1_p2_p5_ptodo_pdssentinel() {
        assert_eq!(
            tokens(&RunSet::DefaultSweep),
            [
                pattern_flag::P1,
                pattern_flag::P2,
                pattern_flag::P5,
                pattern_flag::PTODO,
                pattern_flag::PDSSENTINEL,
            ],
            "the no-`--pattern` default sweep must run exactly these detectors, in row order"
        );
    }

    /// Only a run set in which every detector REQUIRES jcodemunch refuses an
    /// unusable index. P5 queries it in one pass only, so a run including P5
    /// always has passes to salvage.
    #[test]
    fn jcodemunch_only_run_set_excludes_a_partial_user() {
        for pattern in ["P1", "P1,PDEAD"] {
            assert!(
                run_set(Some(pattern)).jcodemunch_only(),
                "{pattern} is all-jcodemunch"
            );
        }
        for pattern in ["P5", "P1,P5"] {
            assert!(
                !run_set(Some(pattern)).jcodemunch_only(),
                "{pattern} includes P5, whose other passes never read the index"
            );
        }
    }

    /// The opt-in detectors PDEAD/PUNTESTED must be enabled when their token
    /// appears anywhere in a comma-separated `--pattern`, and stay off when
    /// absent or when no `--pattern` is given (they are not part of the default
    /// sweep). Selection is by named row, not by comparing the whole value to
    /// one token, which would break for any multi-token list.
    #[test]
    fn opt_in_detectors_selected_via_comma_list() {
        // PDEAD reached as a non-leading token in a comma list.
        assert!(
            selects(pattern_flag::PDEAD, Some("P2,PDEAD")),
            "P2,PDEAD must enable PDEAD"
        );
        assert!(
            !selects(pattern_flag::PDEAD, Some("P2,P5")),
            "P2,P5 must not enable PDEAD (token absent)"
        );
        assert!(
            !selects(pattern_flag::PDEAD, None),
            "no --pattern must not enable PDEAD (opt-in only)"
        );

        // PUNTESTED reached as a non-leading token in a comma list.
        assert!(
            selects(pattern_flag::PUNTESTED, Some("P2,PUNTESTED")),
            "P2,PUNTESTED must enable PUNTESTED"
        );
        assert!(
            !selects(pattern_flag::PUNTESTED, Some("P1,PDEAD")),
            "P1,PDEAD must not enable PUNTESTED (token absent)"
        );

        // A mixed opt-in list must enable BOTH opt-in detectors at once.
        assert!(
            selects(pattern_flag::PDEAD, Some("PDEAD,PUNTESTED"))
                && selects(pattern_flag::PUNTESTED, Some("PDEAD,PUNTESTED")),
            "PDEAD,PUNTESTED must enable both opt-in detectors"
        );
    }

    /// ε: PTODO is now part of the no-`--pattern` default all-detector sweep,
    /// mirroring P1/P2/P5: default (None) → true; explicit PTODO → true;
    /// non-PTODO pattern → false.
    #[test]
    fn ptodo_in_default_sweep() {
        assert!(
            selects(pattern_flag::PTODO, None),
            "PTODO must run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PTODO, Some("PTODO")),
            "PTODO must activate when --pattern PTODO is given"
        );
        assert!(
            !selects(pattern_flag::PTODO, Some("P2")),
            "PTODO must be excluded when a named non-PTODO pattern is given"
        );
    }

    /// PTODO must be selectable as a non-leading token in a comma-separated
    /// `--pattern` list (mirrors `opt_in_detectors_selected_via_comma_list`).
    #[test]
    fn ptodo_selected_via_comma_list() {
        assert!(
            selects(pattern_flag::PTODO, Some("P2,PTODO")),
            "P2,PTODO must enable PTODO"
        );
    }

    /// PDSSENTINEL participates in the no-`--pattern` default sweep, like
    /// PTODO. Default (None) → true; explicit PDSSENTINEL → true;
    /// a non-PDSSENTINEL named pattern (e.g. P2) → false.
    #[test]
    fn pdssentinel_in_default_sweep() {
        assert!(
            selects(pattern_flag::PDSSENTINEL, None),
            "PDSSENTINEL must run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PDSSENTINEL, Some("PDSSENTINEL")),
            "PDSSENTINEL must activate when --pattern PDSSENTINEL is given"
        );
        assert!(
            !selects(pattern_flag::PDSSENTINEL, Some("P2")),
            "PDSSENTINEL must be excluded when a named non-PDSSENTINEL pattern is given"
        );
    }

    /// PDSSENTINEL must be selectable as a non-leading token in a comma-separated
    /// `--pattern` list.
    #[test]
    fn pdssentinel_selected_via_comma_list() {
        assert!(
            selects(pattern_flag::PDSSENTINEL, Some("P1,PDSSENTINEL")),
            "P1,PDSSENTINEL must enable PDSSENTINEL"
        );
    }

    /// PDOCCOVER is OPT-IN — the assertion inverted relative to
    /// PTODO/PDSSENTINEL. Default (None) → FALSE; explicit
    /// PDOCCOVER → true; a named non-PDOCCOVER pattern → false.
    #[test]
    fn pdoccover_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PDOCCOVER, None),
            "PDOCCOVER must NOT run in the no-`--pattern` default sweep: its \
             findings are High severity and ratchet against a committed ledger, \
             so a drifting ledger would make every bare audit run exit non-zero"
        );
        assert!(
            selects(pattern_flag::PDOCCOVER, Some("PDOCCOVER")),
            "PDOCCOVER must activate when --pattern PDOCCOVER is given"
        );
        assert!(
            !selects(pattern_flag::PDOCCOVER, Some("P2")),
            "PDOCCOVER must be excluded when a named non-PDOCCOVER pattern is given"
        );
    }

    /// PDOCCOVER must be selectable as a NON-LEADING token in a
    /// comma-separated `--pattern` list — token-set membership, not a prefix
    /// match.
    #[test]
    fn pdoccover_selected_via_comma_list() {
        assert!(
            selects(pattern_flag::PDOCCOVER, Some("P1,PDOCCOVER")),
            "P1,PDOCCOVER must enable PDOCCOVER"
        );
    }

    /// PDCHECK is OPT-IN. The no-`--pattern` case being FALSE is the
    /// load-bearing assertion: `delivered-check-unsatisfiable-path` is High by
    /// design and the exit code is the High-severity count, so joining the
    /// default sweep would turn `scripts/reify-audit-predone-wrapper.sh`, the
    /// /audit skill and verify non-zero.
    #[test]
    fn pdcheck_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PDCHECK, None),
            "PDCHECK must NOT run in the no-`--pattern` default sweep: its High \
             findings drive the exit code, so every bare `reify-audit` \
             invocation would start exiting non-zero"
        );
        assert!(
            selects(pattern_flag::PDCHECK, Some("PDCHECK")),
            "PDCHECK must activate when --pattern PDCHECK is given"
        );
        assert!(
            !selects(pattern_flag::PDCHECK, Some("P2")),
            "PDCHECK must be excluded when a named non-PDCHECK pattern is given"
        );
    }

    /// PCITE is OPT-IN although it cannot move the exit code (Medium only):
    /// it reads every tracked non-prose file to build its oracle, and its
    /// residual is legitimately non-zero, so a pattern-less sweep must not
    /// pay for it or route its follow-ups unasked.
    #[test]
    fn pcite_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PCITE, None),
            "PCITE must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PCITE, Some("PCITE")),
            "PCITE must activate when --pattern PCITE is given"
        );
        assert!(
            !selects(pattern_flag::PCITE, Some("P2")),
            "PCITE must be excluded when a named non-PCITE pattern is given"
        );
    }

    /// PPRDSTATUS is OPT-IN: its High findings track a standing backlog of
    /// PRD prose, and the exit code is the High-severity count, so joining the
    /// default sweep would turn every bare `reify-audit` invocation non-zero.
    #[test]
    fn pprdstatus_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PPRDSTATUS, None),
            "PPRDSTATUS must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PPRDSTATUS, Some("PPRDSTATUS")),
            "PPRDSTATUS must activate when --pattern PPRDSTATUS is given"
        );
        assert!(
            !selects(pattern_flag::PPRDSTATUS, Some("P2")),
            "PPRDSTATUS must be excluded when a named non-PPRDSTATUS pattern is given"
        );
    }

    /// An empty task corpus refuses a PPRDSTATUS-only run and nothing wider:
    /// a mixed or pattern-less run keeps its other detectors running. The
    /// mixed partner is PDSSENTINEL, a tree detector that never reads the
    /// corpus.
    #[test]
    fn empty_task_corpus_refusal_is_scoped_to_a_pprdstatus_only_run() {
        assert!(
            run_set(Some("PPRDSTATUS")).task_corpus_only(),
            "a PPRDSTATUS-only run must refuse an empty task corpus"
        );
        for pattern in [None, Some("PDSSENTINEL"), Some("PDSSENTINEL,PPRDSTATUS")] {
            assert!(
                !run_set(pattern).task_corpus_only(),
                "--pattern {pattern:?} must not refuse an empty task corpus"
            );
        }
    }

    // -------------------------------------------------------------------
    // PLINECITE (task #6935) — hard line cites in source comments
    // -------------------------------------------------------------------

    /// PLINECITE is OPT-IN although its High line-cite and scope-empty
    /// findings move the exit code: its enforcement point is the merge-time
    /// infra gate `tests/infra/test_reify_audit_plinecite.sh`, which holds
    /// new debt at zero on main, so a pattern-less sweep would only repeat
    /// that gate's verdict as follow-up traffic.
    #[test]
    fn plinecite_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PLINECITE, None),
            "PLINECITE must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PLINECITE, Some("PLINECITE")),
            "PLINECITE must activate when --pattern PLINECITE is given"
        );
        assert!(
            !selects(pattern_flag::PLINECITE, Some("P2")),
            "PLINECITE must be excluded when a named non-PLINECITE pattern is given"
        );
    }

    /// POLDCORE is OPT-IN: each High awaits a hold-or-release ruling, and the
    /// exit code is the High count.
    #[test]
    fn poldcore_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::POLDCORE, None),
            "POLDCORE must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::POLDCORE, Some("POLDCORE")),
            "POLDCORE must activate when --pattern POLDCORE is given"
        );
        assert!(
            !selects(pattern_flag::POLDCORE, Some("P2")),
            "POLDCORE must be excluded when a named non-POLDCORE pattern is given"
        );
    }

    /// PDROP is OPT-IN: its findings are High, and the exit code is the High
    /// count.
    #[test]
    fn pdrop_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PDROP, None),
            "PDROP must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PDROP, Some("PDROP")),
            "PDROP must activate when --pattern PDROP is given"
        );
        assert!(
            !selects(pattern_flag::PDROP, Some("P2")),
            "PDROP must be excluded when a named non-PDROP pattern is given"
        );
    }

    /// PVAC is OPT-IN: its findings are High, and the exit code is the High
    /// count, so a dead allowlist owner would red every bare run.
    #[test]
    fn pvac_is_opt_in_not_in_default_sweep() {
        assert!(
            !selects(pattern_flag::PVAC, None),
            "PVAC must NOT run in the no-`--pattern` default sweep"
        );
        assert!(
            selects(pattern_flag::PVAC, Some("PVAC")),
            "PVAC must activate when --pattern PVAC is given"
        );
        assert!(
            !selects(pattern_flag::PVAC, Some("P2")),
            "PVAC must be excluded when a named non-PVAC pattern is given"
        );
    }

    /// An empty task corpus refuses a run whose every detector needs the
    /// corpus, and nothing wider.
    #[test]
    fn empty_task_corpus_refusal_covers_poldcore_only_runs() {
        for pattern in ["POLDCORE", "PPRDSTATUS,POLDCORE"] {
            assert!(
                run_set(Some(pattern)).task_corpus_only(),
                "--pattern {pattern} must refuse an empty task corpus"
            );
        }
        assert!(
            !run_set(Some("PDSSENTINEL,POLDCORE")).task_corpus_only(),
            "--pattern PDSSENTINEL,POLDCORE must not refuse an empty task corpus"
        );
    }

    /// P1, P2 and P5 read the task corpus, so a run of only them refuses an
    /// empty one. PDEAD and PUNTESTED are corpus checks too, but they read the
    /// jcodemunch index, so a run that adds either keeps running.
    #[test]
    fn empty_task_corpus_refusal_covers_p1_p2_p5_only_runs() {
        for pattern in ["P1", "P2", "P5", "P1,P2,P5", "P5,POLDCORE"] {
            assert!(
                run_set(Some(pattern)).task_corpus_only(),
                "--pattern {pattern} must refuse an empty task corpus"
            );
        }
        for pattern in ["P1,PDEAD", "P5,PUNTESTED", "PDEAD", "PUNTESTED"] {
            assert!(
                !run_set(Some(pattern)).task_corpus_only(),
                "--pattern {pattern} must not refuse an empty task corpus"
            );
        }
    }
}
