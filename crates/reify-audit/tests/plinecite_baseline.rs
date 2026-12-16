//! `plinecite-baseline-gen` — the regenerator of
//! `crates/reify-audit/plinecite-baseline.txt` — driven as a real binary over
//! hermetic, staged git repos.
//!
//! The flags and the choice between `Ledger::kept()` and the full live debt
//! are the shared `ratchet_ledger::regenerator` driver's; the row derivation
//! is `plinecite::baseline_ledger` and the bytes are
//! `plinecite_baseline::render_baseline`. What is pinned here is what the
//! driver can break: stdout purity, the exit-code contract, and that growth
//! needs `--admit-new`.

use reify_audit::plinecite_baseline::{BASELINE_PATH, CiteRow, render_baseline};
use reify_audit::{AuditContext, Finding, GitOps, MockJCodemunchOps, RealGitOps, Severity};
use reify_test_support::test_package;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Output};

#[path = "common/remedy_command.rs"]
mod remedy_command;

/// `git` on PATH. `false` means "skipped", with the reason already on stderr.
fn git_available(check: &str) -> bool {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("plinecite_baseline: skipping {check} — git not available");
        return false;
    }
    true
}

/// Run `git` in `root`, panicking on failure. Built through
/// `reify_git_env` so an ambient `GIT_INDEX_FILE` (exported by
/// `hooks/pre-commit`) cannot redirect staging into the parent repository.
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

fn write_file(root: &Path, rel: &str, content: &str) {
    let full = root.join(rel);
    std::fs::create_dir_all(full.parent().expect("fixture path has a parent"))
        .expect("create_dir_all");
    std::fs::write(&full, content).expect("write fixture file");
}

/// A hermetic git repo with `files` written and STAGED — `RealGitOps` reads
/// the index, so no commit (and no committer identity) is needed.
fn staged_fixture(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    git_in(dir.path(), &["init", "-q"]);
    for (rel, content) in files {
        write_file(dir.path(), rel, content);
    }
    git_in(dir.path(), &["add", "-A"]);
    dir
}

/// `plinecite::check` over `root` through `RealGitOps` and its `git ls-files`
/// listing — PLINECITE reads only the listing and the working tree, so the
/// sqlite and jcodemunch seams are inert.
fn check_real(root: &Path) -> Vec<Finding> {
    let git = RealGitOps::new(root.to_path_buf());
    let tracked = git
        .ls_files()
        .unwrap_or_else(|e| panic!("the fixture must be a tree git can list: {e}"));
    let jc = MockJCodemunchOps::new();
    let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);
    reify_audit::plinecite::check(&ctx, &tracked)
}

/// The real generator aimed at `root`. Sanitized directly: the program is a
/// reify binary that runs git internally, not git itself.
fn run_generator(root: &Path, extra: &[&str]) -> Output {
    let mut cmd = Command::new(test_package::bin_exe("plinecite-baseline-gen"));
    cmd.arg("--project-root").arg(root).args(extra);
    reify_git_env::sanitize(&mut cmd);
    cmd.output().expect("plinecite-baseline-gen spawns")
}

const STDLIB: &str = "crates/reify-compiler/stdlib/a.ri";

fn row(cite: &str) -> CiteRow {
    CiteRow {
        path: STDLIB.to_string(),
        cite: cite.to_string(),
    }
}

