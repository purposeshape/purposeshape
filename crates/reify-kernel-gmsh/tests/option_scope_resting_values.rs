//! Every option the crate's option scope restores rests, right after
//! initialisation, at exactly the value its table lists.
//!
//! The tables' values are gmsh's own defaults (and `General.Terminal = 0`,
//! which the initialiser sets), MEASURED rather than assumed. This binary
//! reads them from the shipped libgmsh, so a table entry that drifts from
//! the library, or a gmsh bump that changes a default, reds here rather
//! than as a scope that silently restores a value gmsh never had.
//!
//! Lives in its OWN integration-test binary, holding exactly one test: the
//! read must come before any scope or writer in this process has touched the
//! table, which a sibling test in the same binary could do in any order.

use reify_kernel_gmsh::option_scope::{GMSH_SIZE_OPTION_DEFAULTS, SEQUENCE_OPTION_RESTING_VALUES};
use reify_kernel_gmsh::{ffi, init};

#[test]
fn every_scoped_option_reads_its_listed_resting_value_right_after_initialisation() {
    let _guard = init::lock().expect("gmsh lock");
    init::try_ensure_initialized().expect("gmsh initialises");
    for (option, resting) in GMSH_SIZE_OPTION_DEFAULTS
        .into_iter()
        .chain(SEQUENCE_OPTION_RESTING_VALUES)
    {
        let observed = ffi::option_get_number(option)
            .unwrap_or_else(|e| panic!("ffi::option_get_number({option}) failed: {e:?}"));
        assert_eq!(
            observed, resting,
            "{option} reads {observed} right after initialisation, but the option scope's \
             table rests it at {resting}"
        );
    }
}
