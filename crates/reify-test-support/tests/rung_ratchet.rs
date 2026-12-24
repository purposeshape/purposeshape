//! The rung ratchet's gate, through the REAL `rung-ratchet-baseline-gen` bin.
//!
//! Seeded-fire drives the bin over tempdir git mini-repos, each signal paired
//! with a clean control that exits 0, so a gate that can only ever pass reds
//! here. The registry reconciler holds `UNFAITHFUL_RUNGS` equal to the
//! `pub fn bootstrap_*` definitions, both ways. The real-tree test is the gate
//! itself: this checkout's census against its committed ledger.
//!
//! Paths are read at run time (`test_package`), never baked by a compile-time
//! macro (adoption-ratchet row `test-path-baked-at-compile-time`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use reify_test_support::rung_ratchet::{BASELINE_PATH, DEFINING_DIR, UNFAITHFUL_RUNGS};
use reify_test_support::test_package;

const NEW_TEST: &str = "crates/widget/tests/new_test.rs";
const OLD_TEST: &str = "crates/widget/tests/old_test.rs";

const CALLS_LOUD: &str = "use reify_test_support::*;\n\n#[test]\nfn t() {\n    let m = bootstrap_compile_source(\"structure def S {}\");\n    assert!(m.diagnostics.is_empty());\n}\n";
const CALLS_LEGACY: &str = "use reify_test_support::*;\n\n#[test]\nfn t() {\n    let m = compile_source(\"structure def S {}\");\n    assert!(m.diagnostics.is_empty());\n}\n";
const CALLS_NOTHING: &str = "use reify_test_support::check_faithful;\n\n#[test]\nfn t() {\n    let c = check_faithful::check_source_as(\"m\", \"module m\\n\");\n    assert!(c.program.is_some());\n}\n";

fn repo_root() -> PathBuf {
    test_package::manifest_dir().join("../..")
}

fn git(root: &Path, args: &[&str]) {
    let out = reify_git_env::command(root)
        .args([
            "-c",
            "user.name=rung-ratchet-test",
            "-c",
            "user.email=rung-ratchet-test@example.invalid",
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

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// The rungs' own home in a mini-repo: it defines and calls a loud rung, and
/// is never a census subject.
const HOME: (&str, &str) = (
    "crates/reify-test-support/src/compile.rs",
    "pub fn bootstrap_compile_source(src: &str) -> M {\n    m(src)\n}\n\n#[test]\nfn t() {\n    bootstrap_compile_source(\"x\");\n}\n",
);

/// A tempdir git repo committing [`HOME`], `files` and, when given, the
/// ledger text.
fn mini_repo(files: &[(&str, &str)], ledger: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "README", "mini\n");
    write(dir.path(), HOME.0, HOME.1);
    for (rel, text) in files {
        write(dir.path(), rel, text);
    }
    if let Some(text) = ledger {
        write(dir.path(), BASELINE_PATH, text);
    }
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "mini repo"]);
    dir
}