/// A tree whose live debt and committed ledger overlap in every way:
///
/// - `kept.rs:1` — cited AND ledgered → kept;
/// - `new.rs:2` — cited, not ledgered → new debt;
/// - `gone.rs:3` — ledgered, cited nowhere → stale.
fn ledger_fixture() -> tempfile::TempDir {
    let committed = render_baseline(&[row("kept.rs:1"), row("gone.rs:3")].into());
    staged_fixture(&[
        (
            STDLIB,
            "// see kept.rs:1\nstructure S {}\n// see new.rs:2\n",
        ),
        (BASELINE_PATH, &committed),
    ])
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("the ledger is UTF-8")
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Help renders no ledger, so it must not report success: under the
/// documented redirect a zero-byte ledger with exit 0 reads as "no debt".
#[test]
fn the_generator_refuses_to_report_success_for_help() {
    if !git_available("the_generator_refuses_to_report_success_for_help") {
        return;
    }
    let dir = ledger_fixture();

    for flag in ["--help", "-h"] {
        let out = run_generator(dir.path(), &[flag]);

        assert_eq!(out.status.code(), Some(2), "{flag}: {}", stderr_of(&out));
        assert!(out.stdout.is_empty(), "{flag}: got:\n{}", stdout_of(&out));
        assert!(
            stderr_of(&out).contains("Usage:"),
            "{flag} must still print its usage, on stderr"
        );
    }
}

/// Only `--project-root` names the root: a stray positional is refused like
/// an unknown flag, never silently taken as a different tree.
#[test]
fn the_generator_rejects_an_unknown_argument() {
    if !git_available("the_generator_rejects_an_unknown_argument") {
        return;
    }
    let dir = ledger_fixture();

    for arg in ["--rebless", "elsewhere"] {
        let out = run_generator(dir.path(), &[arg]);

        assert_eq!(out.status.code(), Some(2), "{arg}: {}", stderr_of(&out));
        assert!(out.stdout.is_empty(), "{arg}: got:\n{}", stdout_of(&out));
    }
}

/// A tree with no tracked file in scope must exit 3 with NOTHING on stdout:
/// the documented `… > plinecite-baseline.txt` recipe has already truncated
/// the ledger, and even a header-only render IS the wipe.
#[test]
fn the_generator_refuses_a_tree_with_nothing_in_scope() {
    if !git_available("the_generator_refuses_a_tree_with_nothing_in_scope") {
        return;
    }
    let committed = render_baseline(&[row("kept.rs:1")].into());
    let staged = staged_fixture(&[
        ("docs/notes/n.md", "// see kept.rs:1\n"),
        (BASELINE_PATH, &committed),
    ]);

    let out = run_generator(staged.path(), &[]);

    assert_eq!(out.status.code(), Some(3), "{}", stderr_of(&out));
    assert!(out.stdout.is_empty(), "got:\n{}", stdout_of(&out));
    assert!(
        stderr_of(&out).contains(BASELINE_PATH),
        "the refusal must name the ledger it declined to overwrite; got:\n{}",
        stderr_of(&out)
    );
}

/// A root git cannot enumerate exits 3 with NOTHING on stdout, and says so:
/// the failure is the enumeration, not an empty scope.
#[test]
fn the_generator_refuses_a_root_git_cannot_enumerate() {
    if !git_available("the_generator_refuses_a_root_git_cannot_enumerate") {
        return;
    }
    let not_a_repo = tempfile::tempdir().expect("tempdir");
    write_file(
        not_a_repo.path(),
        "crates/reify-compiler/stdlib/a.ri",
        "// see kept.rs:1\n",
    );

    let out = run_generator(not_a_repo.path(), &[]);
    let stderr = stderr_of(&out);

    assert_eq!(out.status.code(), Some(3), "stderr:\n{stderr}");
    assert!(out.stdout.is_empty(), "got:\n{}", stdout_of(&out));
    assert!(
        stderr.contains("cannot enumerate the tree") && stderr.contains("ls-files"),
        "stderr must name the enumeration failure; got:\n{stderr}"
    );
    assert!(
        !stderr.contains("no tracked file is in PLINECITE's scope"),
        "a tree git could not list is not an empty scope; got:\n{stderr}"
    );
}

/// The default regeneration writes `Ledger::kept()`: the stale row goes, and
/// new debt is NOT admitted, only counted on stderr.
#[test]
fn the_default_regeneration_only_shrinks() {
    if !git_available("the_default_regeneration_only_shrinks") {
        return;
    }
    let dir = ledger_fixture();

    let out = run_generator(dir.path(), &[]);

    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr_of(&out));
    assert_eq!(
        stdout_of(&out),
        render_baseline(&[row("kept.rs:1")].into()),
        "stdout must be exactly the kept rows"
    );
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("dropped 1 stale row(s)")
            && stderr.contains("1 new-debt row(s) NOT admitted")
            && stderr.contains("--admit-new"),
        "stderr must count the dropped and the un-admitted rows and name the flag \
         that admits debt; got:\n{stderr}"
    );
}

