//! Integration tests for the PLINECITE hard line-cite detector
//! (`plinecite::check`).
//!
//! - **Hermetic fixture trees** — a `RepoFixture` over a tempdir: its listing
//!   is the tracked set handed to `check()`, and `check()` reads real content
//!   from disk. Every verdict is pinned here, never against the real
//!   tree.
//! - **CLI** — the real binary over a staged fixture repo, proving the lane is
//!   reachable by `--pattern PLINECITE` and that its High count moves the
//!   exit code (new debt reds; the merge gate is
//!   `tests/infra/test_reify_audit_plinecite.sh`).
//! - **Real tree** — a well-formedness smoke over `check()`. No count is
//!   pinned: the residual is debt meant to shrink, so a count is a time bomb
//!   on every crate's comments.

use reify_audit::plinecite_baseline::{BASELINE_HEADER, CiteRow, parse_baseline, render_baseline};
use reify_audit::ratchet_ledger::Ledger;
use reify_audit::test_support::RepoFixture;
use reify_audit::{
    AuditContext, EvidenceRef, Finding, GitMethod, GitOps, MockGitOps, MockJCodemunchOps, Pattern,
    RealGitOps, Severity, TrackedFiles,
};
use rusqlite::Connection;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

// Only its remedy extractor is used here; `run_cargo_run` serves
// plinecite_baseline.rs, which runs the quoted remedy verbatim.
#[path = "common/remedy_command.rs"]
#[allow(dead_code)]
mod remedy_command;

fn repo_root() -> PathBuf {
    reify_test_support::workspace_root::workspace_root()
        .canonicalize()
        .expect("canonicalize repo root")
}

/// The committed ledger's path: the handle of every finding about the tree
/// as a whole rather than about one citing line.
const LEDGER: &str = "crates/reify-audit/plinecite-baseline.txt";

const STDLIB: &str = "crates/reify-compiler/stdlib/a.ri";
const OTHER_STDLIB: &str = "crates/reify-compiler/stdlib/b.ri";
const NESTED_STDLIB: &str = "crates/reify-compiler/stdlib/sub/x.ri";

const CITING: &str = "structure S {}\n// header\n// see cache.rs:617-621 for the rule\n";

fn category(f: &Finding) -> &'static str {
    f.kind().token()
}

/// The one-directional gate's severity per kind: new debt (`line-cite`) and
/// a tree never read (`scope-empty`) are High; burn-down (`stale-baseline-
/// entry`) and a reasonless marker (`allow-missing-reason`) are Medium.
fn expected_severity(category: &str) -> Severity {
    match category {
        "line-cite" | "scope-empty" => Severity::High,
        "stale-baseline-entry" | "allow-missing-reason" => Severity::Medium,
        other => panic!("unknown PLINECITE category {other:?}"),
    }
}

/// The handle before the ` — ` that opens the rest of the detail. An
/// esc-anchored cite holds a space, so the first whitespace token is not it.
fn name(f: &Finding) -> &str {
    let detail = f.detail();
    detail.split_once(" — ").map(|(n, _)| n).unwrap_or(detail)
}

fn names_in(findings: &[Finding], wanted: &str) -> Vec<String> {
    findings
        .iter()
        .filter(|f| category(f) == wanted)
        .map(|f| name(f).to_string())
        .collect()
}

fn file_line(path: &str, line: usize, symbol: Option<&str>) -> EvidenceRef {
    EvidenceRef::FileLine {
        path: path.to_string(),
        line,
        symbol: symbol.map(str::to_string),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// v1 — the stdlib pilot
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn a_comment_cite_in_a_tracked_stdlib_file_is_one_high_line_cite() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, CITING);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(findings.len(), 1, "exactly one finding; got {findings:#?}");
    let f = &findings[0];
    assert_eq!(f.pattern(), Pattern::PLineCite);
    assert_eq!(f.severity(), Severity::High, "new line-cite debt reds");
    assert_eq!(f.subject_key(), STDLIB);
    assert!(
        f.summary().starts_with("line-cite: cache.rs:617 — "),
        "summary carries the category prefix and the cite: {}",
        f.summary()
    );
    assert!(
        f.summary().contains(&format!("{STDLIB}:3")),
        "summary names the citing line: {}",
        f.summary()
    );
    assert_eq!(
        f.evidence(),
        vec![file_line(STDLIB, 3, Some("cache.rs:617"))],
        "the cite is the structured handle, not summary prose"
    );
}

