//! A pdrop child module imports downward, never its parent.
//!
//! `pdrop/declaration.rs` (the C1 literal reader) and `pdrop/stdlib.rs` (the
//! stdlib `.ri` reader) are leaves: each reads one input and knows nothing of
//! the check that settles them, so each can be read on its own. This test
//! reads each child through the crate's test-region mask, by the check
//! tests/common/child_boundary.rs shares, so any `super::` or `crate::pdrop`
//! in code outside a `#[cfg(test)]` item reds, while a child's own test
//! module may still `use super::*`.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

#[test]
fn no_pdrop_child_reaches_its_parent_outside_its_test_module() {
    let offenders = child_boundary::child_offenders(
        &test_package::manifest_dir().join("src"),
        "pdrop",
        &["declaration.rs", "stdlib.rs"],
        &[],
    );
    assert!(
        offenders.is_empty(),
        "a pdrop child must import downward (source_shape, the reify_ast / reify_syntax \
         parser), never its parent or its sibling; move what it needs below pdrop instead:\n  {}",
        offenders.join("\n  "),
    );
}
