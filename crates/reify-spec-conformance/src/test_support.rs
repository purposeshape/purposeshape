//! Builders shared by the crate's unit tests (compiled under `cfg(test)`
//! only), so no test module imports another module's tests: a file writer,
//! a mini-repo with the spec and tombstone sidecar, sanitized git, and a
//! canned test-double [`Runner`].
//!
//! `tests/seeded_fire.rs` is a separate crate and cannot see this module; it
//! keeps its own copies.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use reify_core::{DiagnosticCode, Severity};

use crate::fixture::{Fixture, Phase};
use crate::layout::BASELINE_PATH;
use crate::observe::{Observation, ObservedDiagnostic, Runner};

/// A spec carrying two live anchors, `sc-f3d1cd` and `sc-000001`.
pub(crate) const TWO_ANCHOR_SPEC: &str =
    "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n";

/// Write `text` to `root/rel`, creating its parents.
pub(crate) fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A tempdir repo holding only `docs/reify-language-spec.md` (`spec`) and
/// its tombstone sidecar (`tombstones`).
pub(crate) fn repo_with_spec(spec: &str, tombstones: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docs/reify-language-spec.md", spec);
    write(
        dir.path(),
        "docs/reify-language-spec.tombstones",
        tombstones,
    );
    dir
}

/// Run git in `root` through the sanitized constructor, with identity,
/// hooks and signing pinned so the host's config cannot interfere.
pub(crate) fn git(root: &Path, args: &[&str]) {
    let out = reify_git_env::command(root)
        .args([
            "-c",
            "user.name=seed-test",
            "-c",
            "user.email=seed-test@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Write the divergence baseline as `text` and commit it alone.
pub(crate) fn commit_baseline(root: &Path, text: &str, msg: &str) {
    write(root, BASELINE_PATH, text);
    git(root, &["add", BASELINE_PATH]);
    git(root, &["commit", "-q", "-m", msg]);
}

/// A test-double runner: a canned observation per fixture path (empty when
/// none is canned), and a count of how often it was asked.
pub(crate) struct Canned {
    pub(crate) by_path: BTreeMap<String, Observation>,
    pub(crate) calls: Rc<Cell<usize>>,
}

impl Runner for Canned {
    fn observe(&self, fixture: &Fixture) -> Result<Observation, String> {
        self.calls.set(self.calls.get() + 1);
        Ok(self.by_path.get(&fixture.path).cloned().unwrap_or_default())
    }
}

/// One check-phase Error with `code` on `line`.
pub(crate) fn error_obs(code: DiagnosticCode, line: usize) -> Observation {
    Observation {
        diagnostics: vec![ObservedDiagnostic {
            severity: Severity::Error,
            code: Some(code),
            phase: Phase::Check,
            line: Some(line),
            message: String::new(),
        }],
        value: None,
    }
}