#[test]
fn a_nested_stdlib_file_is_in_scope() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(NESTED_STDLIB, CITING);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(names_in(&findings, "line-cite"), vec!["cache.rs:617"]);
    assert_eq!(findings[0].subject_key(), NESTED_STDLIB);
}

#[test]
fn a_repeated_cite_is_one_finding_at_its_first_line() {
    let content = "// see a.rs:1\n// again a.rs:1\n// and b.rs:2\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, content)
        .write(OTHER_STDLIB, "// see a.rs:1\n");
    let findings = fx.run(reify_audit::plinecite::check);
    let evidence: Vec<&EvidenceRef> = findings.iter().flat_map(|f| f.evidence()).collect();
    assert_eq!(
        evidence,
        vec![
            &file_line(STDLIB, 1, Some("a.rs:1")),
            &file_line(OTHER_STDLIB, 1, Some("a.rs:1")),
            &file_line(STDLIB, 3, Some("b.rs:2")),
        ],
        "one finding per (file, cite), at its first line; got {findings:#?}"
    );
}

#[test]
fn a_reasoned_allow_marker_exempts_its_line() {
    let content = "// see a.rs:1 plinecite:allow — dated evidence\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, content);
    let findings = fx.run(reify_audit::plinecite::check);
    assert!(findings.is_empty(), "got {findings:#?}");
}

#[test]
fn a_reasonless_allow_marker_is_reported_and_exempts_nothing() {
    let content = "// first line\n// see a.rs:2 plinecite:allow\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, content);
    let findings = fx.run(reify_audit::plinecite::check);
    let missing: Vec<&Finding> = findings
        .iter()
        .filter(|f| category(f) == "allow-missing-reason")
        .collect();
    assert_eq!(missing.len(), 1, "got {findings:#?}");
    assert_eq!(name(missing[0]), format!("{STDLIB}:2"));
    assert_eq!(missing[0].evidence(), vec![file_line(STDLIB, 2, None)]);
    assert_eq!(
        names_in(&findings, "line-cite"),
        vec!["a.rs:2"],
        "a reasonless marker does not exempt the cite on its line"
    );
}

#[test]
fn an_empty_scope_is_one_scope_empty_finding_never_a_clean_run() {
    for tracked in [vec!["docs/notes/n.md"], vec!["README.md"]] {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut fx = RepoFixture::new(dir.path());
        fx.write_untracked("docs/notes/n.md", CITING);
        for path in &tracked {
            fx.track_only(path);
        }
        let findings = fx.run(reify_audit::plinecite::check);
        assert_eq!(findings.len(), 1, "tracked {tracked:?}; got {findings:#?}");
        let f = &findings[0];
        assert_eq!(category(f), "scope-empty", "{f:#?}");
        assert_eq!(f.pattern(), Pattern::PLineCite);
        assert_eq!(
            f.severity(),
            Severity::High,
            "a tree the gate never read must not pass it"
        );
        assert_eq!(f.subject_key(), LEDGER);
        assert_eq!(
            f.evidence(),
            vec![EvidenceRef::File {
                path: LEDGER.to_string()
            }]
        );
    }
}

#[test]
fn findings_are_sorted_by_category_name_path_and_deterministic() {
    let content = "// see z.rs:9\n// see a.rs:1 plinecite:allow\n// see m.ri:5\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, content).write(OTHER_STDLIB, content);
    let first = fx.run(reify_audit::plinecite::check);
    let second = fx.run(reify_audit::plinecite::check);
    assert_eq!(first, second, "two runs over one tree agree");

    let keys: Vec<(&str, &str, &str)> = first
        .iter()
        .map(|f| (category(f), name(f), f.subject_key()))
        .collect();
    assert!(
        keys.windows(2).all(|pair| pair[0] < pair[1]),
        "findings are strictly ordered by (category, name, path): {keys:#?}"
    );
    assert_eq!(
        keys.len(),
        8,
        "two files x (three cites + one reasonless marker); got {keys:#?}"
    );
    for f in &first {
        assert_eq!(f.severity(), expected_severity(category(f)), "{f:#?}");
    }
    assert_eq!(
        first
            .iter()
            .filter(|f| f.severity() == Severity::High)
            .count(),
        6,
        "the six line cites are High, the two reasonless markers Medium"
    );
}

