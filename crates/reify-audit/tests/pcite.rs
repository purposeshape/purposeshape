//! Integration tests for the PCITE capability-manifest cite detector
//! (`pcite::check`).
//!
//! - **Hermetic fixture trees** — a [`RepoFixture`] over a tempdir: its listing
//!   is the tracked set handed to `check()`, and `check()` reads real content
//!   from disk. Every verdict is pinned here, never against the real tree.
//! - **CLI** — the real binary over a staged fixture repo, proving the lane is
//!   reachable by `--pattern PCITE` and exit-neutral (report-only).
//! - **Real corpus** — a well-formedness smoke over `check()`; it does not pin
//!   the residual count, which is the lane's legitimate report. The cite
//!   grammar's floor guard over the tracked manifests lives in-file, beside
//!   the grammar (`src/pcite.rs`).

use reify_audit::test_support::RepoFixture;
use reify_audit::{
    AuditContext, EvidenceRef, Finding, GitMethod, GitOps, MockGitOps, MockJCodemunchOps, Pattern,
    RealGitOps, Severity,
};
use rusqlite::Connection;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    reify_test_support::workspace_root::workspace_root()
        .canonicalize()
        .expect("canonicalize repo root")
}

const MANIFEST: &str = "docs/prds/x.capability-manifest.md";
const OTHER_MANIFEST: &str = "docs/prds/v0_6/y.capability-manifest.md";
const SOURCE: &str = "crates/a/src/lib.rs";
const GHOST_CITE: &str = "| wired | grep: `ghost_symbol` at `crates/a/src/lib.rs:3` | PASS |\n";

fn manifest(rows: &str) -> String {
    format!("# Capability manifest\n\n{rows}")
}

fn category(f: &Finding) -> &'static str {
    f.kind().token()
}

fn name(f: &Finding) -> &str {
    let detail = f.detail();
    detail.split_whitespace().next().unwrap_or(detail)
}

fn names_in(findings: &[Finding], wanted: &str) -> Vec<String> {
    findings
        .iter()
        .filter(|f| category(f) == wanted)
        .map(|f| name(f).to_string())
        .collect()
}

/// The fixture most tests start from: a manifest whose one row cites
/// `ghost_symbol`, and a tracked source that does not contain it.
fn ghost_tree(root: &Path) -> RepoFixture<'_> {
    let mut fx = RepoFixture::new(root);
    fx.write(MANIFEST, &manifest(GHOST_CITE))
        .write(SOURCE, "pub fn other() {}\n");
    fx
}

#[test]
fn a_cite_no_tracked_source_contains_is_one_medium_fabricated_cite() {
    let dir = tempfile::tempdir().expect("tempdir");
    let findings = ghost_tree(dir.path()).run(reify_audit::pcite::check);
    assert_eq!(findings.len(), 1, "exactly one finding; got {findings:#?}");
    let f = &findings[0];
    assert_eq!(f.pattern(), Pattern::PManifestCite);
    assert_eq!(f.severity(), Severity::Medium, "PCITE is report-only");
    assert!(
        f.summary().starts_with("fabricated-cite: ghost_symbol — "),
        "summary carries the category prefix and the cited name: {}",
        f.summary()
    );
    assert!(
        f.summary().contains(&format!("{MANIFEST}:3")),
        "summary cites the manifest line: {}",
        f.summary()
    );
    assert_eq!(
        f.evidence(),
        vec![EvidenceRef::FileLine {
            path: MANIFEST.to_string(),
            line: 3,
            symbol: Some("ghost_symbol".to_string()),
        }],
        "the cited symbol and its line are structured evidence, not summary prose"
    );
    assert_eq!(f.subject_key(), MANIFEST);
}

/// The detector reads the listing it is handed and never enumerates the tree
/// itself: with the context's `git ls-files` failing, the handed listing's
/// fabricated cite is still reported.
#[test]
fn pcite_reads_the_enumeration_it_is_handed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut git = MockGitOps::new();
    git.fail(GitMethod::LsFiles);
    let fx = ghost_tree(dir.path()).with_git(git);

    let findings = fx.run(reify_audit::pcite::check);

    assert_eq!(
        names_in(&findings, "fabricated-cite"),
        vec!["ghost_symbol"],
        "{findings:#?}"
    );
    assert_eq!(
        fx.git().ls_files_calls(),
        0,
        "the detector must not enumerate the tree itself"
    );
}

#[test]
fn a_tracked_source_containing_the_symbol_vouches_for_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(MANIFEST, &manifest(GHOST_CITE))
        .write(SOURCE, "pub fn ghost_symbol() {}\n");
    let findings = fx.run(reify_audit::pcite::check);
    assert!(findings.is_empty(), "the cite resolves; got {findings:#?}");
}

