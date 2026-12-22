//! The parity gate's binary side, `parity::TrustedReifyCheck`, and the gate
//! over the real tree.
//!
//! Seeded-fire B8 runs over tempdir git repos with the REAL
//! `scripts/reify-bin-freshness.sh` (the trust rule's one home), each observer
//! built with `reify_bin: None` so an operator's ambient `REIFY_BIN` cannot
//! leak in: a binary that is not built, or is stale against HEAD, is an
//! UNPROVABLE reason and is never executed; a vouched one is still
//! UNPROVABLE until `reify check` has structured egress (#6800).

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use reify_spec_conformance::baseline::BaselineFile;
use reify_spec_conformance::fixture::Tier;
use reify_spec_conformance::layout::Layout;
use reify_spec_conformance::manifest::{self, Manifest};
use reify_spec_conformance::parity::{ParityKey, TrustedReifyCheck, compare};
use reify_spec_conformance::run::detail_of;
use reify_spec_conformance::verdict::Verdict;
use reify_test_support::check_faithful;
use support::phase_of;

/// The real repo root, from the run-time `CARGO_MANIFEST_DIR`, never baked
/// with a compile-time macro (adoption-ratchet row
/// `test-path-baked-at-compile-time`).
fn repo_root() -> PathBuf {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .filter(|v| !v.is_empty())
        .expect("CARGO_MANIFEST_DIR is set at run time by cargo test / nextest");
    PathBuf::from(dir).join("../..")
}

const FIXTURE: &str = "crates/reify-spec-conformance/fixtures/9.2/parity.ri";

fn git(root: &Path, args: &[&str]) -> String {
    let out = reify_git_env::command(root)
        .args([
            "-c",
            "user.name=parity-test",
            "-c",
            "user.email=parity-test@example.invalid",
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A tempdir git repo with one commit, and an observer over it built on the
/// real freshness script with no `REIFY_BIN`.
fn repo() -> (tempfile::TempDir, TrustedReifyCheck) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("README"), "mini\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "mini repo"]);
    let observer = TrustedReifyCheck {
        script: repo_root().join("scripts/reify-bin-freshness.sh"),
        repo_root: dir.path().to_path_buf(),
        reify_bin: None,
    };
    (dir, observer)
}

/// An executable stub `target/debug/reify` that, if ever run, writes the
/// returned marker path.
fn stub_binary(root: &Path) -> PathBuf {
    let marker = root.join("stub-was-run");
    let bin = root.join("target/debug/reify");
    std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
    std::fs::write(
        &bin,
        format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    marker
}

fn sidecar(root: &Path, sha: &str) {
    std::fs::write(root.join("target/.reify-bin-sha"), format!("{sha}\n")).unwrap();
}

fn empty() -> BaselineFile {
    BaselineFile::parse("").unwrap()
}

#[test]
fn an_unbuilt_binary_is_an_unprovable_reason() {
    let (_dir, observer) = repo();
    let reason = observer
        .resolve()
        .expect_err("no target/{release,debug}/reify is built");
    assert!(reason.contains("not built"), "{reason}");
    assert_eq!(
        compare(FIXTURE, &[], Err(reason.clone()), &empty()).verdict,
        Verdict::Unprovable(reason)
    );
}

#[test]
fn a_stale_binary_is_unprovable_and_never_run() {
    let (dir, observer) = repo();
    let marker = stub_binary(dir.path());
    sidecar(dir.path(), &"0".repeat(40));
    let reason = observer
        .resolve()
        .expect_err("a sidecar that is not HEAD vouches for nothing");
    for needle in [".reify-bin-sha", "HEAD"] {
        assert!(reason.contains(needle), "missing {needle}: {reason}");
    }
    assert!(
        !marker.exists(),
        "a stale binary must never be executed: its verdict would be about another tree"
    );
}

#[test]
fn a_vouched_binary_is_still_unprovable_until_structured_egress() {
    let (dir, observer) = repo();
    let marker = stub_binary(dir.path());
    sidecar(dir.path(), &git(dir.path(), &["rev-parse", "HEAD"]));
    let reason = observer
        .resolve()
        .expect("a sidecar recording HEAD vouches for the binary")
        .observe(FIXTURE)
        .expect_err("reify check has no structured diagnostic egress");
    assert!(reason.contains("#6800"), "{reason}");
    assert!(
        !marker.exists(),
        "nothing parseable would come back, so the binary is not run"
    );
    let verdict = compare(FIXTURE, &[], Err(reason), &empty()).verdict;
    assert!(
        matches!(verdict, Verdict::Unprovable(_)),
        "never PASS on an unobserved binary: {verdict:?}"
    );
}

/// The gate over the real tree: no fast-tier case may carry an unbaselined
/// parity divergence, every UNPROVABLE names its reason, and no parity row
/// whose fixture's binary side was observed may have stopped firing.
#[test]
fn the_real_fast_tier_has_no_unbaselined_parity_divergence() {
    let root = repo_root();
    let layout = Layout::for_repo(&root);
    let manifest = Manifest::load(&layout).expect("manifest.json loads");
    let fast = manifest::select(&manifest, Tier::Fast);
    assert!(!fast.is_empty(), "the manifest selects no fast-tier case");
    let text = std::fs::read_to_string(layout.baseline_path()).expect("baseline readable");
    let baseline = BaselineFile::parse(&text).expect("baseline parses");
    // One resolver run for the whole tier: trust does not depend on the fixture.
    let binary = TrustedReifyCheck::from_env(&root).resolve();
    let mut stale = Vec::new();
    for case in fast {
        let check = check_faithful::check_file(&root.join(&case.fixture));
        let library: Vec<ParityKey> = check
            .diagnostics
            .iter()
            .map(|d| ParityKey::new(phase_of(d.phase), &d.diagnostic))
            .collect();
        let outcome = compare(
            &case.fixture,
            &library,
            match &binary {
                Ok(trusted) => trusted.observe(&case.fixture),
                Err(reason) => Err(reason.clone()),
            },
            &baseline,
        );
        stale.extend(
            outcome
                .stale_rows(&case.fixture, &baseline)
                .into_iter()
                .map(|row| row.render()),
        );
        let verdict = outcome.verdict;
        assert!(
            !matches!(verdict, Verdict::Fail(_)),
            "{}: an unbaselined parity divergence: {}",
            case.fixture,
            detail_of(&case.fixture, &verdict)
        );
        if let Verdict::Unprovable(reason) = &verdict {
            assert!(
                !reason.is_empty(),
                "{}: an UNPROVABLE verdict carries its reason",
                case.fixture
            );
        }
    }
    assert!(
        stale.is_empty(),
        "parity rows whose fixture was observed and which no longer fire (delete them from \
         {}; `divergence-baseline-gen --write` does not judge parity rows):\n{}",
        layout.baseline_path().display(),
        stale.join("\n")
    );
}