/// B17: a cite crosses languages in either direction, and each is new debt.
#[test]
fn b17_a_sh_cite_of_rs_and_an_rs_cite_of_sh_are_two_high_line_cites() {
    let sh = "scripts/x.sh";
    let rs = "crates/demo/src/lib.rs";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(sh, "# see foo.rs:12\n")
        .write(rs, "// see foo.sh:3\n");
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(findings.len(), 2, "got {findings:#?}");
    let mut seen: Vec<(&str, &str)> = findings
        .iter()
        .map(|f| {
            assert_eq!(category(f), "line-cite", "{f:#?}");
            assert_eq!(f.severity(), Severity::High, "{f:#?}");
            (name(f), f.subject_key())
        })
        .collect();
    seen.sort();
    assert_eq!(seen, vec![("foo.rs:12", sh), ("foo.sh:3", rs)]);
}

/// B17: burning a ledgered cite down leaves a stale row, which never reds.
#[test]
fn a_deleted_ledgered_cite_is_one_medium_stale_row_and_nothing_high() {
    let deleted = ledger_row(STDLIB, "gone.rs:1");
    let rows = ledger(&[&ledger_row(STDLIB, "cache.rs:617"), &deleted]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, CITING).write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(findings.len(), 1, "got {findings:#?}");
    assert_eq!(category(&findings[0]), "stale-baseline-entry");
    assert_eq!(name(&findings[0]), deleted);
    assert_eq!(findings[0].severity(), Severity::Medium);
}