/// `--write` regenerates the ledger in place — the shrink-only rows, and
/// nothing on stdout.
#[test]
fn write_replaces_the_ledger_with_the_kept_rows() {
    if !git_available("write_replaces_the_ledger_with_the_kept_rows") {
        return;
    }
    let dir = ledger_fixture();

    let out = run_generator(dir.path(), &["--write"]);

    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr_of(&out));
    assert!(out.stdout.is_empty(), "got:\n{}", stdout_of(&out));
    let written =
        std::fs::read_to_string(dir.path().join(BASELINE_PATH)).expect("the ledger is written");
    assert_eq!(written, render_baseline(&[row("kept.rs:1")].into()));
}

/// Redirecting stdout into the ledger truncates it before the run reads its
/// rows. A shrink-only render of the empty file would keep nothing and exit
/// 0, wiping the ratchet — so the run must refuse, and render nothing.
#[test]
fn a_shrink_only_run_refuses_a_ledger_its_own_redirect_truncated() {
    if !git_available("a_shrink_only_run_refuses_a_ledger_its_own_redirect_truncated") {
        return;
    }
    let dir = ledger_fixture();
    let ledger_file = dir.path().join(BASELINE_PATH);
    let redirect = std::fs::File::create(&ledger_file).expect("truncating redirect");

    let mut cmd = Command::new(test_package::bin_exe("plinecite-baseline-gen"));
    cmd.arg("--project-root").arg(dir.path()).stdout(redirect);
    reify_git_env::sanitize(&mut cmd);
    let out = cmd.output().expect("plinecite-baseline-gen spawns");

    assert_eq!(out.status.code(), Some(3), "stderr:\n{}", stderr_of(&out));
    assert_eq!(
        std::fs::read_to_string(&ledger_file).expect("ledger readable"),
        "",
        "nothing may be rendered over a truncated ledger"
    );
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("--write") && stderr.contains("git checkout"),
        "stderr must name the restore and the safe regeneration; got:\n{stderr}"
    );
}

/// `--admit-new` ledgers ALL live debt, and the file it writes is exactly one
/// the ratchet accepts — generation and enforcement are one derivation.
#[test]
fn admit_new_ledgers_all_live_debt_and_the_ratchet_accepts_it() {
    if !git_available("admit_new_ledgers_all_live_debt_and_the_ratchet_accepts_it") {
        return;
    }
    let dir = ledger_fixture();
    let root = dir.path();

    let out = run_generator(root, &["--admit-new"]);

    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr_of(&out));
    let expected: BTreeSet<CiteRow> = [row("kept.rs:1"), row("new.rs:2")].into();
    let ledger = stdout_of(&out);
    assert_eq!(ledger, render_baseline(&expected));

    write_file(root, BASELINE_PATH, &ledger);
    git_in(root, &["add", "-A"]);
    let findings = check_real(root);
    assert!(
        findings.is_empty(),
        "a freshly admitted ledger must satisfy its own ratchet: no line-cite and \
         no stale-baseline-entry; got {findings:#?}"
    );
}

fn stale_entries(root: &Path) -> Vec<Finding> {
    check_real(root)
        .into_iter()
        .filter(|f| f.kind().token() == "stale-baseline-entry")
        .collect()
}

