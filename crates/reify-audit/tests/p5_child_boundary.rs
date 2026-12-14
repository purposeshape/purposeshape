//! A P5 child module imports a lower sibling or a crate-level module, never
//! its parent.
//!
//! The `p5-child-parent-reach` row of tests/infra/adoption-ratchet.manifest
//! is line-based, so it exempts every indented `use super::*` to keep a
//! child's own test module legal, and with it the same import inside a
//! production fn. This test reads each child of src/p5_phantom_done/ through
//! the crate's test-region mask, by the predicate tests/common/child_boundary.rs
//! shares: outside a `#[cfg(test)]` item a child may write `super::<sibling>::`
//! only for a sibling its row of [`LOWER_SIBLINGS`] names, and never
//! `crate::p5_phantom_done`.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

/// The lower siblings each P5 child may import, by file name. A child with no
/// row imports none: corroboration, gitignore, tests_assert_empty and
/// live_path are leaves, so no sibling cycle can form without an edit here.
const LOWER_SIBLINGS: &[(&str, &[&str])] = &[("pre_done.rs", &["corroboration", "gitignore"])];

/// The lower siblings the child file `file_name` may import.
fn lower_siblings_of(file_name: &str) -> &'static [&'static str] {
    LOWER_SIBLINGS
        .iter()
        .find(|(child, _)| *child == file_name)
        .map_or(&[], |(_, siblings)| siblings)
}

#[test]
fn no_p5_child_reaches_its_parent_outside_its_test_module() {
    let src = test_package::manifest_dir().join("src");
    let children = child_boundary::rust_files_under(&src.join("p5_phantom_done"));
    let names: Vec<String> = children
        .iter()
        .map(|path| path.strip_prefix(&src).unwrap().display().to_string())
        .collect();
    for expected in [
        "p5_phantom_done/tests_assert_empty.rs",
        "p5_phantom_done/live_path.rs",
        "p5_phantom_done/gitignore.rs",
        "p5_phantom_done/corroboration.rs",
        "p5_phantom_done/pre_done.rs",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "{expected} is not among the children read ({names:?}), \
             so this check no longer covers the P5 partition",
        );
    }

    let offenders: Vec<String> = children
        .iter()
        .zip(&names)
        .flat_map(|(path, name)| {
            let source = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let file_name = path.file_name().unwrap().to_string_lossy();
            child_boundary::parent_reaches_outside_tests(
                &source,
                "p5_phantom_done",
                lower_siblings_of(&file_name),
            )
            .into_iter()
            .map(|(line, text)| format!("{name}:{line}: {}", text.trim()))
            .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "a P5 child imports a lower sibling (as LOWER_SIBLINGS allows) or a crate-level \
         module, never its parent p5_phantom_done; move what it needs into a lower sibling, \
         or have the parent pass it down as an argument:\n  {}",
        offenders.join("\n  "),
    );
}

/// An allowed lower-sibling import passes; a sibling the child may not import,
/// a parent item, a brace import hiding the sibling, an absolute parent path
/// and a sibling-name prefix are flagged; the test module's import is not.
#[test]
fn lower_sibling_imports_pass_and_parent_reaches_are_flagged() {
    let source = "\
use super::corroboration::AncestryCache;
use super::gitignore::GitignoreProbe;
use super::SweepPrefetch;
use super::corroboration_cache::Memo;
fn reach() {
    use super::{corroboration::MAIN_BASE};
    let _ = crate::p5_phantom_done::check;
}
#[cfg(test)]
mod tests {
    use super::*;
}
";
    let flagged: Vec<usize> =
        child_boundary::parent_reaches_outside_tests(source, "p5_phantom_done", &["corroboration"])
            .into_iter()
            .map(|(line, _)| line)
            .collect();
    assert_eq!(flagged, vec![2, 3, 4, 6, 7]);
}
