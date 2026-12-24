//! What this crate's integration tests share, compiled into each one through
//! `mod support;` (cargo discovers only top-level `tests/*.rs`, so this is not
//! a test binary of its own, and no test file imports another).
//!
//! It holds the fast-tier runners: `check` ([`FaithfulRunner`]) and `eval`
//! ([`ValueRunner`]). The bins (`RunnerSet::in_tree`) cannot register them:
//! they compile through reify-test-support's check-faithful rung, and crate
//! rule `reify-test-support-is-dev-only` keeps that crate a dev-dependency,
//! which a `[[bin]]` cannot use. The test targets — where the fast-tier gate
//! runs — register them through `RunnerSet::register`.
//!
//! Items a consumer may not use carry `#[allow(dead_code)]`: each test target
//! compiles its own copy of this module and uses a subset of it
//! (`parity_gate.rs` needs only [`phase_of`]).

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use reify_ir::{CompiledExprKind, Value};
use reify_spec_conformance::anchors::SPEC_PATH;
use reify_spec_conformance::coverage::{self, CoverageReport, SpecOutline, Waivers};
use reify_spec_conformance::fixture::{Driver, Fixture, Mode, Phase, Tier};
use reify_spec_conformance::layout::{COVERAGE_WAIVERS_PATH, Layout, load_corpus};
use reify_spec_conformance::observe::{
    Observation, ObservedDiagnostic, ObservedValue, Runner, RunnerSet,
};
use reify_test_support::check_faithful::{self, FaithfulCheck, FaithfulPhase};
use reify_test_support::expr_value;

/// The fast-tier `check` runner: `reify check`'s front end on the fixture
/// file at its own path, through `check_faithful::check_file_source`.
///
/// It observes parsing and compiling only, so its verdicts are front-end
/// verdicts. A `phase: eval` fixture is UNPROVABLE naming #6773. A
/// `mode: accept` PASS means "`reify check`'s front end accepts it", not
/// "`reify check` accepts it": the binary goes on to evaluate the program,
/// and an eval-phase Error it would raise there is not observed here. The
/// eval half of an accept verdict is owned by the shared engine
/// constructor, DCI alpha #6773.
#[allow(dead_code)]
struct FaithfulRunner {
    repo_root: PathBuf,
}

impl Runner for FaithfulRunner {
    fn observe(&self, fixture: &Fixture) -> Result<Observation, String> {
        if fixture.phase == Some(Phase::Eval) {
            return Err(
                "an eval-phase rejection needs `reify check`'s engine (solver and compute \
                 trampolines); the in-process check-faithful rung stops after compiling, and \
                 the shared engine constructor is DCI alpha #6773"
                    .to_string(),
            );
        }
        let (check, source) = check_fixture(&self.repo_root, fixture)?;
        Ok(Observation {
            diagnostics: observed_diagnostics(&check, &source),
            value: None,
        })
    }
}

/// `reify check`'s front end on the fixture file at its own path, and the
/// source it read. A compiler panic is the fixture's UNPROVABLE reason.
fn check_fixture(repo_root: &Path, fixture: &Fixture) -> Result<(FaithfulCheck, String), String> {
    let path = repo_root.join(&fixture.path);
    let source = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let check = catch_unwind(AssertUnwindSafe(|| {
        check_faithful::check_file_source(&path, &source)
    }))
    .map_err(|panic| {
        let what = reify_core::panic_payload_str(panic.as_ref())
            .unwrap_or("a payload that is neither &str nor String");
        format!("the compiler panicked checking {}: {what}", fixture.path)
    })?;
    Ok((check, source))
}

fn observed_diagnostics(check: &FaithfulCheck, source: &str) -> Vec<ObservedDiagnostic> {
    check
        .diagnostics
        .iter()
        .map(|d| ObservedDiagnostic::from_diagnostic(phase_of(d.phase), &d.diagnostic, source))
        .collect()
}

/// The fast-tier `eval` runner, for value fixtures only: the front end as
/// [`FaithfulRunner`] runs it, then the queried cell's value through
/// `reify_test_support::expr_value`, reify-expr's evaluator over the compiled
/// cells.
///
/// It is NOT `reify eval`'s engine: no solve, no determinacy snapshot, no
/// realization, no kernel. It observes operator semantics only, so it refuses
/// what it cannot observe: any mode but `value`, and a module whose cells use
/// a determinacy predicate (which would read undef here). Each refusal names
/// the shared engine constructor, DCI alpha #6773; the fixtures it judges keep
/// their (fast, eval) pair when an engine-backed runner replaces this one.
#[allow(dead_code)]
struct ValueRunner {
    repo_root: PathBuf,
}

