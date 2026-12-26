//! A part's plain formulas as one flat problem (PRD solve-on-the-core 5.6,
//! leaf κ₁ #11846): for a part of a solve's own unknowns, the counting
//! constraints it reaches only through plain formulas, each reference
//! resolved to a place, which the existing solver pieces can take; each
//! counting constraint it reaches otherwise is left out, named with why.
//!
//! Built before the solve's first trial ([`of_part`]): after the first
//! trial a plain read is refused. A place is resolved by the binding
//! placement the cause follower uses (`cause_follow::placed`) from the
//! core ref the evaluator reads (`adapter::core_ref`), and what the part
//! can affect by the composition the walk uses (`part_reach`), so the flat
//! problem, the walk and the cause follower cannot disagree on what a
//! reference names or what counts. A part unknown is an auto; a place the
//! part cannot affect is a value; any other place is expanded through the
//! formula its instance's problem records ([`crate::formulas`]). The
//! constraint links the solve reads before its first trial are read alike
//! (`before_trial::link_presence`, which `group_links::read` calls): one
//! read absent ties nothing, and the engine does not enforce it, so it is
//! not one of the part's counting constraints.
//!
//! The problem it takes ([`FlatProblem`]) is in the shape the existing
//! solver pieces take (reify-constraints' `ProblemParts`), of types of
//! reify-ir and reify-core alone: this crate gains no dependency on the
//! solver.

mod assemble;
mod outcome;
mod reach;
mod resolve;

use reify_eval_core::Cx;

pub use outcome::{Flat, FlatFailed, FlatProblem, NotPlain, NotPlainBecause};

use crate::before_trial::{self, OwnProblem, OwnUnknown};
use crate::constraint_name::UnknownName;

/// The flat problem of the part `part` of the owner's unknowns, whose
/// problem is `owner`. To be called before the solve's first trial: every
/// read it makes is a plain read.
///
/// A part is as the solve forms it: its constraint links are read before
/// the first trial as the solve reads a group's
/// (`before_trial::link_presence`, which `group_links::read` calls), over
/// the part's unknowns, and a link read absent is neither taken nor left
/// out. A constraint that reaches an unknown of the owner outside the
/// part is left out (`NotPlainBecause::OtherUnknown`), never read as a
/// value.
// G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches build a part's flat problem with it: κ₂ #11847, λ #11848, ο #11855
pub async fn of_part(
    cx: &Cx,
    owner: &OwnProblem,
    part: &[OwnUnknown<'_>],
) -> Result<Flat, FlatFailed> {
    if let Some(untyped) = part.iter().find(|unknown| unknown.value_type().is_none()) {
        return Err(FlatFailed::Untyped {
            unknown: untyped.name(),
        });
    }
    let names: Vec<UnknownName> = part.iter().map(OwnUnknown::name).collect();
    let links = before_trial::link_presence(cx, owner, &names)
        .await
        .map_err(FlatFailed::Read)?;
    let resolved = resolve::Resolver::new(cx, owner, part, links)
        .resolved()
        .await?;
    assemble::assembled(cx, part, resolved).await
}
