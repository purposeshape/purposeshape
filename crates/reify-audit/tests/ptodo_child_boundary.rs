//! A ptodo child module imports downward, never its parent.
//!
//! The `ptodo-child-parent-reach` row of tests/infra/adoption-ratchet.manifest
//! is line-based, so it exempts every indented `use super::*` / `use
//! super::{…}` to keep a child's own test module legal, and with it the same
//! import inside a production fn or a non-test inline `mod`. This test reads
//! each child through the crate's test-region mask instead, by the check
//! tests/common/child_boundary.rs shares, so any `super::` or `crate::ptodo`
//! in code outside a `#[cfg(test)]` item reds.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

#[test]
fn no_ptodo_child_reaches_its_parent_outside_its_test_module() {
    let offenders = child_boundary::child_offenders(
        &test_package::manifest_dir().join("src"),
        "ptodo",
        &["g_allow.rs", "inverse.rs", "liveness.rs"],
        &[],
    );
    assert!(
        offenders.is_empty(),
        "a ptodo child must import downward (kind, task_rows, source_shape, scan_util, \
         the model facade), never its parent; move what it needs below ptodo instead:\n  {}",
        offenders.join("\n  "),
    );
}

/// The indented imports the manifest row cannot see are flagged outside a test
/// module; a path spelled in a comment and a child's own test-module imports
/// are not.
#[test]
fn indented_parent_imports_outside_a_test_module_are_flagged() {
    let source = "\
use crate::kind::Kind;
/// See super::scan_file, as crate::ptodo::check does.
fn reach() {
    use super::{scan_file, LineClass};
    let _ = crate::ptodo::check;
}
mod helpers {
    pub(crate) use super::*;
}
#[cfg(test)]
mod tests {
    use super::*;
    use super::{reach};
}
";
    let flagged: Vec<usize> = child_boundary::parent_reaches_outside_tests(source, "ptodo", &[])
        .into_iter()
        .map(|(line, _)| line)
        .collect();
    assert_eq!(flagged, vec![4, 5, 8]);
}