fn gen_bin(root: &Path, mode: &str) -> Output {
    Command::new(test_package::bin_exe("rung-ratchet-baseline-gen"))
        .arg("--repo-root")
        .arg(root)
        .arg(mode)
        .output()
        .expect("rung-ratchet-baseline-gen runs")
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn assert_exit(o: &Output, code: i32, what: &str) {
    assert_eq!(o.status.code(), Some(code), "{what}: {}", stderr(o));
}

fn ledger(root: &Path) -> String {
    std::fs::read_to_string(root.join(BASELINE_PATH)).expect("the ledger is readable")
}

#[test]
fn a_new_file_calling_a_loud_rung_reds_naming_the_file() {
    let control = mini_repo(&[(NEW_TEST, CALLS_LOUD)], Some(&format!("{NEW_TEST}\n")));
    assert_exit(&gen_bin(control.path(), "--check"), 0, "baselined control");

    let repo = mini_repo(
        &[(NEW_TEST, CALLS_LOUD), (OLD_TEST, CALLS_NOTHING)],
        Some(""),
    );
    let out = gen_bin(repo.path(), "--check");
    assert_exit(&out, 1, "a new file calling bootstrap_compile_source");
    let err = stderr(&out);
    for needle in ["new-file", NEW_TEST, "bootstrap_compile_source"] {
        assert!(err.contains(needle), "missing {needle}: {err}");
    }
    assert!(
        !err.contains(OLD_TEST),
        "a file calling no rung needs no row: {err}"
    );
}

#[test]
fn a_legacy_name_outside_a_legacy_names_row_reds_naming_file_and_name() {
    let control = mini_repo(
        &[(OLD_TEST, CALLS_LEGACY)],
        Some(&format!("{OLD_TEST} :: legacy-names\n")),
    );
    assert_exit(
        &gen_bin(control.path(), "--check"),
        0,
        "legacy-names control",
    );

    let repo = mini_repo(&[(OLD_TEST, CALLS_LEGACY)], Some(&format!("{OLD_TEST}\n")));
    let out = gen_bin(repo.path(), "--check");
    assert_exit(&out, 1, "compile_source in an unmarked row");
    let err = stderr(&out);
    for needle in ["legacy-name", OLD_TEST, "compile_source"] {
        assert!(err.contains(needle), "missing {needle}: {err}");
    }
}

#[test]
fn a_stale_row_reds_and_write_drops_it() {
    let repo = mini_repo(
        &[(NEW_TEST, CALLS_LOUD), (OLD_TEST, CALLS_NOTHING)],
        Some(&format!("{NEW_TEST}\n{OLD_TEST}\n")),
    );
    let out = gen_bin(repo.path(), "--check");
    assert_exit(&out, 1, "a row whose file stopped calling");
    let err = stderr(&out);
    assert!(err.contains("stale-row") && err.contains(OLD_TEST), "{err}");

    assert_exit(&gen_bin(repo.path(), "--write"), 0, "--write");
    let text = ledger(repo.path());
    assert!(
        !text.contains(OLD_TEST),
        "the stale row is dropped:\n{text}"
    );
    assert!(text.contains(NEW_TEST), "the live row is kept:\n{text}");
    assert_exit(
        &gen_bin(repo.path(), "--check"),
        0,
        "re-check after --write",
    );
}

#[test]
fn write_never_adds_a_row() {
    let repo = mini_repo(&[(NEW_TEST, CALLS_LOUD)], Some(""));
    assert_exit(&gen_bin(repo.path(), "--write"), 0, "--write");
    assert!(!ledger(repo.path()).contains(NEW_TEST));
    assert_exit(
        &gen_bin(repo.path(), "--check"),
        1,
        "the new file still reds",
    );
}

#[test]
fn seed_is_refused_once_a_baseline_is_tracked() {
    let control = mini_repo(&[(NEW_TEST, CALLS_LOUD), (OLD_TEST, CALLS_LEGACY)], None);
    assert_exit(&gen_bin(control.path(), "--seed"), 0, "the first seed");
    let seeded = ledger(control.path());
    assert!(seeded.contains(&format!("{NEW_TEST}\n")), "{seeded}");
    assert!(
        seeded.contains(&format!("{OLD_TEST} :: legacy-names\n")),
        "{seeded}"
    );
    assert_exit(
        &gen_bin(control.path(), "--check"),
        0,
        "check after seeding",
    );

    let tracked = format!("{NEW_TEST}\n");
    let repo = mini_repo(
        &[(NEW_TEST, CALLS_LOUD), (OLD_TEST, CALLS_LOUD)],
        Some(&tracked),
    );
    let out = gen_bin(repo.path(), "--seed");
    assert_exit(&out, 1, "--seed over a tracked baseline");
    assert!(stderr(&out).contains("refusing"), "{}", stderr(&out));
    assert_eq!(
        ledger(repo.path()),
        tracked,
        "a refused seed leaves the file unchanged"
    );
}

/// The `pub fn bootstrap_*` names defined under [`DEFINING_DIR`].
fn defined_bootstrap_rungs(dir: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).expect("the defining dir is readable") {
        let path = entry.expect("a dir entry").path();
        if path.is_dir() {
            defined_bootstrap_rungs(&path, out);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file is readable");
        for line in text.lines() {
            let Some(rest) = line.trim_start().strip_prefix("pub fn ") else {
                continue;
            };
            if !rest.starts_with("bootstrap_") {
                continue;
            }
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            out.insert(name);
        }
    }
}

#[test]
fn the_registry_is_exactly_the_bootstrap_rungs_defined() {
    let mut defined = BTreeSet::new();
    defined_bootstrap_rungs(&repo_root().join(DEFINING_DIR), &mut defined);
    let registered: BTreeSet<String> = UNFAITHFUL_RUNGS
        .iter()
        .map(|r| r.name.to_string())
        .collect();
    let unregistered: Vec<&String> = defined.difference(&registered).collect();
    let undefined: Vec<&String> = registered.difference(&defined).collect();
    assert!(
        unregistered.is_empty() && undefined.is_empty(),
        "defined but not in UNFAITHFUL_RUNGS: {unregistered:?}; registered but not a \
         `pub fn` under {DEFINING_DIR}: {undefined:?}"
    );
    for rung in UNFAITHFUL_RUNGS {
        assert!(
            !rung.axes.is_empty(),
            "{} names no infidelity axis",
            rung.name
        );
    }
}

#[test]
fn this_checkout_is_at_its_ledger() {
    let out = gen_bin(&repo_root(), "--check");
    assert_exit(
        &out,
        0,
        "the rung ratchet over this checkout (a new file: migrate it to check_faithful \
         or mark it `// bootstrap-rung:allow — <reason>`; a stale row or marker: run \
         `cargo run -p reify-test-support --bin rung-ratchet-baseline-gen -- --repo-root . \
         --write`)",
    );
}
