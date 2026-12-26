//! A pvac child module imports downward, never its parent.
//!
//! `pvac/declaration.rs` (the C1′ and C1′-2 literal grammar) is a leaf: it
//! reads one input and knows nothing of the check that settles it, so it
//! can be read on its own; what it shares with PDROP's reader lives below
//! both, in `crate::const_literal`. This test reads each child through the
//! crate's test-region mask, by the check tests/common/child_boundary.rs
//! shares, so any `super::` or `crate::pvac` in code outside a
//! `#[cfg(test)]` item reds, while a child's own test module may still
//! `use super::*`.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

#[test]
fn no_pvac_child_reaches_its_parent_outside_its_test_module() {
    let offenders = child_boundary::child_offenders(
        &test_package::manifest_dir().join("src"),
        "pvac",
        &["declaration.rs"],
        &[],
    );
    assert!(
        offenders.is_empty(),
        "a pvac child must import downward (const_literal), never its parent or a sibling; \
         move what it needs below pvac instead:\n  {}",
        offenders.join("\n  "),
    );
}
