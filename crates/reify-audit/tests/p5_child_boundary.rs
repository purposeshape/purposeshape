//! A P5 child module imports a lower sibling or a crate-level module, never
//! its parent.
//!
//! The `p5-child-parent-reach` row of tests/infra/adoption-ratchet.manifest
//! is line-based, so it exempts every indented `use super::*` to keep a
//! child's own test module legal, and with it the same import inside a
//! production fn. This test reads each child of src/p5_phantom_done/ through
//! the crate's test-region mask, by the check tests/common/child_boundary.rs
//! shares: outside a `#[cfg(test)]` item a child's code may write
//! `super::<sibling>::` only for a sibling its row of [`LOWER_SIBLINGS`]
//! names, and never `crate::p5_phantom_done`.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

/// The P5 children, by path under src/p5_phantom_done/, that this test must
/// read for it to cover the partition.
const CHILDREN: &[&str] = &[
    "tests_assert_empty.rs",
    "live_path.rs",
    "gitignore.rs",
    "corroboration.rs",
    "pre_done.rs",
];

/// The lower siblings each P5 child may import, by path under
/// src/p5_phantom_done/. A child with no row imports none: corroboration,
/// gitignore, tests_assert_empty and live_path are leaves, so no sibling cycle
/// can form without an edit here.
const LOWER_SIBLINGS: &[(&str, &[&str])] = &[("pre_done.rs", &["corroboration", "gitignore"])];

#[test]
fn no_p5_child_reaches_its_parent_outside_its_test_module() {
    let offenders = child_boundary::child_offenders(
        &test_package::manifest_dir().join("src"),
        "p5_phantom_done",
        CHILDREN,
        LOWER_SIBLINGS,
    );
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
/// and a sibling-name prefix are flagged; a path spelled in a comment and the
/// test module's import are not.
#[test]
fn lower_sibling_imports_pass_and_parent_reaches_are_flagged() {
    let source = "\
use super::corroboration::AncestryCache;
use super::gitignore::GitignoreProbe;
use super::SweepPrefetch;
use super::corroboration_cache::Memo;
/// Mirrors super::SweepPrefetch, as crate::p5_phantom_done::check does.
fn reach() {
    use super::{corroboration::MAIN_BASE};
    let _ = crate::p5_phantom_done::check; // and super::gitignore
    let _ = 1; // see super::SweepPrefetch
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
    assert_eq!(flagged, vec![2, 3, 4, 7, 8]);
}
