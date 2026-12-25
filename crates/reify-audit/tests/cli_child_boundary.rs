//! A cli child module imports a lower sibling or a crate-level module, never
//! its parent.
//!
//! src/cli.rs is the entry (`run`, `ExitClass`) and the only file that calls
//! into all four children: the argument parser, the detector table, the
//! dispatcher and the process seams. The detector table and the seams are
//! leaves; the argument parser reads the detector table, and the dispatcher
//! reads the detector table and the seams' line writer.
//! This test reads each child of src/cli/ through the crate's test-region
//! mask, by the check tests/common/child_boundary.rs shares: outside a
//! `#[cfg(test)]` item a child's code may write `super::<sibling>::` only for
//! a sibling its row of [`LOWER_SIBLINGS`] names, and never `crate::cli`.
//! scripts/assert-module-scc.py measures only top-level modules, so it cannot
//! see a child reaching back.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

/// The cli children, by path under src/cli/, that this test must read for it
/// to cover the partition.
const CHILDREN: &[&str] = &["args.rs", "detectors.rs", "dispatch.rs", "seams.rs"];

/// The lower siblings each cli child may import, by path under src/cli/. A
/// child with no row imports none: detectors and seams are leaves, so no
/// sibling cycle can form without an edit here.
const LOWER_SIBLINGS: &[(&str, &[&str])] = &[
    ("args.rs", &["detectors"]),
    ("dispatch.rs", &["detectors", "seams"]),
];

#[test]
fn no_cli_child_reaches_its_parent_or_an_unlisted_sibling_outside_its_test_module() {
    let offenders = child_boundary::child_offenders(
        &test_package::manifest_dir().join("src"),
        "cli",
        CHILDREN,
        LOWER_SIBLINGS,
    );
    assert!(
        offenders.is_empty(),
        "a cli child imports a lower sibling (as LOWER_SIBLINGS allows) or a crate-level \
         module, never its parent cli; move what it needs into a lower sibling (adding its \
         row to LOWER_SIBLINGS), or have the parent pass it down as an argument:\n  {}",
        offenders.join("\n  "),
    );
}
