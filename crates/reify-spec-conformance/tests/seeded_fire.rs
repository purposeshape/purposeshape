//! Seeded-fire for the suite's gates (PRD D14): each named signal is fired by
//! driving the REAL binaries over a tempdir mini-repo, and each is paired with
//! a clean control that exits 0, so a gate that can only ever pass reds here.

use std::path::Path;
use std::process::{Command, Output};

const FIXTURES: &str = "crates/reify-spec-conformance/fixtures";
const MANIFEST: &str = "crates/reify-spec-conformance/manifest.json";

const SPEC: &str = "# Spec\n\n<!-- sc-anchor: sc-f3d1cd -->\nComparisons yield Bool.\n\n<!-- sc-anchor: sc-000001 -->\nAnother clause.\n";
const TOMBSTONES: &str = "# retired\nsc-0dead0 2026-08-27 superseded by sc-f3d1cd\n";
const GOOD: &str = "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\n//@ phase: check\n\nlet x = 1\n";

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
    Command::new(env!("CARGO_BIN_EXE_spec-conformance-manifest-gen"))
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
        &GOOD.replace("//@ phase: check\n", "//@ phase: check\n//@ colour: blue\n"),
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
    let o = Command::new(env!("CARGO_BIN_EXE_spec-conformance-manifest-gen"))
        .arg("--bogus")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", stderr(&o));
}
