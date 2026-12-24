//! A jcodemunch_client child module imports a crate-level module, never a
//! sibling and never its parent.
//!
//! src/jcodemunch_client.rs is the transport (`JcodemunchClient`,
//! `RealJCodemunchOps`) and the only file that calls into the three
//! children: the MUNCH/1 codec, the wire adapters and the suppression
//! enrichment. Those three never call each other, so each is a leaf. This
//! test reads each child of src/jcodemunch_client/ through the crate's
//! test-region mask, by the check tests/common/child_boundary.rs shares:
//! outside a `#[cfg(test)]` item a child's code may write no `super::` at
//! all (so neither a sibling nor a parent item) and never
//! `crate::jcodemunch_client`. scripts/assert-module-scc.py measures only
//! top-level modules, so it cannot see a child reaching back.

#[path = "common/child_boundary.rs"]
mod child_boundary;

use reify_test_support::test_package;

/// The jcodemunch_client children, by path under src/jcodemunch_client/,
/// that this test must read for it to cover the partition.
const CHILDREN: &[&str] = &["codec.rs", "wire.rs", "enrich.rs"];

/// The lower siblings each child may import, by path under
/// src/jcodemunch_client/. Empty: all three children are leaves, so no
/// sibling edge, and with it no sibling cycle, can form without an edit here.
const LOWER_SIBLINGS: &[(&str, &[&str])] = &[];

#[test]
fn no_jcodemunch_client_child_reaches_a_sibling_or_its_parent_outside_its_test_module() {
    let offenders = child_boundary::child_offenders(
        &test_package::manifest_dir().join("src"),
        "jcodemunch_client",
        CHILDREN,
        LOWER_SIBLINGS,
    );
    assert!(
        offenders.is_empty(),
        "a jcodemunch_client child imports only crate-level modules, never a sibling \
         (all three are leaves) nor its parent jcodemunch_client; move what it needs \
         into a lower sibling (adding its row to LOWER_SIBLINGS), or have the parent \
         pass it down as an argument:\n  {}",
        offenders.join("\n  "),
    );
}
