//! The purpose instances an instance applies (PRD 5.4): one at
//! `/purpose[k]` per `purpose Name(args)` line of its definition's own
//! table, never its braces', numbered by its position among them in table
//! order, the lines inside branches included, so each keeps its `k`
//! whatever its guards hold.
//!
//! A purpose instance is the instance kind over its purpose's table,
//! declared under the guards its line is written under. Its applier writes
//! its value arguments, as a sub's declarer writes a sub's, and binds each
//! subject to the place below the applier its line names
//! ([`declarations::purpose_instance`]). It answers no-kind-supplied
//! instead: under a guard, at or below an alternative (θ₂, #10648); where
//! the row of its kind is empty, its purpose did not resolve, or a
//! subject's place has a step no kind declares; and, naming an unlisted
//! unknown, where a value argument is written `auto`, which the applier's
//! `problem` refuses too (`UnlistedUnknown::PurposeArgument`).

use reify_core::PathName;
use reify_eval_core::{Declaration, Step};
use reify_eval_source::{Member, MemberKind, MemberTable};

use crate::declarations::{self, PurposeInstantiation};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::guards::GuardTest;
use crate::kind_ids;
use crate::member_kinds::MemberKinds;
use crate::placement::{Placement, each_member};
use crate::step_map;
use crate::table_site::TableSite;
use crate::written_arguments::{WrittenArguments, WrittenFor};

/// A purpose instance, how it is evaluated, and the guard cells it is
/// declared under, outermost first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredPurpose {
    evaluated_by: PurposeEvaluation,
    guards: Vec<GuardTest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum PurposeEvaluation {
    /// By the instance kind, instantiating as this says.
    Instance(PurposeInstantiation),
    /// By no kind: the purpose instance answers this failure.
    Failure(InstanceFailure),
}

/// The purpose instance of each application `table`, written at `site`,
/// holds, in table order; none in braces, which cannot hold one.
pub(crate) fn declared(
    table: &MemberTable,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> Vec<DeclaredPurpose> {
    if site.in_braces() {
        return Vec::new();
    }
    let mut purposes = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            if member.kind != MemberKind::AppliedPurpose {
                return;
            }
            purposes.push(DeclaredPurpose {
                evaluated_by: evaluation(member, placement, member_kinds, site),
                guards: placement.under(site, member.guard),
            });
        },
    );
    purposes
}

/// How the application `member`, written at `site` and `placement`, is
/// evaluated.
fn evaluation(
    member: &Member,
    placement: &Placement,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> PurposeEvaluation {
    let no_kind_supplied = |under_guard| {
        PurposeEvaluation::Failure(InstanceFailure::NoKindSupplied {
            member: member.kind,
            under_guard,
        })
    };
    if placement.in_alternative {
        return no_kind_supplied(true);
    }
    let (Some(kind_ids::INSTANCE), Some(applied)) =
        (member_kinds.recipe(member.kind), &member.applied)
    else {
        return no_kind_supplied(false);
    };
    if member.arguments.iter().any(|argument| argument.unknown) {
        return PurposeEvaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::Unknown));
    }
    let subjects = applied
        .subjects
        .iter()
        .map(|(name, steps)| Some((name.clone(), step_map::core_steps(steps).ok()?)))
        .collect::<Option<Vec<_>>>();
    let Some(subjects) = subjects else {
        return no_kind_supplied(false);
    };
    PurposeEvaluation::Instance(PurposeInstantiation {
        definition: applied.purpose.clone(),
        arguments: application_arguments(site, member, applied.purpose.name()),
        subjects,
    })
}

/// The value arguments `site`'s owner wrote on the application `member` of
/// the purpose `purpose`. A line names no member, and the arguments keep
/// none: none is `auto`, which `evaluation` refuses first, and rule F
/// anchors no constructor `auto` in an application's arguments
/// (reify-eval-source's `auto_anchors`), so `WrittenArguments::new` drops
/// the purpose's name given in the member's place, until #11666 gives
/// `WrittenArguments` a constructor for an application.
///
/// # Panics
///
/// If an argument writes an anchored constructor `auto`, whose site needs
/// the member written for.
fn application_arguments(
    site: TableSite<'_>,
    member: &Member,
    purpose: &PathName,
) -> WrittenArguments {
    assert!(
        member
            .arguments
            .iter()
            .all(|argument| !argument.unknown && argument.constructor_autos.is_empty()),
        "an application's arguments name no unknown with a site: {:?}",
        member.arguments
    );
    let unnamed = WrittenFor {
        member: purpose.clone(),
        key: None,
    };
    WrittenArguments::new(site.owner().clone(), unnamed, member.arguments.clone())
}

/// The step of each of `purposes`, in order.
pub(crate) fn steps(purposes: &[DeclaredPurpose]) -> impl Iterator<Item = Step> + '_ {
    (0..purposes.len() as u64).map(step_map::purpose)
}

/// The purpose instance `k` of `purposes`, declared by an instance that is
/// a root or not, under its guards.
pub(crate) fn declaration(
    purposes: &[DeclaredPurpose],
    k: u64,
    at_root: bool,
) -> Option<Declaration> {
    let purpose = purposes.get(usize::try_from(k).ok()?)?;
    let declaration = match &purpose.evaluated_by {
        PurposeEvaluation::Instance(instantiation) => {
            declarations::purpose_instance(instantiation, at_root)
        }
        PurposeEvaluation::Failure(failure) => declarations::unsupplied(failure),
    };
    Some(declarations::under_choice(
        declaration,
        std::slice::from_ref(&purpose.guards),
    ))
}