/// A moved file's cites are new debt under its new path; the High's detail
/// names the generator's `--rename` remedy with the citing path filled in.
/// That the quoted command really carries the rows is
/// plinecite_baseline.rs's verbatim-run test; this one pins only the token.
#[test]
fn a_line_cite_names_the_rename_remedy() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, CITING);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(findings.len(), 1, "got {findings:#?}");
    let detail = findings[0].detail();
    let command = remedy_command::quoted_cargo_run(detail);
    assert!(
        command.contains(&format!("--rename <old-path>={STDLIB}")),
        "the first quoted cargo command is the rename remedy: {detail}"
    );
    assert!(
        detail.contains("`plinecite:allow — <reason>`"),
        "the allow remedy stays in the detail: {detail}"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// D16 scope — every tracked code tree, each file read in its own comment syntax
// ─────────────────────────────────────────────────────────────────────────────

/// One cite on a `#` comment line: what a shell, Python or extension-less
/// hook file carries.
const HASH_CITING: &str = "x=1\n# header\n# see cache.rs:617-621 for the rule\n";

/// A cite on a comment line under EITHER syntax: each line is code under
/// the other one, so an out-of-scope file holding this would be reported
/// whichever syntax it were (wrongly) read in.
const BOTH_CITING: &str = "// see cache.rs:617-621\n# see cache.rs:617-621\n";

/// Each arm of the scope boundary, and the comment syntax its file is read
/// in: `//` for Rust, Reify and TypeScript, `#` for shell, Python and the
/// extension-less hooks.
#[test]
fn every_d16_tree_is_in_scope() {
    let slash = [
        "crates/reify-eval/src/a.rs",
        "crates/reify-eval/src/deep/b.rs",
        "crates/reify-eval/tests/t.rs",
        "crates/reify-eval/tests/harness_x/u.rs",
        "crates/reify-eval/benches/e.rs",
        "crates/reify-eval/build.rs",
        "crates/reify-compiler/stdlib/a.ri",
        "crates/reify-eval/src/g.ri",
        "crates/reify-cli/tests/fixtures/f.ri",
        "gui/src/a.ts",
        "gui/src/c/b.tsx",
        "gui/src-tauri/src/m.rs",
    ];
    let hash = [
        "scripts/a.sh",
        "scripts/sub/b.py",
        "tests/infra/test_x.sh",
        "tests/infra/lib/y.py",
        "hooks/pre-commit",
        "hooks/main-gate-lib.sh",
    ];
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    for path in slash {
        fx.write(path, CITING);
    }
    for path in hash {
        fx.write(path, HASH_CITING);
    }
    let tracked: Vec<&str> = slash.iter().chain(hash.iter()).copied().collect();

    let findings = fx.run(reify_audit::plinecite::check);
    assert!(
        findings
            .iter()
            .all(|f| category(f) == "line-cite" && name(f) == "cache.rs:617"),
        "only the seeded cite is reported; got {findings:#?}"
    );
    let cited: Vec<&str> = findings.iter().map(|f| f.subject_key()).collect();
    let cited_set: BTreeSet<&str> = cited.iter().copied().collect();
    assert_eq!(
        cited_set,
        tracked.iter().copied().collect(),
        "each in-scope file yields its comment cite; got {findings:#?}"
    );
    assert_eq!(
        cited.len(),
        tracked.len(),
        "exactly one line-cite per file; got {findings:#?}"
    );
}

#[test]
fn trees_outside_d16_stay_out() {
    // The path list lives in a fixture, not inline: its `examples/` entries
    // would otherwise read as an examples/*.ri corpus reader to
    // test_affected_crates_lib.sh's CORPUS-READERS-DECLARED grep (precedent: the
    // pprdstatus data-carrying-enums fixture).
    let out_of_scope: Vec<&str> =
        include_str!("fixtures/plinecite/out-of-scope-paths.txt")
            .lines()
            .filter(|l| !l.is_empty())
            .collect();
    assert_eq!(out_of_scope.len(), 15, "fixture path list read whole");
    let untracked = "scripts/untracked.sh";
    let clean = "scripts/clean.sh";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    for path in &out_of_scope {
        fx.write(path, BOTH_CITING);
    }
    fx.write_untracked(untracked, BOTH_CITING)
        .write(clean, "# no line cite here\n");

    let findings = fx.run(reify_audit::plinecite::check);
    assert!(
        findings.is_empty(),
        "the self crate, docs, fixtures outside crates/, examples, gui build \
         and sandbox files, nested hooks, off-language files and an untracked \
         file are never scanned; got {findings:#?}"
    );
}

/// A comment line is one whose code, under the file's own syntax, is blank:
/// the other language's leader is code, and so is a leader inside a string.
#[test]
fn a_comment_line_is_read_in_its_files_own_syntax() {
    let rs = "crates/demo/src/lib.rs";
    let rs_content = "# see a.rs:1\n\
                      let s = \"// see a.rs:2\";\n\
                      /// see a.rs:3\n\
                      /* see a.rs:4 */\n";
    let sh = "scripts/run.sh";
    let sh_content = "echo \"// see b.rs:5\"\n\
                      x=\"# see b.rs:6\"\n\
                      # see b.rs:7\n   \
                      # see b.rs:8\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(rs, rs_content).write(sh, sh_content);
    let findings = fx.run(reify_audit::plinecite::check);
    let mut cites: Vec<(String, String)> = findings
        .iter()
        .map(|f| (f.subject_key().to_string(), name(f).to_string()))
        .collect();
    cites.sort();
    let expected: Vec<(String, String)> = [
        (rs, "a.rs:3"),
        (rs, "a.rs:4"),
        (sh, "b.rs:7"),
        (sh, "b.rs:8"),
    ]
    .iter()
    .map(|(p, c)| (p.to_string(), c.to_string()))
    .collect();
    assert_eq!(cites, expected, "got {findings:#?}");
    assert!(
        findings.iter().all(|f| category(f) == "line-cite"),
        "{findings:#?}"
    );
}

/// Only whole comment lines are in grammar: a comment trailing code, and
/// text inside a string literal, are never read.
#[test]
fn trailing_comments_and_string_literals_stay_out_of_grammar() {
    let files = [
        ("scripts/c.sh", "x=1  # see c.sh:1\n"),
        ("crates/demo/src/c.rs", "let x = 1; // see c.rs:2\n"),
        (
            STDLIB,
            "param p = 1 // cache.rs:12\nassert(ok, \"see cache.rs:13\")\n",
        ),
        (
            "tests/infra/c.py",
            "x = 1  # see c.py:3\nNOTE = \"see c.py:4\"\n",
        ),
    ];
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    for (path, content) in files {
        fx.write(path, content);
    }
    let findings = fx.run(reify_audit::plinecite::check);
    assert!(
        findings.is_empty(),
        "only comment lines are in grammar; got {findings:#?}"
    );
}

/// A block comment opened on an earlier line carries onto the next: a JSDoc
/// interior ` * …` line has blank code and comment text, so its cite is one
/// line-cite, while the opening and closing lines carry none.
#[test]
fn a_cite_inside_a_multi_line_block_comment_is_one_line_cite() {
    for path in ["gui/src/a.ts", "crates/demo/src/a.rs"] {
        let content = "/**\n * see a.rs:5\n */\nconst x = 1;\n";
        let dir = tempfile::tempdir().expect("tempdir");
        let mut fx = RepoFixture::new(dir.path());
        fx.write(path, content);
        let findings = fx.run(reify_audit::plinecite::check);
        assert_eq!(findings.len(), 1, "{path}: got {findings:#?}");
        assert_eq!(category(&findings[0]), "line-cite", "{path}");
        assert_eq!(name(&findings[0]), "a.rs:5", "{path}");
        assert_eq!(
            findings[0].evidence(),
            vec![file_line(path, 2, Some("a.rs:5"))],
            "{path}: the cite sits on the block's interior line"
        );
    }
}

/// `CodeView` carries no string state across lines, so an interior line of a
/// multi-line string literal or heredoc that opens with a comment leader is a
/// comment line, and its cite is in grammar (decision record §4). A
/// single-line literal stays out: its line carries code.
#[test]
fn a_comment_leading_line_inside_a_multi_line_literal_is_read() {
    let rs = "crates/demo/tests/fixture.rs";
    let rs_content = "const SRC: &str = r#\"\n// see a.rs:1\n\"#;\n\
                      const T: &str = \"\n// see a.rs:2\n\";\n";
    let sh = "scripts/gen.sh";
    let sh_content = "cat <<'EOF'\n# see b.sh:3\nEOF\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(rs, rs_content).write(sh, sh_content);
    let findings = fx.run(reify_audit::plinecite::check);
    let mut cites: Vec<(String, String)> = findings
        .iter()
        .map(|f| (f.subject_key().to_string(), name(f).to_string()))
        .collect();
    cites.sort();
    let expected: Vec<(String, String)> = [(rs, "a.rs:1"), (rs, "a.rs:2"), (sh, "b.sh:3")]
        .iter()
        .map(|(p, c)| (p.to_string(), c.to_string()))
        .collect();
    assert_eq!(cites, expected, "got {findings:#?}");
    assert!(
        findings
            .iter()
            .all(|f| category(f) == "line-cite" && f.severity() == Severity::High),
        "{findings:#?}"
    );
}

/// An allow marker is read from comment text too: inside a string literal it
/// is fixture data, so it neither exempts a cite nor is a reasonless marker.
#[test]
fn an_allow_marker_inside_a_string_literal_is_neither_an_exemption_nor_a_finding() {
    let py = "tests/infra/test_fixture.py";
    let sh = "scripts/allowed.sh";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(py, "FIXTURE = \"// see a.rs:1 plinecite:allow\"\n")
        .write(sh, "# see b.rs:2 plinecite:allow — dated evidence\n");
    let findings = fx.run(reify_audit::plinecite::check);
    assert!(
        findings.is_empty(),
        "the string-literal marker is not a finding and the reasoned #-comment \
         marker exempts its cite; got {findings:#?}"
    );
}

#[test]
fn a_tree_whose_only_source_is_the_excluded_crate_is_scope_empty() {
    let audit_src = "crates/reify-audit/src/c.rs";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(audit_src, CITING);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(
        findings.iter().map(category).collect::<Vec<_>>(),
        vec!["scope-empty"],
        "the self-crate exclusion removes files from scope, not just findings; \
         got {findings:#?}"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Ledger settlement — check() reports only what the committed ledger lacks
// ─────────────────────────────────────────────────────────────────────────────

/// A ledger file holding `rows`, each `<path> :: <cite>`.
fn ledger(rows: &[&str]) -> String {
    let mut out = String::from("# PLINECITE baseline (fixture)\n#\n");
    for row in rows {
        out.push_str(&format!("{row}\n"));
    }
    out
}

fn ledger_row(path: &str, cite: &str) -> String {
    format!("{path} :: {cite}")
}

#[test]
fn a_ledgered_cite_is_absorbed() {
    let rows = ledger(&[&ledger_row(STDLIB, "cache.rs:617")]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, CITING).write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert!(findings.is_empty(), "got {findings:#?}");
}

#[test]
fn a_cite_the_ledger_lacks_is_new_debt() {
    let rows = ledger(&[&ledger_row(OTHER_STDLIB, "a.rs:1")]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, CITING)
        .write(OTHER_STDLIB, "// see a.rs:1\n")
        .write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(names_in(&findings, "line-cite"), vec!["cache.rs:617"]);
    assert_eq!(findings.len(), 1, "got {findings:#?}");
    assert_eq!(findings[0].subject_key(), STDLIB);
}

#[test]
fn a_row_matching_no_live_cite_is_one_medium_stale_baseline_entry() {
    let stale = ledger_row(STDLIB, "gone.rs:1");
    let rows = ledger(&[&ledger_row(STDLIB, "cache.rs:617"), &stale]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, CITING).write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(findings.len(), 1, "got {findings:#?}");
    let f = &findings[0];
    assert_eq!(category(f), "stale-baseline-entry");
    assert_eq!(name(f), stale, "named by the row text to delete");
    assert_eq!(f.pattern(), Pattern::PLineCite);
    assert_eq!(f.severity(), Severity::Medium);
    assert_eq!(f.subject_key(), LEDGER);
    assert_eq!(
        f.evidence(),
        vec![EvidenceRef::File {
            path: LEDGER.to_string()
        }]
    );
    assert!(
        f.summary().contains("plinecite-baseline-gen"),
        "the summary names the regeneration remedy: {}",
        f.summary()
    );
}

#[test]
fn an_untracked_ledger_is_inert() {
    let rows = ledger(&[&ledger_row(STDLIB, "gone.rs:1")]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, CITING).write_untracked(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(
        findings.iter().map(category).collect::<Vec<_>>(),
        vec!["line-cite"],
        "the cite is reported and the untracked row is never read; got {findings:#?}"
    );
}

#[test]
fn a_ledgered_cite_stays_absorbed_when_its_comment_moves() {
    let rows = ledger(&[&ledger_row(STDLIB, "cache.rs:617")]);
    let moved = "structure S {}\n\n\n\n\nstructure T {}\n// see cache.rs:617-621 for the rule\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, moved).write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert!(
        findings.is_empty(),
        "the citing line's own number is not part of the row; got {findings:#?}"
    );
}

#[test]
fn re_numbering_a_ledgered_cite_is_new_debt_plus_a_stale_row() {
    let rows = ledger(&[&ledger_row(STDLIB, "cache.rs:348")]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, "// see cache.rs:352\n")
        .write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(names_in(&findings, "line-cite"), vec!["cache.rs:352"]);
    assert_eq!(
        names_in(&findings, "stale-baseline-entry"),
        vec![ledger_row(STDLIB, "cache.rs:348")],
        "re-pointing a number is not the fix; got {findings:#?}"
    );
    assert_eq!(findings.len(), 2, "got {findings:#?}");
}

#[test]
fn allowing_a_ledgered_cite_makes_its_row_stale() {
    let rows = ledger(&[&ledger_row(STDLIB, "cache.rs:617")]);
    let allowed = "// see cache.rs:617 plinecite:allow — dated evidence\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(STDLIB, allowed).write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(
        names_in(&findings, "stale-baseline-entry"),
        vec![ledger_row(STDLIB, "cache.rs:617")],
        "an allowed cite is not debt; got {findings:#?}"
    );
    assert_eq!(findings.len(), 1, "got {findings:#?}");
}

#[test]
fn baseline_ledger_is_the_same_derivation_check_reports() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(
        STDLIB,
        "// see z.rs:9\n// see a.rs:1 plinecite:allow\n// x.ri:5\n",
    )
    .write(OTHER_STDLIB, CITING);

    let reported: BTreeSet<CiteRow> = fx
        .run(reify_audit::plinecite::check)
        .iter()
        .filter(|f| category(f) == "line-cite")
        .map(|f| CiteRow {
            path: f.subject_key().to_string(),
            cite: name(f).to_string(),
        })
        .collect();
    let ledger: Ledger<CiteRow> = fx
        .run(reify_audit::plinecite::baseline_ledger)
        .unwrap_or_else(|e| panic!("the fixture tree has an in-scope file: {e}"));
    assert_eq!(
        ledger.live, reported,
        "live debt is EXACTLY what check() reports against an empty ledger"
    );
    assert!(ledger.committed.is_empty(), "no ledger is tracked");
    assert_eq!(reported.len(), 4, "{reported:#?}");
}

/// The dispatcher enumerates once and hands the listing over: PLINECITE must
/// scan THAT listing, never re-ask `ctx.git()`. The context's git fails
/// `ls_files` outright, so a detector that re-enumerated would lose the cite.
#[test]
fn plinecite_reads_the_enumeration_it_is_handed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut git = MockGitOps::new();
    git.fail(GitMethod::LsFiles);
    let mut fx = RepoFixture::new(dir.path()).with_git(git);
    fx.write(STDLIB, CITING);

    let findings = fx.run(reify_audit::plinecite::check);

    assert_eq!(
        findings.iter().map(category).collect::<Vec<_>>(),
        vec!["line-cite"],
        "the handed listing's cite must be reported; got {findings:#?}"
    );
    assert_eq!(findings[0].subject_key(), STDLIB);
    assert_eq!(
        fx.git().ls_files_calls(),
        0,
        "the detector must not enumerate the tree itself"
    );
}

