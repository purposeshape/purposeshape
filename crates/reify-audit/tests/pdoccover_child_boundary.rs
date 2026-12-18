//! A PDOCCOVER child module imports a lower sibling or a crate-level module,
//! never its parent.
//!
//! The `pdoccover-child-parent-reach` row of tests/infra/adoption-ratchet.manifest
//! is line-based, so it exempts every indented `use super::*` to keep a
//! child's own test module legal, and with it the same import inside a
//! production fn. This test reads each child of src/pdoccover/ through the
//! crate's test-region mask, by the check tests/common/child_boundary.rs
//! shares: outside a `#[cfg(test)]` item a child's code may write
//! `super::<sibling>::` only for a sibling its row of [`LOWER_SIBLINGS`]
//! names, and never a `crate::` path to the parent.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

/// The PDOCCOVER children, by path under src/pdoccover/, that this test must
/// read for it to cover the partition.
const CHILDREN: &[&str] = &["oracle.rs", "registry.rs"];

/// The lower siblings each PDOCCOVER child may import, by path under
/// src/pdoccover/. A child with no row imports none: registry is a leaf, so no
/// sibling cycle can form without an edit here.
const LOWER_SIBLINGS: &[(&str, &[&str])] = &[("oracle.rs", &["registry"])];

#[test]
fn no_pdoccover_child_reaches_its_parent_outside_its_test_module() {
    let offenders = child_boundary::child_offenders(
        &test_package::manifest_dir().join("src"),
        "pdoccover",
        CHILDREN,
        LOWER_SIBLINGS,
    );
    assert!(
        offenders.is_empty(),
        "a PDOCCOVER child imports a lower sibling (as LOWER_SIBLINGS allows) or a \
         crate-level module, never its parent pdoccover; move what it needs into registry \
         or below, or have the entry pass it down as an argument:\n  {}",
        offenders.join("\n  "),
    );
}

/// The allowed registry import passes; a parent item, a sibling-name prefix,
/// a brace import hiding the sibling and an absolute parent path are flagged;
/// a path spelled only in a comment and the test module's import are not.
#[test]
fn registry_import_passes_and_parent_reaches_are_flagged() {
    let source = "\
use super::registry::quoted_tokens;
use super::check;
use super::registry_view::RegistryView;
/// Mirrors super::fabrication_findings, as crate::pdoccover::check does.
fn reach() {
    use super::{registry::ALLOW_TOKEN};
    let _ = crate::pdoccover::check;
    let _ = 1; // see super::check
}
#[cfg(test)]
mod tests {
    use super::*;
}
";
    let flagged: Vec<usize> =
        child_boundary::parent_reaches_outside_tests(source, "pdoccover", &["registry"])
            .into_iter()
            .map(|(line, _)| line)
            .collect();
    assert_eq!(flagged, vec![2, 3, 6, 7]);
}