#[test]
fn markdown_and_docs_never_vouch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = ghost_tree(dir.path());
    fx.write("docs/notes/n.md", "`ghost_symbol` is described here\n")
        .write("docs/notes/snippet.rs", "fn ghost_symbol() {}\n")
        .write("README.md", "ghost_symbol\n")
        .write("crates/a/DESIGN.md", "ghost_symbol\n");
    let findings = fx.run(reify_audit::pcite::check);
    assert_eq!(
        names_in(&findings, "fabricated-cite"),
        vec!["ghost_symbol"],
        "prose restating a cite is not evidence for it; got {findings:#?}"
    );
}

#[test]
fn only_tracked_manifests_are_scanned_and_only_tracked_sources_vouch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(MANIFEST, &manifest(GHOST_CITE))
        .write_untracked(SOURCE, "pub fn ghost_symbol() {}\n");
    let untracked_source = fx.run(reify_audit::pcite::check);
    assert_eq!(
        names_in(&untracked_source, "fabricated-cite"),
        vec!["ghost_symbol"],
        "an untracked source does not vouch"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write_untracked(MANIFEST, &manifest(GHOST_CITE))
        .write(SOURCE, "pub fn other() {}\n");
    let untracked_manifest = fx.run(reify_audit::pcite::check);
    assert!(
        untracked_manifest.is_empty(),
        "an untracked manifest is not scanned; got {untracked_manifest:#?}"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write("docs/prds/x.md", &manifest(GHOST_CITE))
        .write("docs/notes/z.capability-manifest.md", &manifest(GHOST_CITE))
        .write(SOURCE, "pub fn other() {}\n");
    let not_manifests = fx.run(reify_audit::pcite::check);
    assert!(
        not_manifests.is_empty(),
        "only docs/prds/**/*.capability-manifest.md is the corpus; got {not_manifests:#?}"
    );
}

#[test]
fn one_finding_per_manifest_and_name_at_its_first_line() {
    let rows = format!("{GHOST_CITE}| other | PASS |\n{GHOST_CITE}");
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(MANIFEST, &manifest(&rows))
        .write(OTHER_MANIFEST, &manifest(GHOST_CITE))
        .write(SOURCE, "pub fn other() {}\n");
    let findings = fx.run(reify_audit::pcite::check);
    assert_eq!(findings.len(), 2, "one per manifest; got {findings:#?}");
    let in_manifest: Vec<&Finding> = findings.iter().filter(|f| f.subject_key() == MANIFEST).collect();
    assert_eq!(in_manifest.len(), 1, "two cites, one manifest, one finding");
    assert!(
        in_manifest[0].summary().contains(&format!("{MANIFEST}:3"))
            && !in_manifest[0].summary().contains(&format!("{MANIFEST}:5")),
        "the finding cites the FIRST occurrence: {}",
        in_manifest[0].summary()
    );
    assert!(findings.iter().any(|f| f.subject_key() == OTHER_MANIFEST));
}

#[test]
fn a_reasoned_allow_marker_suppresses_and_a_reasonless_one_is_itself_reported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(
        MANIFEST,
        &manifest(
            "| wired | grep: `ghost_symbol` | PASS | <!-- pcite:allow — dark-factory symbol -->\n",
        ),
    )
    .write(SOURCE, "pub fn other() {}\n");
    let reasoned = fx.run(reify_audit::pcite::check);
    assert!(
        reasoned.is_empty(),
        "a reasoned marker exempts its line; got {reasoned:#?}"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(
        MANIFEST,
        &manifest("| wired | grep: `ghost_symbol` | PASS | <!-- pcite:allow -->\n"),
    )
    .write(SOURCE, "pub fn other() {}\n");
    let reasonless = fx.run(reify_audit::pcite::check);
    assert_eq!(
        names_in(&reasonless, "allow-missing-reason"),
        vec![format!("{MANIFEST}:3")],
        "a reasonless marker is one finding keyed by its line; got {reasonless:#?}"
    );
    let marker = reasonless
        .iter()
        .find(|f| category(f) == "allow-missing-reason")
        .expect("the marker finding");
    assert_eq!(
        marker.evidence(),
        vec![EvidenceRef::FileLine {
            path: MANIFEST.to_string(),
            line: 3,
            symbol: None,
        }],
        "a marker finding is about its line, not a symbol"
    );
    assert_eq!(
        names_in(&reasonless, "fabricated-cite"),
        vec!["ghost_symbol"],
        "a reasonless marker confers no exemption"
    );
    assert!(
        reasonless
            .iter()
            .all(|f| f.severity() == Severity::Medium && f.pattern() == Pattern::PManifestCite),
        "every PCITE finding is Medium: {reasonless:#?}"
    );
}

#[test]
fn findings_are_sorted_by_category_name_path_and_deterministic() {
    let rows = "| a | grep: `zeta_ghost` | PASS |\n\
                | b | grep: `alpha_ghost` | PASS | <!-- pcite:allow -->\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(MANIFEST, &manifest(rows))
        .write(OTHER_MANIFEST, &manifest(rows))
        .write(SOURCE, "pub fn other() {}\n");

    let first = fx.run(reify_audit::pcite::check);
    let second = fx.run(reify_audit::pcite::check);
    assert_eq!(first, second, "two runs over one tree must agree");

    let keys: Vec<(String, String, String)> = first
        .iter()
        .map(|f| {
            (
                category(f).to_string(),
                name(f).to_string(),
                f.subject_key().to_string(),
            )
        })
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(
        keys, sorted,
        "findings are ordered by (category, name, path)"
    );
    assert_eq!(
        keys.len(),
        6,
        "two manifests x (two fabricated cites + one reasonless marker); got {keys:#?}"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// CLI — reachable by `--pattern PCITE`, and exit-neutral
// ─────────────────────────────────────────────────────────────────────────────

fn git_in(root: &Path, args: &[&str]) {
    let out = reify_git_env::command(root)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("git {args:?} failed to spawn: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn pattern_pcite_reports_a_fabricated_cite_and_exits_zero() {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("pcite: skipping the CLI test — git not available");
        return;
    }
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    git_in(repo.path(), &["init", "-q"]);
    ghost_tree(repo.path()); // the files on disk; `git add -A` is what tracks them
    git_in(repo.path(), &["add", "-A"]);

    let tasks_file = aux.path().join("tasks.json");
    std::fs::write(&tasks_file, "[]").expect("write tasks.json");
    let runs_db = aux.path().join("runs.db");
    Connection::open(&runs_db)
        .expect("open runs.db")
        .execute_batch("CREATE TABLE events (task_id TEXT, event_type TEXT);")
        .expect("create events table");

    let mut cmd = Command::new(reify_test_support::test_package::bin_exe("reify-audit"));
    cmd.args(["--pattern", "PCITE", "--no-jcodemunch", "--project-root"])
        .arg(repo.path())
        .arg("--tasks-file")
        .arg(&tasks_file)
        .arg("--runs-db")
        .arg(&runs_db);
    reify_git_env::sanitize(&mut cmd);
    let out = cmd.output().expect("invoke reify-audit --pattern PCITE");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(
        out.status.code(),
        Some(0),
        "PCITE is Medium-only, so it never moves the exit code; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("\"PManifestCite\""),
        "the dispatch arm must route to the PCITE lane; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("fabricated-cite: ghost_symbol"),
        "the seeded fabrication must be reported; stderr:\n{stderr}"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Real corpus
// ─────────────────────────────────────────────────────────────────────────────

/// `check()` over the real tree: every finding is well-formed and the output
/// is deterministic. No count is pinned.
///
/// Determinism is proved from ONE run: the `(category, name, path)` keys are
/// strictly increasing, so the order is total and cannot depend on hash
/// iteration. Two-run equality is pinned hermetically by
/// `findings_are_sorted_by_category_name_path_and_deterministic`; a second
/// real-tree run would double the most expensive test in this binary.
#[test]
fn real_repo_pcite_smoke() {
    let root = repo_root();
    let git = RealGitOps::new(root.clone());
    let jc = MockJCodemunchOps::new();
    let tracked = git
        .ls_files()
        .unwrap_or_else(|e| panic!("{e} — not a git work-tree; fail rather than pass vacuously"));
    let ctx = AuditContext::new(root, &git, &jc);
    let findings = reify_audit::pcite::check(&ctx, &tracked);
    let keys: Vec<(&str, &str, &str)> = findings
        .iter()
        .map(|f| (category(f), name(f), f.subject_key()))
        .collect();
    assert!(
        keys.windows(2).all(|pair| pair[0] < pair[1]),
        "findings must be strictly ordered by (category, name, path): {keys:#?}"
    );

    let known: BTreeSet<&str> = ["fabricated-cite", "allow-missing-reason"].into();
    for f in &findings {
        assert_eq!(f.pattern(), Pattern::PManifestCite, "{f:#?}");
        assert_eq!(f.severity(), Severity::Medium, "{f:#?}");
        assert!(known.contains(category(f)), "unknown category: {f:#?}");
        let [EvidenceRef::FileLine { path, line, symbol }] = f.evidence() else {
            panic!("exactly one FileLine evidence expected: {f:#?}");
        };
        assert!(
            path.starts_with("docs/prds/")
                && path.ends_with(".capability-manifest.md")
                && *line >= 1,
            "evidence must be a manifest line: {f:#?}"
        );
        let handle = symbol.clone().unwrap_or_else(|| format!("{path}:{line}"));
        assert_eq!(
            name(f),
            handle,
            "the summary names the handle the evidence carries: {f:#?}"
        );
        assert_eq!(
            symbol.is_some(),
            category(f) == "fabricated-cite",
            "only a fabricated cite names a symbol: {f:#?}"
        );
    }
}
