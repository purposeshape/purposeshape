//! The runner's geometry host (docs/prds/geometry-on-the-core.md 5.1): the
//! one function that fills the kernel slot of the table of member kinds
//! and adds the program's OCCT to the host's registration, so every entry
//! and scenario runs on one host ([`crate::solving::host_and_kinds`]).

use reify_eval_instances::{MemberKinds, Registration};

/// `registration` and `kinds` with the kernel kinds the runner supplies.
/// Geometry leaf γ (#12296) supplies none: the kernel slot stays empty, so
/// a geometry member answers its description and its `brep`, `mesh` and
/// every geometry call answer `no-kind-supplied` (scenario G8). Leaf ε
/// (#12298) fills the slot here and adds the program's OCCT.
pub fn with_kernel(registration: Registration, kinds: MemberKinds) -> (Registration, MemberKinds) {
    (registration, kinds)
}
