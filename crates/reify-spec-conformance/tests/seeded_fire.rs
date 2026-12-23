//! Seeded-fire for the suite's gates (PRD D14): each named signal is fired by
//! driving the REAL binaries over a tempdir mini-repo, and each is paired with
//! a clean control that exits 0, so a gate that can only ever pass reds here.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use reify_spec_conformance::generated;

const FIXTURES: &str = "crates/reify-spec-conformance/fixtures";
const MANIFEST: &str = "crates/reify-spec-conformance/manifest.json";

const SPEC: &str = "# Spec\n\n<!-- sc-anchor: sc-f3d1cd -->\nComparisons yield Bool.\n\n<!-- sc-anchor: sc-000001 -->\nAnother clause.\n";
const TOMBSTONES: &str = "# retired\nsc-0dead0 2026-08-27 superseded by sc-f3d1cd\n";
const GOOD: &str =
    "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\n\nlet x = 1\n";

/// The path of this package's `[[bin]] name`, read from the run-time
/// `CARGO_BIN_EXE_<name>`, never baked with a compile-time macro: a baked
/// path relinks this test on every warm-lane seed (adoption-ratchet row
/// `test-path-baked-at-compile-time`).
fn bin_exe(name: &str) -> PathBuf {
    let var = format!("CARGO_BIN_EXE_{name}");
    std::env::var_os(&var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{var} is unset or empty at run time"))
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// docs/ with two live anchors and a tombstone retiring a third, and one
/// clean fixture in a `9.2` section.
fn mini_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docs/reify-language-spec.md", SPEC);
    write(
        dir.path(),
        "docs/reify-language-spec.tombstones",
        TOMBSTONES,
    );
    write(dir.path(), &format!("{FIXTURES}/9.2/good.ri"), GOOD);
    dir
}

fn manifest_gen(root: &Path, mode: &str) -> Output {
    Command::new(bin_exe("spec-conformance-manifest-gen"))
        .arg("--repo-root")
        .arg(root)
        .arg(mode)
        .output()
        .expect("spec-conformance-manifest-gen runs")
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn assert_ok(o: &Output, what: &str) {
    assert!(
        o.status.success(),
        "{what}: expected exit 0, got {:?}\n{}",
        o.status.code(),
        stderr(o)
    );
}

fn assert_red(o: &Output, what: &str, needles: &[&str]) {
    assert_eq!(
        o.status.code(),
        Some(1),
        "{what}: expected exit 1\n{}",
        stderr(o)
    );
    for n in needles {
        assert!(
            stderr(o).contains(n),
            "{what}: stderr must name `{n}`:\n{}",
            stderr(o)
        );
    }
}

#[test]
fn write_then_check_is_clean() {
    let dir = mini_repo();
    assert_ok(&manifest_gen(dir.path(), "--write"), "--write");
    assert!(dir.path().join(MANIFEST).is_file());
    assert_ok(
        &manifest_gen(dir.path(), "--check"),
        "--check after --write",
    );
}

#[test]
fn an_unknown_directive_reds_naming_key_and_fixture() {
    let dir = mini_repo();
    assert_ok(&manifest_gen(dir.path(), "--write"), "control --write");
    assert_ok(&manifest_gen(dir.path(), "--check"), "control --check");
    let rel = format!("{FIXTURES}/9.2/good.ri");
    write(
        dir.path(),
        &rel,
        &GOOD.replace("//@ mode: accept\n", "//@ mode: accept\n//@ colour: blue\n"),
    );
    assert_red(
        &manifest_gen(dir.path(), "--check"),
        "unknown key",
        &["colour", &rel],
    );
}

#[test]
fn a_hand_edited_manifest_reds_naming_fixture_and_field() {
    let dir = mini_repo();
    assert_ok(&manifest_gen(dir.path(), "--write"), "--write");
    let path = dir.path().join(MANIFEST);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"tier\": \"fast\""), "{text}");
    std::fs::write(
        &path,
        text.replace("\"tier\": \"fast\"", "\"tier\": \"cli\""),
    )
    .unwrap();
    assert_red(
        &manifest_gen(dir.path(), "--check"),
        "hand edit",
        &[&format!("{FIXTURES}/9.2/good.ri"), "tier"],
    );
}