/// The stale-baseline-entry remedy, typed exactly as the finding quotes it
/// from the repo root, must rewrite the ledger to the kept rows in place.
#[test]
fn the_stale_entry_remedy_run_verbatim_clears_the_stale_row() {
    if !git_available("the_stale_entry_remedy_run_verbatim_clears_the_stale_row") {
        return;
    }
    let dir = ledger_fixture();
    let stale = stale_entries(dir.path());
    let [finding] = stale.as_slice() else {
        panic!("the fixture holds exactly one stale row; got {stale:#?}");
    };

    let command = remedy_command::quoted_cargo_run(finding.detail());
    let out = remedy_command::run_cargo_run(command, dir.path());

    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr_of(&out));
    let written =
        std::fs::read_to_string(dir.path().join(BASELINE_PATH)).expect("the ledger is readable");
    assert_eq!(
        written,
        render_baseline(&[row("kept.rs:1")].into()),
        "the remedy `{command}` must rewrite the ledger in place"
    );
    let still_stale = stale_entries(dir.path());
    assert!(
        still_stale.is_empty(),
        "after `{command}` no row may be stale; got {still_stale:#?}"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// --rename — carrying a moved file's rows to its new path
// ─────────────────────────────────────────────────────────────────────────────

const OLD: &str = "crates/demo/src/old.rs";
const NEW: &str = "crates/demo/src/new.rs";

fn row_at(path: &str, cite: &str) -> CiteRow {
    CiteRow {
        path: path.to_string(),
        cite: cite.to_string(),
    }
}

fn moved_rows(path: &str) -> BTreeSet<CiteRow> {
    [row_at(path, "foo.rs:12"), row_at(path, "bar.rs:3")].into()
}

/// A file ledgered at `OLD` and now tracked ONLY at `NEW`, carrying both
/// cites — what `git mv` leaves behind.
fn moved_fixture() -> tempfile::TempDir {
    staged_fixture(&[
        (NEW, "// see foo.rs:12\nfn f() {}\n// see bar.rs:3\n"),
        (BASELINE_PATH, &render_baseline(&moved_rows(OLD))),
    ])
}

fn ledger_bytes(root: &Path) -> Vec<u8> {
    std::fs::read(root.join(BASELINE_PATH)).expect("the ledger is readable")
}

/// B17: a move is new debt under the new path plus stale rows under the old.
#[test]
fn before_a_rename_the_moved_file_is_new_debt_and_its_old_rows_are_stale() {
    if !git_available("before_a_rename_the_moved_file_is_new_debt_and_its_old_rows_are_stale") {
        return;
    }
    let dir = moved_fixture();
    let findings = check_real(dir.path());
    let mut seen: Vec<(&str, &str)> = findings
        .iter()
        .map(|f| (f.kind().token(), f.subject_key()))
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        vec![
            ("line-cite", NEW),
            ("line-cite", NEW),
            ("stale-baseline-entry", BASELINE_PATH),
            ("stale-baseline-entry", BASELINE_PATH),
        ],
        "got {findings:#?}"
    );
    for f in &findings {
        let expected = match f.kind().token() {
            "line-cite" => Severity::High,
            _ => Severity::Medium,
        };
        assert_eq!(f.severity(), expected, "{f:#?}");
    }
    for row in moved_rows(OLD) {
        assert!(
            findings
                .iter()
                .any(|f| f.detail().starts_with(&format!("{row} — "))),
            "the old row {row} is named stale; got {findings:#?}"
        );
    }
}

