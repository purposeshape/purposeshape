//! The seam between this crate's kinds and the core's body interface
//! (docs/prds/solve-on-the-core.md section 12.1, rule 9): the only file of
//! this crate that builds what a body returns (`Produced`, `Outcome`,
//! `Failure`) or calls the core. A core task that changes those types edits
//! this file, and the instance crate's own seams, only.
//!
//! What each helper promises:
//! - `not_built_yet`: the body, a solve, answers the failure "not built
//!   yet" for the kind of problem `unbuilt`, which names the task that
//!   builds it, described as the instance crate's `SolveFailure`, so that
//!   the host answers it as a solve's failure and the solve's unknowns
//!   answer it as their own (first used by β, #11835).

use reify_eval_core::{Description, Failure, KindId, Outcome, Produced, Value};
use reify_eval_instances::{SolveFailure, UnbuiltSolve};

pub(crate) fn not_built_yet<T: Value>(kind: KindId, unbuilt: UnbuiltSolve) -> Produced<T> {
    let failure = SolveFailure::NotBuiltYet { kind: unbuilt };
    Produced::Deterministic(Outcome::Failure(Failure::Described {
        kind,
        code: failure.code(),
        description: Description::of(failure.clone(), failure.content()),
    }))
}