#[test]
fn an_unknown_mnemonic_reds_naming_it_and_the_fixture() {
    let dir = mini_repo();
    let rel = format!("{FIXTURES}/9.2/reject.ri");
    let reject = "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: reject\n//@ phase: check\n//@ code: E_FALLBACK_TYPE\nlet x = 1\n";
    write(dir.path(), &rel, reject);
    assert_ok(&manifest_gen(dir.path(), "--write"), "control --write");
    assert_ok(&manifest_gen(dir.path(), "--check"), "control --check");
    write(
        dir.path(),
        &rel,
        &reject.replace("E_FALLBACK_TYPE", "E_NO_SUCH_MNEMONIC"),
    );
    assert_red(
        &manifest_gen(dir.path(), "--check"),
        "unknown mnemonic",
        &["E_NO_SUCH_MNEMONIC", &rel],
    );
}

#[test]
fn a_tombstoned_anchor_reds_naming_the_id() {
    let dir = mini_repo();
    assert_ok(&manifest_gen(dir.path(), "--write"), "control --write");
    let rel = format!("{FIXTURES}/9.2/good.ri");
    write(dir.path(), &rel, &GOOD.replace("sc-f3d1cd", "sc-0dead0"));
    assert_red(
        &manifest_gen(dir.path(), "--check"),
        "tombstoned anchor",
        &["sc-0dead0", &rel],
    );
}

#[test]
fn a_usage_error_exits_two() {
    let o = Command::new(bin_exe("spec-conformance-manifest-gen"))
        .arg("--bogus")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
}

// ── divergence-baseline-gen ────────────────────────────────────────────────

const BASELINE: &str = "crates/reify-spec-conformance/divergence-baseline.txt";

fn git(root: &Path, args: &[&str]) {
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

/// A git-initialised mini-repo whose baseline is `baseline`, all committed.
fn git_repo(baseline: &str) -> tempfile::TempDir {
    let dir = mini_repo();
    write(dir.path(), BASELINE, baseline);
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "mini repo"]);
    dir
}

fn baseline_gen(root: &Path) -> Output {
    baseline_gen_mode(root, "--check")
}

fn baseline_gen_mode(root: &Path, mode: &str) -> Output {
    Command::new(bin_exe("divergence-baseline-gen"))
        .arg("--repo-root")
        .arg(root)
        .arg(mode)
        .output()
        .expect("divergence-baseline-gen runs")
}

fn row(fixture: &str, description: &str) -> String {
    format!(
        "{FIXTURES}/9.2/{fixture}.ri@silent-accept:check :: sc-f3d1cd :: #6908 :: {description}"
    )
}

#[test]
fn a_clean_unseeded_baseline_passes_and_reports_unarmed() {
    let dir = git_repo("# header, no rows, no marker\n");
    let o = baseline_gen(dir.path());
    assert_ok(&o, "clean unseeded control");
    assert!(stderr(&o).contains("UNARMED"), "{}", stderr(&o));
}

#[test]
fn a_row_on_a_missing_fixture_reds_naming_it() {
    let dir = git_repo(&format!("# h\n{}\n", row("good", "real fixture")));
    assert_ok(
        &baseline_gen(dir.path()),
        "control: row on an existing fixture",
    );
    let dir = git_repo(&format!("# h\n{}\n", row("ghost", "no such fixture")));
    assert_red(
        &baseline_gen(dir.path()),
        "missing fixture",
        &[&format!("{FIXTURES}/9.2/ghost.ri")],
    );
}

