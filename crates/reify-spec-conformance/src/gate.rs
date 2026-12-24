//! The divergence-baseline gate: lanes (a), (b), (d) and structural row
//! validation, over one run of the corpus.
//!
//! * (a) every observed FAIL fingerprint must be a baseline row;
//! * (b) a row whose fixture was OBSERVED this run (PASS/FAIL/BASELINED) but
//!   whose fingerprint no longer fires is stale — rows on UNPROVABLE or
//!   WAIVED fixtures are neither stale nor live, since their substrate is
//!   absent, and a `parity-divergence` row is the parity gate's to judge
//!   (`crate::parity::ParityOutcome::stale_rows`), since the judge run never
//!   fires one;
//! * (d) after seeding, an addition needs `:: l2: esc-N-N` (`seeding.rs`);
//! * structural: a row's fixture is in the corpus, and its anchor is live and
//!   among that fixture's `anchors:`.
//!
//! Lane (c), a row whose owner task is terminal, is NOT here: task statuses
//! reach Rust only through reify-audit, so it is PTODO's liveness lane over
//! this file (`reify-audit --pattern PTODO`), which never reds the DB-absent
//! merge gate (PTODO PRD §19).

use std::fmt::Write as _;

use crate::anchors::{AnchorIndex, AnchorStatus};
use crate::baseline::BaselineFile;
use crate::error::HarnessError;
use crate::layout::{BASELINE_PATH, Layout};
use crate::observe::RunnerSet;
use crate::run::{CaseResult, run_corpus};
use crate::seeding::{SeedSource, SeedState, lane_d_violations, seed_state};
use crate::verdict::{FingerprintHead, MismatchKind, Verdict};

/// Which rule a violation breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    A,
    B,
    D,
    Structural,
}

impl Lane {
    fn label(self) -> &'static str {
        match self {
            Lane::A => "lane (a)",
            Lane::B => "lane (b)",
            Lane::D => "lane (d)",
            Lane::Structural => "structural",
        }
    }
}

/// One gate violation. `subject` is the fingerprint (lane a) or the row text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub lane: Lane,
    pub subject: String,
    pub why: String,
}

/// Everything one gate run found.
#[derive(Debug, Clone)]
pub struct GateReport {
    pub violations: Vec<Violation>,
    pub seed: SeedState,
    pub cases: Vec<CaseResult>,
    pub baseline: BaselineFile,
}

impl GateReport {
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }

    fn count(&self, lane: Lane) -> usize {
        self.violations.iter().filter(|v| v.lane == lane).count()
    }

    /// The report: every lane's status, then every violation.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "spec-conformance divergence gate: {} case(s), {} baseline row(s) in {BASELINE_PATH}",
            self.cases.len(),
            self.baseline.rows.len()
        );
        let _ = writeln!(
            out,
            "lane (a) unbaselined divergences: {}",
            self.count(Lane::A)
        );
        let _ = writeln!(out, "lane (b) stale rows: {}", self.count(Lane::B));
        let _ = writeln!(
            out,
            "lane (c) owner liveness: reported by `reify-audit --pattern PTODO` where task statuses are available"
        );
        match &self.seed {
            SeedState::Unarmed => {
                let _ = writeln!(
                    out,
                    "lane (d): UNARMED (no committed or working version carries SEEDING_MARKER)"
                );
            }
            SeedState::Armed { seed, source } => {
                let from = match source {
                    SeedSource::Commit(sha) => format!("commit {}", &sha[..sha.len().min(12)]),
                    SeedSource::WorkingTree => "the working tree".to_string(),
                };
                let _ = writeln!(
                    out,
                    "lane (d): ARMED (seed: {} row(s) from {from}); unmarked additions: {}",
                    seed.len(),
                    self.count(Lane::D)
                );
            }
        }
        let _ = writeln!(out, "structural: {}", self.count(Lane::Structural));
        for v in &self.violations {
            let _ = writeln!(
                out,
                "violation: {}: {} -- {}",
                v.lane.label(),
                v.subject,
                v.why
            );
        }
        out
    }

    /// The shrink-only rewrite: stale rows dropped, header and marker kept.
    /// Never adds a row. The rows keep their canonical order: [`check`]
    /// parsed them strictly, and the write path sorts the file first
    /// ([`sort_baseline`]).
    pub fn shrunk_baseline(&self) -> BaselineFile {
        let stale: Vec<&str> = self
            .violations
            .iter()
            .filter(|v| v.lane == Lane::B)
            .map(|v| v.subject.as_str())
            .collect();
        let mut file = self.baseline.clone();
        file.rows.retain(|r| !stale.contains(&r.render().as_str()));
        file
    }

    /// A row template for every unbaselined divergence. An owner task must be
    /// filed before the row is written, so these are printed, never written.
    pub fn row_templates(&self) -> Vec<String> {
        self.violations
            .iter()
            .filter(|v| v.lane == Lane::A)
            .map(|v| {
                let anchors = self
                    .cases
                    .iter()
                    .find(|c| c.fixture == FingerprintHead::parse(&v.subject).fixture)
                    .map(|c| c.anchors.join("|"))
                    .unwrap_or_default();
                format!("{} :: {anchors} :: #NNNN :: <description>", v.subject)
            })
            .collect()
    }
}