#[test]
fn baseline_ledger_refuses_a_tree_with_nothing_in_scope() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write("docs/notes/n.md", CITING);
    assert!(
        fx.run(reify_audit::plinecite::baseline_ledger).is_err(),
        "an empty scope must never derive a ledger that would wipe the committed one"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Spelled lead-ins — `entity.rs ~2145`, `entity.rs (~2145`, `lib.rs line 444`
// ─────────────────────────────────────────────────────────────────────────────

const COMPILER_SRC: &str = "crates/reify-compiler/src/connect.rs";

#[test]
fn a_spelled_line_cite_is_reported_verbatim() {
    let content = "fn f() {}\n// guard at entity.rs (~2145) and (lib.rs line 444)\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(COMPILER_SRC, content);
    let findings = fx.run(reify_audit::plinecite::check);
    let cites = ["entity.rs (~2145", "lib.rs line 444"];
    assert_eq!(names_in(&findings, "line-cite"), cites, "got {findings:#?}");
    assert_eq!(findings.len(), cites.len(), "got {findings:#?}");
    for (f, cite) in findings.iter().zip(cites) {
        assert_eq!(f.subject_key(), COMPILER_SRC);
        assert_eq!(f.evidence(), vec![file_line(COMPILER_SRC, 2, Some(cite))]);
    }
}

#[test]
fn a_spelled_cite_is_absorbed_by_its_verbatim_row() {
    let rows = ledger(&[&ledger_row(COMPILER_SRC, "entity.rs (~2145")]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(COMPILER_SRC, "// guard at entity.rs (~2145)\n")
        .write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert!(
        findings.is_empty(),
        "a row holding a space and a paren round-trips; got {findings:#?}"
    );
}

#[test]
fn re_spelling_a_ledgered_cite_is_new_debt_plus_a_stale_row() {
    let rows = ledger(&[&ledger_row(COMPILER_SRC, "entity.rs ~2145")]);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut fx = RepoFixture::new(dir.path());
    fx.write(COMPILER_SRC, "// see entity.rs:2145\n")
        .write(LEDGER, &rows);
    let findings = fx.run(reify_audit::plinecite::check);
    assert_eq!(names_in(&findings, "line-cite"), vec!["entity.rs:2145"]);
    assert_eq!(
        names_in(&findings, "stale-baseline-entry"),
        vec![ledger_row(COMPILER_SRC, "entity.rs ~2145")],
        "re-spelling a number is not the fix; got {findings:#?}"
    );
    assert_eq!(findings.len(), 2, "got {findings:#?}");
}

// ─────────────────────────────────────────────────────────────────────────────
// CLI — reachable by `--pattern PLINECITE`; its High count is the exit code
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
fn pattern_plinecite_reports_a_line_cite_and_exits_with_its_high_count() {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("plinecite: skipping the CLI test — git not available");
        return;
    }
    let repo = tempfile::tempdir().expect("repo tempdir");
    let aux = tempfile::tempdir().expect("aux tempdir");
    git_in(repo.path(), &["init", "-q"]);
    // The file on disk; `git add -A` is what tracks it.
    RepoFixture::new(repo.path()).write(STDLIB, CITING);
    git_in(repo.path(), &["add", "-A"]);

    let tasks_file = aux.path().join("tasks.json");
    std::fs::write(&tasks_file, "[]").expect("write tasks.json");
    let runs_db = aux.path().join("runs.db");
    Connection::open(&runs_db)
        .expect("open runs.db")
        .execute_batch("CREATE TABLE events (task_id TEXT, event_type TEXT);")
        .expect("create events table");

    let mut cmd = Command::new(reify_test_support::test_package::bin_exe("reify-audit"));
    cmd.args([
        "--pattern",
        "PLINECITE",
        "--no-jcodemunch",
        "--project-root",
    ])
    .arg(repo.path())
    .arg("--tasks-file")
    .arg(&tasks_file)
    .arg("--runs-db")
    .arg(&runs_db);
    reify_git_env::sanitize(&mut cmd);
    let out = cmd
        .output()
        .expect("invoke reify-audit --pattern PLINECITE");
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(
        out.status.code(),
        Some(1),
        "the one seeded cite is one High, and the exit code is the High count; \
         stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("\"PLineCite\""),
        "the dispatch arm must route to the PLINECITE lane; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("line-cite: cache.rs:617"),
        "the seeded cite must be reported; stderr:\n{stderr}"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Real tree
// ─────────────────────────────────────────────────────────────────────────────

/// `check()` over the real tree: every finding is well-formed and the output
/// is deterministic. No count is pinned.
///
/// Determinism is proved from ONE run: strictly increasing
/// `(category, name, path)` keys make the order total, so it cannot depend on
/// hash iteration. Two-run equality is pinned hermetically.
#[test]
fn real_repo_plinecite_smoke() {
    let root = repo_root();
    let git = RealGitOps::new(root.clone());
    let jc = MockJCodemunchOps::new();
    let tracked = git
        .ls_files()
        .unwrap_or_else(|e| panic!("the smoke needs a tree git can list: {e}"));
    let ctx = AuditContext::new(root, &git, &jc);
    let findings = reify_audit::plinecite::check(&ctx, &tracked);
    let keys: Vec<(&str, &str, &str)> = findings
        .iter()
        .map(|f| (category(f), name(f), f.subject_key()))
        .collect();
    assert!(
        keys.windows(2).all(|pair| pair[0] < pair[1]),
        "findings must be strictly ordered by (category, name, path): {keys:#?}"
    );

    for f in &findings {
        assert_eq!(f.pattern(), Pattern::PLineCite, "{f:#?}");
        assert_eq!(f.severity(), expected_severity(category(f)), "{f:#?}");
        match category(f) {
            "line-cite" | "allow-missing-reason" => assert_line_finding_well_formed(f, &tracked),
            "stale-baseline-entry" | "scope-empty" => assert_ledger_finding_well_formed(f),
            other => panic!("unknown category {other:?}: {f:#?}"),
        }
    }
}

/// A finding about one citing line: its evidence is a line of a file
/// `check()` was handed.
fn assert_line_finding_well_formed(f: &Finding, tracked: &TrackedFiles) {
    let [EvidenceRef::FileLine { path, line, symbol }] = f.evidence() else {
        panic!("exactly one FileLine evidence expected: {f:#?}");
    };
    assert!(
        tracked.contains(path) && *line >= 1,
        "evidence must be a line of a tracked file: {f:#?}"
    );
    assert_eq!(f.subject_key(), *path, "{f:#?}");
    let handle = symbol.clone().unwrap_or_else(|| format!("{path}:{line}"));
    assert_eq!(
        name(f),
        handle,
        "the summary names the handle the evidence carries: {f:#?}"
    );
    assert_eq!(
        symbol.is_some(),
        category(f) == "line-cite",
        "only a line cite names a cite: {f:#?}"
    );
}

/// A finding about the ledger file as a whole: its evidence is the ledger.
fn assert_ledger_finding_well_formed(f: &Finding) {
    assert_eq!(f.subject_key(), LEDGER, "{f:#?}");
    assert_eq!(
        f.evidence(),
        vec![EvidenceRef::File {
            path: LEDGER.to_string()
        }],
        "{f:#?}"
    );
}

/// The committed ledger is tracked (an untracked one is inert), carries the
/// generated preamble, is in the exact form the generator renders, and gives
/// every row a cite — properties of the committed file alone. That every row
/// names an in-scope path is pinned in-file, beside the scope predicate
/// (`src/plinecite.rs`, `committed_ledger_rows_name_only_in_scope_paths`). Whether its rows still match live cites is NOT pinned: that reads
/// every crate's comments, so it would red this crate's tests on any
/// de-numbering elsewhere (the time-bomb rule `baseline_report_freshness.rs`
/// records).
#[test]
fn committed_ledger_is_tracked_and_in_generated_form() {
    let root = repo_root();
    assert!(
        RealGitOps::new(root.clone())
            .ls_files()
            .is_ok_and(|tracked| tracked.contains(LEDGER)),
        "{LEDGER} must be git-tracked — an untracked ledger is inert"
    );
    let content = std::fs::read_to_string(root.join(LEDGER))
        .unwrap_or_else(|e| panic!("{LEDGER} must be readable: {e}"));
    assert!(
        content.starts_with(BASELINE_HEADER),
        "{LEDGER} must start with BASELINE_HEADER; regenerate it rather than hand-editing"
    );
    let rows = parse_baseline(&content);
    assert_eq!(
        render_baseline(&rows),
        content,
        "{LEDGER} must be in generated form (sorted, one row per line)"
    );
    for row in &rows {
        assert!(!row.cite.is_empty(), "every row carries a cite: {row:?}");
    }
}
