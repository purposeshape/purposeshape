//! The solve kinds of the new evaluation core: docs/prds/solve-on-the-core.md.
//!
//! As section 5.1 places them, this crate holds the kinds of a solve, the
//! searches' drivers and what chooses among candidates. It reaches the
//! instance crate only through that crate's public solve seam (its
//! `before_trial`, `planning_layout` and `trial_walk` modules, the data a
//! solve answers, and the host's registration), and the instance crate does
//! not depend on it but as a dev-dependency, so that its corpus runner can
//! register these kinds.
//!
//! Leaf δ (#11839) supplies four kinds ([`kind_ids`]): the planning node at
//! every instance's `solves`, which answers its unknowns' groups and
//! declares, for each group, its solve and report node, and for each
//! unknown its decision node; the solve, which answers "not built yet" for
//! a kind of problem not built yet, naming the leaf that builds it, and
//! otherwise runs its body with the reference over the listed candidates
//! (introduced by #11840, PRD 5.5); the decision node, which passes its
//! solve's decision on, or its failure; and the report node.
//!
//! The solver settings (PRD 5.10) are one table ([`Setting`]), each row
//! with today's value as its default; a load sets rows as snapshot inputs
//! ([`SettingInputs`]), and a solve reads only the rows its search reads,
//! the reference's being [`read_by_the_reference`].

mod acceptance;
mod answers;
mod before_first_trial;
mod best_points;
mod closeness;
mod core_seam;
mod decision;
pub mod kind_ids;
mod last_trial;
mod parts;
mod planning;
mod ranks;
mod reference;
mod reference_candidates;
mod report;
mod search;
mod setting_inputs;
mod setting_value;
mod settings;
mod si_number;
mod solve;
mod stated_tolerance;
mod stretch;
#[cfg(test)]
mod test_host;
mod trials;
mod unbuilt_kinds;

use reify_eval_instances::{MemberKinds, Registration};

pub use crate::reference_candidates::{ReferenceCandidates, Refused};
pub use crate::setting_inputs::{SettingInputs, SettingRefused};
pub use crate::setting_value::{RealRange, SettingValue};
pub use crate::settings::Setting;
pub use crate::stated_tolerance::stated_tolerance;

use crate::decision::DecisionKind;
use crate::planning::PlanningKind;
use crate::reference::Reference;
use crate::report::ReportKind;
use crate::search::Search;
use crate::solve::SolveKind;

/// `registration` with this crate's kinds too.
pub fn kinds(registration: Registration) -> Registration {
    kinds_with::<Reference>(registration)
}

/// `registration` with this crate's kinds too, the solve's candidates
/// proposed by the search `S` (the reference for [`kinds`], a stub for a
/// test), under the same kind ids.
pub(crate) fn kinds_with<S: Search>(registration: Registration) -> Registration {
    registration
        .kind::<PlanningKind>()
        .kind::<SolveKind<S>>()
        .kind::<DecisionKind>()
        .kind::<ReportKind>()
}

/// The rows of the settings table the reference reads, so that a loader
/// can tell a setting nothing reads.
// G-allow: the corpus runner's check that a setting given to a load is read asks it
pub fn read_by_the_reference() -> &'static [Setting] {
    <Reference as Search>::SETTINGS
}

/// `kinds` with this crate's planning node at every instance's `solves`.
pub fn with_solves(kinds: MemberKinds) -> MemberKinds {
    kinds.with_solves(kind_ids::PLANNING)
}
