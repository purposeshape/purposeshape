//! What this crate's integration tests share, compiled into each one through
//! `mod support;` (cargo discovers only top-level `tests/*.rs`, so this is not
//! a test binary of its own, and no test file imports another).
//!
//! It holds the fast-tier runner. The bins (`RunnerSet::in_tree`) cannot
//! register it: it compiles through reify-test-support's check-faithful rung,
//! and crate rule `reify-test-support-is-dev-only` keeps that crate a
//! dev-dependency, which a `[[bin]]` cannot use. The test targets — where the
//! fast-tier gate runs — register it through `RunnerSet::register`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use reify_spec_conformance::fixture::{Driver, Fixture, Phase, Tier};
use reify_spec_conformance::observe::{Observation, ObservedDiagnostic, Runner, RunnerSet};
use reify_test_support::check_faithful::{self, FaithfulPhase};

/// The repo root, from the run-time `CARGO_MANIFEST_DIR`, never baked with a
/// compile-time macro: a baked path relinks the test on every warm-lane seed
/// (adoption-ratchet row `test-path-baked-at-compile-time`).
pub fn repo_root() -> PathBuf {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .filter(|v| !v.is_empty())
        .expect("CARGO_MANIFEST_DIR is set at run time by cargo test / nextest");
    PathBuf::from(dir).join("../..")
}

/// The fast-tier `check` runner: `reify check`'s front end on the fixture
/// file at its own path, through `check_faithful::check_file`.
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
        let check = catch_unwind(AssertUnwindSafe(|| check_faithful::check_file(&path))).map_err(
            |panic| {
                let what = panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("a non-string payload");
                format!("the compiler panicked checking {}: {what}", fixture.path)
            },
        )?;
        Ok(Observation {
            diagnostics: check
                .diagnostics
                .iter()
                .map(|d| {
                    let phase = match d.phase {
                        FaithfulPhase::Parse => Phase::Parse,
                        FaithfulPhase::Check => Phase::Check,
                    };
                    ObservedDiagnostic::from_diagnostic(phase, &d.diagnostic, &source)
                })
                .collect(),
        })
    }
}

/// The bins' runner set plus the fast-tier `check` runner over the fixtures
/// under `repo_root`.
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