fn baseline_io(e: std::io::Error) -> Vec<HarnessError> {
    vec![HarnessError::Io {
        path: BASELINE_PATH.to_string(),
        err: e.to_string(),
    }]
}

/// Rewrite the baseline in canonical form with its rows sorted: a row added
/// by hand in the wrong place is the one mistake [`check`]'s strict parse
/// rejects that a rewrite can repair. Returns whether the file changed. Every
/// other malformed line is still an error, and then the file is untouched.
pub fn sort_baseline(layout: &Layout) -> Result<bool, Vec<HarnessError>> {
    let text = std::fs::read_to_string(layout.baseline_path()).map_err(baseline_io)?;
    let canonical = BaselineFile::parse_any_order(&text)?.render();
    if canonical == text {
        return Ok(false);
    }
    std::fs::write(layout.baseline_path(), canonical).map_err(baseline_io)?;
    Ok(true)
}

/// Run the corpus once and evaluate every lane.
pub fn check(layout: &Layout, runners: &RunnerSet) -> Result<GateReport, Vec<HarnessError>> {
    let text = std::fs::read_to_string(layout.baseline_path()).map_err(baseline_io)?;
    let baseline = BaselineFile::parse(&text)?;
    let cases = run_corpus(layout, runners, &baseline)?;
    let index = AnchorIndex::load(layout.root())?;
    let seed = seed_state(layout.root(), BASELINE_PATH).map_err(|e| vec![e])?;
    let mut violations = Vec::new();

    for case in &cases {
        if let Verdict::Fail(mismatches) = &case.verdict {
            for m in mismatches {
                violations.push(Violation {
                    lane: Lane::A,
                    subject: m.fingerprint_at(&case.fixture),
                    why: format!(
                        "an unbaselined divergence in {}: fix it, or file an owner task and baseline it",
                        case.fixture
                    ),
                });
            }
        }
    }

    for row in &baseline.rows {
        let subject = row.render();
        let head = FingerprintHead::parse(&row.fingerprint);
        let fixture = head.fixture;
        let Some(case) = cases.iter().find(|c| c.fixture == fixture) else {
            violations.push(Violation {
                lane: Lane::Structural,
                subject,
                why: format!("names {fixture}, which is not in the fixture corpus"),
            });
            continue;
        };
        if index.resolve(&row.anchor) != AnchorStatus::Live {
            violations.push(Violation {
                lane: Lane::Structural,
                subject: subject.clone(),
                why: format!("anchor {} is not live in the spec", row.anchor),
            });
        }
        if !case.anchors.contains(&row.anchor) {
            violations.push(Violation {
                lane: Lane::Structural,
                subject: subject.clone(),
                why: format!("anchor {} is not among {fixture}'s `anchors:`", row.anchor),
            });
        }
        // A parity row fires only in the parity gate, never in the judge run;
        // its staleness is `parity::ParityOutcome::stale_rows`, judged by the
        // parity gate's real-tree test on the fixtures whose binary side it
        // observed.
        if let Some(fired) = &case.fired_fingerprints
            && head.kind != Some(MismatchKind::ParityDivergence)
            && !fired.contains(&row.fingerprint)
        {
            violations.push(Violation {
                lane: Lane::B,
                subject,
                why: format!(
                    "{fixture} was observed and no longer produces this divergence; drop the row"
                ),
            });
        }
    }

    for row in lane_d_violations(&seed, &baseline) {
        violations.push(Violation {
            lane: Lane::D,
            subject: row.render(),
            why: "added after seeding without an L2 ruling (`:: l2: esc-N-N`)".to_string(),
        });
    }

    Ok(GateReport {
        violations,
        seed,
        cases,
        baseline,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Driver, Tier};
    use crate::layout::{BASELINE_PATH, FIXTURES_DIR, Layout};
    use crate::observe::{Observation, RunnerSet};
    use crate::test_support::{
        Canned, TWO_ANCHOR_SPEC, commit_baseline, error_obs, git, repo_with_spec, write,
    };
    use reify_core::DiagnosticCode;
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    fn fx(name: &str) -> String {
        format!("{FIXTURES_DIR}/9.2/{name}.ri")
    }

    /// `fast` fixtures a/b observed through the double; `cli` fixture u has no
    /// runner (UNPROVABLE); w is deferred (WAIVED).
    fn mini_repo(baseline_rows: &[String]) -> tempfile::TempDir {
        let dir = repo_with_spec(TWO_ANCHOR_SPEC, "sc-0dead0 2026-08-27 retired\n");
        let root = dir.path();
        let head = |tier: &str| {
            format!(
                "//@ anchors: sc-f3d1cd\n//@ tier: {tier}\n//@ driver: check\n//@ mode: accept\n"
            )
        };
        write(root, &fx("a"), &format!("{}let x = 1\n", head("fast")));
        write(root, &fx("b"), &format!("{}let x = 1\n", head("fast")));
        write(root, &fx("u"), &format!("{}let x = 1\n", head("cli")));
        write(
            root,
            &fx("w"),
            &format!("{}//@ deferred: #6909 later\nlet x = 1\n", head("fast")),
        );
        let mut rows = baseline_rows.to_vec();
        rows.sort();
        write(
            root,
            BASELINE_PATH,
            &format!(
                "# test baseline\n{}",
                rows.iter().map(|r| format!("{r}\n")).collect::<String>()
            ),
        );
        dir
    }

    fn runners(failing: &[&str]) -> RunnerSet {
        let by_path: BTreeMap<String, Observation> = failing
            .iter()
            .map(|n| (fx(n), error_obs(DiagnosticCode::FallbackType, 5)))
            .collect();
        let mut set = RunnerSet::in_tree();
        set.register(
            Tier::Fast,
            Driver::Check,
            Box::new(Canned {
                by_path,
                calls: Rc::new(Cell::new(0)),
            }),
        );
        set
    }

    fn fail_fp(name: &str) -> String {
        format!(
            "{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check",
            fx(name)
        )
    }

    fn row(fp: &str, anchor: &str) -> String {
        format!("{fp} :: {anchor} :: #6908 :: test row")
    }

    fn report(rows: &[String], failing: &[&str]) -> GateReport {
        let dir = mini_repo(rows);
        check(&Layout::for_repo(dir.path()), &runners(failing)).expect("gate runs")
    }

    fn lanes(r: &GateReport) -> Vec<(Lane, String)> {
        r.violations
            .iter()
            .map(|v| (v.lane, v.subject.clone()))
            .collect()
    }

    #[test]
    fn a_clean_tree_reports_every_lane_and_unarmed() {
        let r = report(&[], &[]);
        assert!(r.violations.is_empty(), "{:#?}", r.violations);
        let text = r.render();
        for lane in [
            "lane (a)",
            "lane (b)",
            "lane (c)",
            "lane (d): UNARMED",
            "structural",
        ] {
            assert!(text.contains(lane), "report must print {lane}:\n{text}");
        }
    }

    #[test]
    fn lane_a_reds_an_unbaselined_divergence() {
        let r = report(&[], &["a"]);
        assert_eq!(lanes(&r), vec![(Lane::A, fail_fp("a"))]);
        assert!(r.render().contains(&fail_fp("a")));
    }

    #[test]
    fn a_baselined_divergence_is_quiet() {
        let r = report(&[row(&fail_fp("a"), "sc-f3d1cd")], &["a"]);
        assert!(r.violations.is_empty(), "{:#?}", r.violations);
    }

    #[test]
    fn lane_b_reds_a_row_that_no_longer_fires() {
        let stale = row(&fail_fp("b"), "sc-f3d1cd");
        let r = report(std::slice::from_ref(&stale), &[]);
        assert_eq!(lanes(&r), vec![(Lane::B, stale)]);
    }

    #[test]
    fn a_parity_row_is_not_stale_on_a_passing_judge_run() {
        let parity = row(
            &format!("{}@parity-divergence:ERROR:E_FALLBACK_TYPE:check", fx("a")),
            "sc-f3d1cd",
        );
        let r = report(std::slice::from_ref(&parity), &[]);
        assert!(
            r.cases
                .iter()
                .any(|c| c.fixture == fx("a") && c.fired_fingerprints.is_some()),
            "control: fixture a's judge run is observed"
        );
        assert!(
            r.violations.is_empty(),
            "a parity row's staleness is the parity gate's, never the judge run's: {:#?}",
            r.violations
        );
    }

    #[test]
    fn rows_on_unprovable_or_waived_fixtures_are_neither_stale_nor_live() {
        let r = report(
            &[
                row(&fail_fp("u"), "sc-f3d1cd"),
                row(&fail_fp("w"), "sc-f3d1cd"),
            ],
            &[],
        );
        assert!(r.violations.is_empty(), "{:#?}", r.violations);
    }

    #[test]
    fn structural_rules_red_bad_rows() {
        let ghost = row(&fail_fp("ghost"), "sc-f3d1cd");
        let dead = row(&fail_fp("u"), "sc-0dead0");
        let foreign = row(&fail_fp("u").replace("check", "parse"), "sc-000001");
        let r = report(&[ghost.clone(), dead.clone(), foreign.clone()], &[]);
        let structural: Vec<String> = r
            .violations
            .iter()
            .filter(|v| v.lane == Lane::Structural)
            .map(|v| v.subject.clone())
            .collect();
        for bad in [&ghost, &dead, &foreign] {
            assert!(
                structural.contains(bad),
                "{bad} must be a structural violation: {:#?}",
                r.violations
            );
        }
    }

    #[test]
    fn lane_d_reds_an_unmarked_post_seed_addition() {
        let dir = mini_repo(&[]);
        let root = dir.path();
        git(root, &["init", "-q"]);
        git(root, &["add", "."]);
        git(root, &["commit", "-q", "-m", "tree"]);
        let r_a = row(&fail_fp("u"), "sc-f3d1cd");
        commit_baseline(root, &format!("# h\nSEEDING_MARKER\n{r_a}\n"), "seed");
        let r_c = row(&fail_fp("w"), "sc-f3d1cd");
        commit_baseline(
            root,
            &format!("# h\nSEEDING_MARKER\n{r_a}\n{r_c}\n"),
            "unmarked addition",
        );
        let r = check(&Layout::for_repo(root), &runners(&[])).unwrap();
        assert_eq!(lanes(&r), vec![(Lane::D, r_c)]);
        assert!(r.render().contains("lane (d): ARMED"), "{}", r.render());
    }

    #[test]
    fn sort_baseline_repairs_row_order_only() {
        let a = row(&fail_fp("a"), "sc-f3d1cd");
        let b = row(&fail_fp("b"), "sc-f3d1cd");
        let dir = mini_repo(&[]);
        let layout = Layout::for_repo(dir.path());
        let unsorted = format!("# test baseline\n{b}\n{a}\n");
        write(dir.path(), BASELINE_PATH, &unsorted);
        assert!(
            check(&layout, &runners(&["a", "b"])).is_err(),
            "strict parse"
        );

        assert_eq!(sort_baseline(&layout), Ok(true));
        let sorted = format!("# test baseline\n{a}\n{b}\n");
        assert_eq!(
            std::fs::read_to_string(layout.baseline_path()).unwrap(),
            sorted
        );
        assert_eq!(sort_baseline(&layout), Ok(false), "already canonical");
        let r = check(&layout, &runners(&["a", "b"])).expect("sorted file parses");
        assert!(r.violations.is_empty(), "{:#?}", r.violations);

        let broken = format!("{b}\nnot a row\n{a}\n");
        write(dir.path(), BASELINE_PATH, &broken);
        assert!(sort_baseline(&layout).is_err());
        assert_eq!(
            std::fs::read_to_string(layout.baseline_path()).unwrap(),
            broken,
            "a malformed file is left untouched"
        );
    }

    #[test]
    fn a_malformed_baseline_is_a_harness_error() {
        let dir = mini_repo(&[]);
        write(dir.path(), BASELINE_PATH, "not a row\n");
        assert!(check(&Layout::for_repo(dir.path()), &RunnerSet::in_tree()).is_err());
    }
}
