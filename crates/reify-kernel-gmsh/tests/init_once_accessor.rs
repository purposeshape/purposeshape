//! `init::init_attempted_in_this_process` reports whether this process has
//! attempted libgmsh's initialisation, and `init::try_ensure_initialized` is
//! the fallible entry that attempts it.
//!
//! Lives in its OWN integration-test binary, holding exactly one test: the
//! accessor's first answer must come from a process in which nothing has
//! initialised gmsh yet. Initialisation is process-wide and sticky, so a
//! sibling test in the same binary, in any order, would make the first
//! assertion below pass or fail by scheduling.

use reify_kernel_gmsh::{ffi, init};

#[test]
fn the_accessor_turns_true_once_the_fallible_entry_has_initialised_gmsh() {
    assert!(
        !init::init_attempted_in_this_process(),
        "nothing in this process has called gmsh yet"
    );

    let _guard = init::lock().expect("gmsh lock");
    init::try_ensure_initialized().expect("the first initialisation succeeds");
    assert!(init::init_attempted_in_this_process());
    init::try_ensure_initialized().expect("a second call answers the cached outcome");
    assert!(init::init_attempted_in_this_process());

    assert_eq!(
        ffi::option_get_number("General.Terminal").expect("read General.Terminal"),
        0.0,
        "the initialiser leaves General.Terminal at the crate's resting value"
    );
}