/// `--rename` re-keys the committed rows, and the ledger it writes is one
/// the ratchet accepts: the moved file adds no High (B17).
#[test]
fn rename_carries_a_moved_files_rows_and_the_ratchet_accepts_it() {
    if !git_available("rename_carries_a_moved_files_rows_and_the_ratchet_accepts_it") {
        return;
    }
    let dir = moved_fixture();
    let root = dir.path();

    let pair = format!("{OLD}={NEW}");
    let out = run_generator(root, &["--rename", &pair, "--write"]);

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(0), "stderr:\n{stderr}");
    assert!(out.stdout.is_empty(), "got:\n{}", stdout_of(&out));
    assert_eq!(
        std::fs::read_to_string(root.join(BASELINE_PATH)).expect("the ledger is written"),
        render_baseline(&moved_rows(NEW))
    );
    assert!(
        stderr.contains("2 row(s)") && stderr.contains(OLD) && stderr.contains(NEW),
        "stderr reports the carried count and both paths; got:\n{stderr}"
    );
    git_in(root, &["add", "-A"]);
    let findings = check_real(root);
    assert!(findings.is_empty(), "got {findings:#?}");
}

#[test]
fn rename_without_write_prints_the_carried_ledger() {
    if !git_available("rename_without_write_prints_the_carried_ledger") {
        return;
    }
    let dir = moved_fixture();
    let before = ledger_bytes(dir.path());

    let out = run_generator(dir.path(), &["--rename", &format!("{OLD}={NEW}")]);

    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr_of(&out));
    assert_eq!(stdout_of(&out), render_baseline(&moved_rows(NEW)));
    assert_eq!(ledger_bytes(dir.path()), before, "no --write, no write");
}

#[test]
fn rename_is_repeatable() {
    if !git_available("rename_is_repeatable") {
        return;
    }
    let (a, b) = ("crates/demo/src/a.rs", "crates/demo/src/b.rs");
    let (c, d) = ("scripts/c.sh", "scripts/d.sh");
    let committed: BTreeSet<CiteRow> = [row_at(a, "foo.rs:1"), row_at(c, "bar.rs:2")].into();
    let dir = staged_fixture(&[
        (b, "// see foo.rs:1\n"),
        (d, "# see bar.rs:2\n"),
        (BASELINE_PATH, &render_baseline(&committed)),
    ]);
    let root = dir.path();

    let out = run_generator(
        root,
        &[
            "--rename",
            &format!("{a}={b}"),
            "--rename",
            &format!("{c}={d}"),
            "--write",
        ],
    );

    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr_of(&out));
    let carried: BTreeSet<CiteRow> = [row_at(b, "foo.rs:1"), row_at(d, "bar.rs:2")].into();
    assert_eq!(
        std::fs::read_to_string(root.join(BASELINE_PATH)).expect("the ledger is written"),
        render_baseline(&carried)
    );
    git_in(root, &["add", "-A"]);
    let findings = check_real(root);
    assert!(findings.is_empty(), "got {findings:#?}");
}

/// A malformed pair is a bad argument: refused before anything is rendered.
#[test]
fn a_malformed_rename_is_refused_and_renders_nothing() {
    if !git_available("a_malformed_rename_is_refused_and_renders_nothing") {
        return;
    }
    let dir = moved_fixture();
    let before = ledger_bytes(dir.path());

    for args in [
        &["--rename"][..],
        &["--rename", "old.rs"],
        &["--rename", "=new.rs"],
        &["--rename", "old.rs="],
        &["--rename", "a.rs=a.rs"],
        &["--rename", "old.rs", "--write"],
    ] {
        let out = run_generator(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr_of(&out));
        assert!(out.stdout.is_empty(), "{args:?}: got:\n{}", stdout_of(&out));
        assert_eq!(
            ledger_bytes(dir.path()),
            before,
            "{args:?} wrote the ledger"
        );
    }
}

