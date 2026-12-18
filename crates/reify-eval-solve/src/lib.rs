//! The solve kinds of the new evaluation core: docs/prds/solve-on-the-core.md.
//!
//! As section 5.1 places them, this crate holds the kinds of a solve, the
//! searches' drivers and what chooses among candidates. It reaches the
//! instance crate only through that crate's public solve seam (its
//! `before_trial` and `trial_walk` modules, the data a solve answers, and
//! the host's registration), and the instance crate does not depend on it
//! but as a dev-dependency, so that its corpus runner can register these
//! kinds.
//!
//! Leaf β (#11835) supplies one kind, at `solves`, which answers the
//! failure "not built yet" naming the leaf that builds the solve, ε₂
//! (#11840).

mod core_seam;
mod solves;

use reify_eval_core::Kind;
use reify_eval_instances::{MemberKinds, Registration};

use crate::solves::SolvesKind;

/// `registration` with this crate's kinds too.
pub fn kinds(registration: Registration) -> Registration {
    registration.kind::<SolvesKind>()
}

/// `kinds` with this crate's kind at every instance's `solves`.
pub fn with_solves(kinds: MemberKinds) -> MemberKinds {
    kinds.with_solves(SolvesKind::ID)
}