#[test]
fn an_unmarked_post_seed_addition_reds_naming_lane_d_and_the_row() {
    let seeded = format!("# h\nSEEDING_MARKER\n{}\n", row("good", "seeded"));
    let dir = git_repo(&seeded);
    let o = baseline_gen(dir.path());
    assert_ok(&o, "control: the seed itself");
    assert!(stderr(&o).contains("ARMED"), "{}", stderr(&o));

    write(dir.path(), &format!("{FIXTURES}/9.2/other.ri"), GOOD);
    let added = row("other", "added after the seed without l2");
    write(dir.path(), BASELINE, &format!("{seeded}{added}\n"));
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "unmarked addition"]);
    assert_red(&baseline_gen(dir.path()), "lane (d)", &["lane (d)", &added]);
}

#[test]
fn write_sorts_a_hand_misplaced_row_that_check_reds() {
    let (a, b) = (row("good", "a"), row("other", "b"));
    let dir = git_repo(&format!("# h\n{b}\n{a}\n"));
    write(dir.path(), &format!("{FIXTURES}/9.2/other.ri"), GOOD);
    assert_red(
        &baseline_gen(dir.path()),
        "unsorted rows",
        &[BASELINE, "not sorted"],
    );
    assert_ok(&baseline_gen_mode(dir.path(), "--write"), "--write sorts");
    assert_eq!(
        std::fs::read_to_string(dir.path().join(BASELINE)).unwrap(),
        format!("# h\n{a}\n{b}\n")
    );
    assert_ok(&baseline_gen(dir.path()), "--check after --write");
}

// ── spec-conformance-fixture-gen ───────────────────────────────────────────

fn fixture_gen(root: &Path, mode: &str) -> Output {
    Command::new(bin_exe("spec-conformance-fixture-gen"))
        .arg("--repo-root")
        .arg(root)
        .arg(mode)
        .output()
        .expect("spec-conformance-fixture-gen runs")
}

/// The `gen_*.ri` files under `root`'s `fixtures/9.2/`.
fn gen_files(root: &Path) -> usize {
    std::fs::read_dir(root.join(format!("{FIXTURES}/9.2")))
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.starts_with("gen_") && name.ends_with(".ri"))
        .count()
}

#[test]
fn fixture_gen_write_then_check_is_clean() {
    let dir = tempfile::tempdir().unwrap();
    assert_ok(&fixture_gen(dir.path(), "--write"), "--write");
    assert_eq!(gen_files(dir.path()), generated::cases().len());
    assert_ok(&fixture_gen(dir.path(), "--check"), "--check after --write");
}

#[test]
fn fixture_gen_check_reds_on_a_removed_case_naming_it_and_write_repairs_it() {
    let dir = tempfile::tempdir().unwrap();
    assert_ok(&fixture_gen(dir.path(), "--write"), "control --write");
    let rel = generated::cases()[0].rel_path();
    std::fs::remove_file(dir.path().join(&rel)).unwrap();
    assert_red(&fixture_gen(dir.path(), "--check"), "removed case", &[&rel]);
    assert_ok(&fixture_gen(dir.path(), "--write"), "--write repairs");
    assert!(dir.path().join(&rel).is_file(), "--write restores {rel}");
    assert_ok(
        &fixture_gen(dir.path(), "--check"),
        "--check after the repair",
    );
}

#[test]
fn fixture_gen_check_reds_on_a_stale_gen_file() {
    let dir = tempfile::tempdir().unwrap();
    assert_ok(&fixture_gen(dir.path(), "--write"), "control --write");
    let rel = format!("{FIXTURES}/9.2/gen_no_such_case.ri");
    write(dir.path(), &rel, GOOD);
    assert_red(&fixture_gen(dir.path(), "--check"), "stale file", &[&rel]);
}

#[test]
fn fixture_gen_usage_errors_exit_two() {
    for args in [&["--bogus"][..], &["--repo-root"][..]] {
        let o = Command::new(bin_exe("spec-conformance-fixture-gen"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", stderr(&o));
        assert!(
            stderr(&o).contains("usage: spec-conformance-fixture-gen"),
            "{args:?}: stderr carries the usage line:\n{}",
            stderr(&o)
        );
    }
}