impl Runner for ValueRunner {
    fn observe(&self, fixture: &Fixture) -> Result<Observation, String> {
        if fixture.mode != Mode::Value {
            return Err(format!(
                "a `driver: eval, mode: {}` fixture needs `reify eval`'s engine; the fast-tier \
                 value runner observes `mode: value` only, and the shared engine constructor is \
                 DCI alpha #6773",
                fixture.mode.as_str()
            ));
        }
        let query = fixture
            .query
            .as_ref()
            .ok_or("a value fixture declares a `query` (value-needs-query)")?;
        let (check, source) = check_fixture(&self.repo_root, fixture)?;
        let diagnostics = observed_diagnostics(&check, &source);
        if !check.errors().is_empty() {
            // The judge FAILs the Error; there is no value to observe.
            return Ok(Observation {
                diagnostics,
                value: None,
            });
        }
        if uses_a_determinacy_predicate(&check) {
            return Err(
                "the module reads a determinacy predicate, which needs the engine's determinacy \
                 snapshot (the fast-tier value runner has none); the shared engine constructor \
                 is DCI alpha #6773"
                    .to_string(),
            );
        }
        let value = expr_value::let_value(&check, &query.name)?;
        Ok(Observation {
            diagnostics,
            value: Some(observed_value(value)),
        })
    }
}

/// Whether any value cell of the entry module's templates reads a
/// determinacy predicate. The whole module, not just the queried cell: the
/// queried cell may read one through another cell.
fn uses_a_determinacy_predicate(check: &FaithfulCheck) -> bool {
    let mut found = false;
    for template in &check.entry().templates {
        for expr in template
            .value_cells
            .iter()
            .filter_map(|vc| vc.default_expr.as_ref())
        {
            expr.walk(&mut |e| {
                if matches!(e.kind, CompiledExprKind::DeterminacyPredicate { .. }) {
                    found = true;
                }
            });
        }
    }
    found
}

/// The suite's typed value for an evaluated one. Any value that is not a
/// Bool or undef is `Other`, its debug text for humans only.
fn observed_value(value: Value) -> ObservedValue {
    match value {
        Value::Undef => ObservedValue::Undef,
        Value::Bool(b) => ObservedValue::Bool(b),
        other => ObservedValue::Other(format!("{other:?}")),
    }
}

/// The suite's phase for a check-faithful phase.
pub fn phase_of(phase: FaithfulPhase) -> Phase {
    match phase {
        FaithfulPhase::Parse => Phase::Parse,
        FaithfulPhase::Check => Phase::Check,
    }
}

/// The real tree's spec outline and its coverage by the corpus: the spec's
/// anchored paragraphs against every corpus fixture's `anchors:` (deferred
/// fixtures included: a cite is a cite), with the committed waivers applied.
/// Panics naming the input that does not load.
#[allow(dead_code)]
pub fn corpus_coverage(layout: &Layout) -> (SpecOutline, CoverageReport) {
    let read = |rel: &str| {
        std::fs::read_to_string(layout.root().join(rel))
            .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
    };
    let outline = SpecOutline::parse(&read(SPEC_PATH));
    let corpus = load_corpus(layout);
    assert!(
        corpus.errors.is_empty(),
        "harness errors in the corpus:\n{:#?}",
        corpus.errors
    );
    let cited: BTreeSet<String> = corpus
        .fixtures
        .iter()
        .flat_map(|f| f.anchors.iter().cloned())
        .collect();
    let waivers = Waivers::parse(&read(COVERAGE_WAIVERS_PATH))
        .unwrap_or_else(|problems| panic!("{COVERAGE_WAIVERS_PATH} is malformed:\n{problems:#?}"));
    let report = coverage::derive(&outline, &cited, &waivers);
    (outline, report)
}

/// Whether `section` is §9.2 or one of its subsections.
#[allow(dead_code)]
pub fn in_section_9_2(section: Option<&str>) -> bool {
    section.is_some_and(|s| s == "9.2" || s.starts_with("9.2."))
}

/// The bins' runner set plus the fast-tier `check` and `eval` runners over
/// the fixtures under `repo_root`.
#[allow(dead_code)]
pub fn faithful_runner_set(repo_root: &Path) -> RunnerSet {
    let mut set = RunnerSet::in_tree();
    set.register(
        Tier::Fast,
        Driver::Check,
        Box::new(FaithfulRunner {
            repo_root: repo_root.to_path_buf(),
        }),
    );
    set.register(
        Tier::Fast,
        Driver::Eval,
        Box::new(ValueRunner {
            repo_root: repo_root.to_path_buf(),
        }),
    );
    set
}
