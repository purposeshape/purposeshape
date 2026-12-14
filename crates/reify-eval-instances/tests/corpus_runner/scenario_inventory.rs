//! Every scenario of docs/prds/instances-on-the-core.md section 10 has its
//! test: a `#[test] fn scenario_<id>` (or `scenario_<id>_<words>`) in one of
//! the crates that host them, found by name. Running each where it lives,
//! as the merge gate does, is what shows it passes; this only finds them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Section 10's scenario ids.
const SCENARIOS: [&str; 25] = [
    "c1", "c2", "c3", "c4", "c5", "c6", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9",
    "s10", "g1", "g2", "g3", "h1", "h2", "h3", "h4", "h5", "h6",
];

/// The crates the leaves wrote the scenarios in.
const HOSTING_CRATES: [&str; 4] = [
    "crates/reify-core",
    "crates/reify-compiler",
    "crates/reify-eval-source",
    "crates/reify-eval-instances",
];

#[test]
fn every_section_10_scenario_has_its_test() {
    let root = reify_test_support::workspace_root::workspace_root();
    let mut found: BTreeMap<&str, Vec<PathBuf>> = BTreeMap::new();
    for crate_dir in HOSTING_CRATES {
        for dir in ["src", "tests"] {
            for file in rust_files(&root.join(crate_dir).join(dir)) {
                let text = fs::read_to_string(&file)
                    .unwrap_or_else(|error| panic!("{} is readable: {error}", file.display()));
                if !text.contains("fn scenario_") {
                    continue;
                }
                let relative = file.strip_prefix(&root).unwrap_or(&file).to_path_buf();
                for id in SCENARIOS {
                    if declares_scenario_test(&text, id) {
                        found.entry(id).or_default().push(relative.clone());
                    }
                }
            }
        }
    }

    for id in SCENARIOS {
        let files: Vec<String> = found
            .get(id)
            .map(|files| {
                files
                    .iter()
                    .map(|file| file.display().to_string())
                    .collect()
            })
            .unwrap_or_default();
        println!("{id}: {}", files.join(", "));
    }
    let missing: Vec<&str> = SCENARIOS
        .into_iter()
        .filter(|id| !found.contains_key(id))
        .collect();
    assert!(
        missing.is_empty(),
        "{} scenarios of section 10 have no `#[test] fn scenario_<id>` in {}: {}",
        missing.len(),
        HOSTING_CRATES.join(", "),
        missing.join(", ")
    );
}

/// Every `.rs` file under `dir`, at any depth; none where `dir` is missing.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(listing) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for member in listing {
        let path = member
            .unwrap_or_else(|error| panic!("{} is listable: {error}", dir.display()))
            .path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files
}

/// Whether `text` declares a test function named `scenario_<id>` or
/// `scenario_<id>_<words>`.
fn declares_scenario_test(text: &str, id: &str) -> bool {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .iter()
        .enumerate()
        .any(|(at, line)| names_scenario(line, id) && is_test(&lines[..at]))
}

/// Whether `line` declares a function named `scenario_<id>` or
/// `scenario_<id>_<words>`; the `(` or `_` after the id keeps `s1` from
/// naming `s10`.
fn names_scenario(line: &str, id: &str) -> bool {
    let declaration = ["pub ", "async "].iter().fold(line, |rest, prefix| {
        rest.strip_prefix(prefix).unwrap_or(rest)
    });
    let Some(after) = declaration
        .strip_prefix("fn scenario_")
        .and_then(|rest| rest.strip_prefix(id))
    else {
        return false;
    };
    after.starts_with('(') || after.starts_with('_')
}

/// Whether the attributes directly above a function, `above` ending where
/// its declaration starts, include `#[test]`; doc lines among them are
/// skipped.
fn is_test(above: &[&str]) -> bool {
    above
        .iter()
        .rev()
        .take_while(|line| line.starts_with("#[") || line.starts_with("///"))
        .any(|line| *line == "#[test]")
}

#[test]
fn a_scenario_test_is_found_by_its_id_and_a_helper_is_not() {
    let text = "#[test]\n/// S10.\nfn scenario_s10() {}\n\
                #[test]\n#[ignore = \"x\"]\nfn scenario_c4_kept_guards() {}\n\
                fn scenario_sources() {}\n\
                mod tests {\n    #[test]\n    pub fn scenario_g2() {}\n}\n";
    assert!(declares_scenario_test(text, "s10"));
    assert!(!declares_scenario_test(text, "s1"));
    assert!(declares_scenario_test(text, "c4"));
    assert!(declares_scenario_test(text, "g2"));
    assert!(!declares_scenario_test("fn scenario_h1() {}\n", "h1"));
    assert!(!declares_scenario_test(text, "s"));
}