/// A pair that re-keys no committed row is a typo or a reversed pair:
/// refused, never a silent success.
#[test]
fn a_rename_keying_no_committed_row_is_refused() {
    if !git_available("a_rename_keying_no_committed_row_is_refused") {
        return;
    }
    let dir = moved_fixture();
    let before = ledger_bytes(dir.path());
    let nope = "crates/demo/src/nope.rs";

    let out = run_generator(
        dir.path(),
        &["--rename", &format!("{nope}={NEW}"), "--write"],
    );

    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "stderr:\n{stderr}");
    assert!(out.stdout.is_empty(), "got:\n{}", stdout_of(&out));
    assert!(
        stderr.contains(nope),
        "stderr names the pair; got:\n{stderr}"
    );
    assert_eq!(ledger_bytes(dir.path()), before, "nothing may be written");
}

/// A pair whose `<new>` holds none of the carried cites — a typo, or an
/// untracked or out-of-scope file — is refused too: carried, its rows would
/// all be stale, and the shrink-only default would silently drop them.
#[test]
fn a_rename_whose_new_path_matches_no_carried_cite_is_refused() {
    if !git_available("a_rename_whose_new_path_matches_no_carried_cite_is_refused") {
        return;
    }
    let dir = moved_fixture();
    let before = ledger_bytes(dir.path());
    let typo = "crates/demo/src/neww.rs";

    for write in [false, true] {
        let pair = format!("{OLD}={typo}");
        let mut args = vec!["--rename", pair.as_str()];
        if write {
            args.push("--write");
        }
        let out = run_generator(dir.path(), &args);

        let stderr = stderr_of(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}: stderr:\n{stderr}");
        assert!(out.stdout.is_empty(), "{args:?}: got:\n{}", stdout_of(&out));
        assert!(
            stderr.contains(&pair),
            "{args:?}: stderr names the pair; got:\n{stderr}"
        );
        assert_eq!(
            ledger_bytes(dir.path()),
            before,
            "{args:?} wrote the ledger"
        );
    }
}

/// Pairs apply in order, so a file moved twice is carried by a chain, and
/// the chain is judged where its rows end up.
#[test]
fn a_chained_rename_carries_rows_to_the_last_path() {
    if !git_available("a_chained_rename_carries_rows_to_the_last_path") {
        return;
    }
    let mid = "crates/demo/src/mid.rs";
    let dir = moved_fixture();
    let root = dir.path();

    let out = run_generator(
        root,
        &[
            "--rename",
            &format!("{OLD}={mid}"),
            "--rename",
            &format!("{mid}={NEW}"),
            "--write",
        ],
    );

    assert_eq!(out.status.code(), Some(0), "stderr:\n{}", stderr_of(&out));
    assert_eq!(
        std::fs::read_to_string(root.join(BASELINE_PATH)).expect("the ledger is written"),
        render_baseline(&moved_rows(NEW))
    );
}

/// The High line-cite's quoted `--rename` remedy, typed exactly as the
/// finding quotes it with `<old-path>` filled in, carries the rows. This is
/// the test that holds `plinecite_baseline::rename_command`'s flag spelling
/// equal to the generator's.
#[test]
fn the_high_line_cites_rename_remedy_run_verbatim_carries_the_rows() {
    if !git_available("the_high_line_cites_rename_remedy_run_verbatim_carries_the_rows") {
        return;
    }
    let dir = moved_fixture();
    let root = dir.path();
    let findings = check_real(root);
    let high = findings
        .iter()
        .find(|f| f.kind().token() == "line-cite" && f.severity() == Severity::High)
        .unwrap_or_else(|| panic!("the moved file's cite is a High line-cite; got {findings:#?}"));

    let quoted = remedy_command::quoted_cargo_run(high.detail());
    let command = quoted.replace("<old-path>", OLD);
    assert_ne!(
        command, quoted,
        "the remedy carries an <old-path> placeholder"
    );
    let out = remedy_command::run_cargo_run(&command, root);

    assert_eq!(
        out.status.code(),
        Some(0),
        "`{command}`: {}",
        stderr_of(&out)
    );
    git_in(root, &["add", "-A"]);
    let after = check_real(root);
    assert!(
        after.is_empty(),
        "after `{command}` the moved file adds nothing; got {after:#?}"
    );
}
