//! What this crate's integration tests share, compiled into each one through
//! `mod support;` (cargo discovers only top-level `tests/*.rs`, so this is not
//! a test binary of its own, and no test file imports another).
//!
//! It holds the fast-tier runner. The bins (`RunnerSet::in_tree`) cannot
//! register it: it compiles through reify-test-support's check-faithful rung,
//! and crate rule `reify-test-support-is-dev-only` keeps that crate a
//! dev-dependency, which a `[[bin]]` cannot use. The test targets — where the
//! fast-tier gate runs — register it through `RunnerSet::register`.
//!
//! Items a consumer may not use carry `#[allow(dead_code)]`: each test target
//! compiles its own copy of this module and uses a subset of it
//! (`parity_gate.rs` needs only [`phase_of`]).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use reify_spec_conformance::fixture::{Driver, Fixture, Phase, Tier};
use reify_spec_conformance::observe::{Observation, ObservedDiagnostic, Runner, RunnerSet};
use reify_test_support::check_faithful::{self, FaithfulPhase};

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
        let path = self.repo_root.join(&fixture.path);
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
        Ok(Observation {
            diagnostics: check
                .diagnostics
                .iter()
                .map(|d| {
                    ObservedDiagnostic::from_diagnostic(phase_of(d.phase), &d.diagnostic, &source)
                })
                .collect(),
            value: None,
        })
    }
}

/// The suite's phase for a check-faithful phase.
pub fn phase_of(phase: FaithfulPhase) -> Phase {
    match phase {
        FaithfulPhase::Parse => Phase::Parse,
        FaithfulPhase::Check => Phase::Check,
    }
}

/// The bins' runner set plus the fast-tier `check` runner over the fixtures
/// under `repo_root`.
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
    set
}
