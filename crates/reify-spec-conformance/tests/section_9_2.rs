//! The §9.2 vertical slice over the REAL tree: the generated enumeration's
//! drift gate.
//!
//! The finite §9.2 tables are generated (`reify_spec_conformance::generated`),
//! one `fixtures/9.2/gen_<case>.ri` per case. The committed files must be the
//! generator's output byte for byte, with no case missing and no stale
//! `gen_` file, so a hand edit or a changed definition reds here until the
//! files are regenerated.

use std::path::{Path, PathBuf};

use reify_spec_conformance::generated::{self, GenDriftKind, REGENERATE};
use reify_spec_conformance::layout::{FIXTURES_DIR, Layout};

/// Read from the run-time `CARGO_MANIFEST_DIR`, never baked with a
/// compile-time macro (adoption-ratchet row `test-path-baked-at-compile-time`).
fn repo_root() -> PathBuf {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .filter(|v| !v.is_empty())
        .expect("CARGO_MANIFEST_DIR is set at run time by cargo test / nextest");
    PathBuf::from(dir).join("../..")
}

#[test]
fn the_committed_generated_fixtures_are_the_generators_output() {
    let drift = generated::check(&Layout::for_repo(&repo_root()));
    let lines: Vec<String> = drift.iter().map(ToString::to_string).collect();
    assert!(
        drift.is_empty(),
        "{} generated fixture(s) drifted:\n{}\nregenerate with `{REGENERATE}`",
        drift.len(),
        lines.join("\n")
    );
    assert!(
        REGENERATE.contains("--bin spec-conformance-fixture-gen -- --write"),
        "{REGENERATE}"
    );
}

fn section_dir(root: &Path) -> PathBuf {
    root.join(FIXTURES_DIR).join("9.2")
}

/// The gate is not vacuous: over a temp tree it names a missing case, a
/// hand-edited case and a stale `gen_` file, and it leaves a hand-written
/// fixture alone.
#[test]
fn the_drift_gate_names_missing_differing_and_stale_files() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::for_repo(dir.path());
    let written = generated::write(&layout).expect("the generator writes a temp tree");
    let all = generated::cases();
    assert_eq!(written, all.len());
    assert!(
        generated::check(&layout).is_empty(),
        "fresh output is clean"
    );

    let section = section_dir(dir.path());
    std::fs::write(section.join("hand_written.ri"), "// not generated\n").unwrap();
    assert!(
        generated::check(&layout).is_empty(),
        "a fixture without the gen_ prefix is not the generator's"
    );

    let missing = all[0].rel_path();
    let edited = all[1].rel_path();
    std::fs::remove_file(dir.path().join(&missing)).unwrap();
    let edited_path = dir.path().join(&edited);
    let mut text = std::fs::read_to_string(&edited_path).unwrap();
    text.push_str("// a hand edit\n");
    std::fs::write(&edited_path, text).unwrap();
    let stale = format!("{FIXTURES_DIR}/9.2/gen_no_such_case.ri");
    let stale_path = dir.path().join(&stale);
    std::fs::write(&stale_path, "// stale\n").unwrap();

    let mut drift: Vec<(String, GenDriftKind)> = generated::check(&layout)
        .into_iter()
        .map(|d| (d.path, d.kind))
        .collect();
    drift.sort();
    let mut expected = vec![
        (missing, GenDriftKind::Missing),
        (edited, GenDriftKind::Differs),
        (stale, GenDriftKind::Stale),
    ];
    expected.sort();
    assert_eq!(drift, expected);

    // --write repairs all three and keeps the hand-written fixture.
    generated::write(&layout).expect("rewrite");
    assert!(generated::check(&layout).is_empty());
    assert!(section.join("hand_written.ri").exists());
    assert!(!stale_path.exists(), "--write removes a stale gen_ file");
}
