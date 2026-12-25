//! How each constraint of a table is evaluated (PRD 5.4): by the constraint
//! kind from its unit, by the forall-block or forall-values kind from its
//! body, or by no kind, answering a failure; and the guard tests it is
//! declared under. The instance declares its constraints by these rules, and
//! its problem records each constraint's formula by the same ones
//! ([`crate::problem_formulas`]), so the two cannot disagree on which unit a
//! constraint runs.

use reify_eval_core::{Declaration, InputKey};
use reify_eval_source::{Member, MemberTable, SearchReads};

use crate::constraint_form::{ConstraintForm, collection_at};
use crate::declarations::{self, CollectionAt, ConstraintSource, UnitPlace};
use crate::failure::InstanceFailure;
use crate::guards::GuardTest;
use crate::kind_ids;
use crate::member_evaluation::{no_kind_supplied, written_with_no_unit};
use crate::member_kinds::MemberKinds;
use crate::placement::{Placement, each_member};
use crate::table_site::TableSite;

/// A constraint, and the guard cells it is declared under.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredConstraint {
    pub(crate) evaluated_by: ConstraintEvaluation,
    pub(crate) guards: Vec<GuardTest>,
}

/// How a constraint is evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ConstraintEvaluation {
    /// By the constraint kind, from `source`.
    Constraint(ConstraintSource),
    /// By the forall-block kind, from the body `body` names, over the
    /// collection at `over`.
    ForallBlock {
        body: ConstraintSource,
        over: CollectionAt,
    },
    /// By the forall-values kind, from the body `body` names, over the
    /// values of the unit at `values`.
    ForallValues {
        body: ConstraintSource,
        values: InputKey,
    },
    /// By no kind: the constraint answers this failure.
    Failure(InstanceFailure),
}

impl ConstraintEvaluation {
    /// Whether a constraint evaluated so is a forall block, which gives no
    /// verdict of its own and declares a `summary`.
    pub(crate) fn is_a_forall_block(&self) -> bool {
        match self {
            ConstraintEvaluation::ForallBlock { .. }
            | ConstraintEvaluation::ForallValues { .. } => true,
            ConstraintEvaluation::Constraint(_) | ConstraintEvaluation::Failure(_) => false,
        }
    }

    /// The constraint evaluated so, declared at `place`.
    pub(crate) fn declaration(&self, place: &UnitPlace<'_>) -> Declaration {
        match self {
            ConstraintEvaluation::Constraint(source) => declarations::constraint(source, place),
            ConstraintEvaluation::ForallBlock { body, over } => {
                declarations::forall_block(body, over, place)
            }
            ConstraintEvaluation::ForallValues { body, values } => {
                declarations::forall_values(body, values, place)
            }
            ConstraintEvaluation::Failure(failure) => declarations::unsupplied(failure),
        }
    }
}

/// How each member of `table`, written at `site`, that gives a verdict is
/// evaluated, in table order: the instance's `/constraint[k]`, or, written
/// in braces, `/braces/constraint[k]` (PRD 5.3). `k` is its position among
/// them, the members inside branches included, so the members inherited
/// from traits come first, as the member table lists them; a forall block
/// is numbered among them. Each is declared under its guard tests and
/// keeps its `k` whatever it answers, so a later kind numbers nothing
/// anew.
pub(crate) fn declared_constraints(
    table: &MemberTable,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
) -> Vec<DeclaredConstraint> {
    let mut constraints = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            if member.kind.gives_verdict() {
                constraints.push(DeclaredConstraint {
                    evaluated_by: constraint_evaluation(member, member_kinds, site, table.search()),
                    guards: placement.under(site, member.guard),
                });
            }
        },
    );
    constraints
}

/// How the constraint `member`, written at `site`, is evaluated: by the
/// constraint kind where its row gives that kind and it
/// has a unit; where its row gives the forall-block kind and it has a unit,
/// by what it is written as ([`ConstraintForm`]): by that kind when it
/// ranges over a collection path, below the instance or, written in
/// braces, below the writer ([`collection_at`]), and by the forall-values
/// kind when it ranges over the values of a unit, a range of `Int` or a
/// list. Otherwise, as where its row is empty or it has no unit, it answers
/// no-kind-supplied; but a constraint written in braces with no unit
/// answers the failure naming what was written with none.
fn constraint_evaluation(
    member: &Member,
    member_kinds: &MemberKinds,
    site: TableSite<'_>,
    search: &SearchReads,
) -> ConstraintEvaluation {
    match (member_kinds.recipe(member.kind), member.unit) {
        (Some(kind), Some(unit)) if kind == kind_ids::CONSTRAINT => {
            ConstraintEvaluation::Constraint(site.constraint(unit, search))
        }
        (Some(kind), None) if kind == kind_ids::CONSTRAINT && site.in_braces() => {
            ConstraintEvaluation::Failure(written_with_no_unit())
        }
        (Some(kind), Some(unit)) if kind == kind_ids::FORALL_BLOCK => {
            match ConstraintForm::of(member) {
                ConstraintForm::OverValues(values) => ConstraintEvaluation::ForallValues {
                    body: site.constraint(unit, search),
                    values: site.unit(values),
                },
                ConstraintForm::OverCollection(Some((root, steps))) => {
                    match collection_at(root, steps) {
                        Some(over) => ConstraintEvaluation::ForallBlock {
                            body: site.constraint(unit, search),
                            over,
                        },
                        None => ConstraintEvaluation::Failure(no_kind_supplied(member)),
                    }
                }
                ConstraintForm::OverCollection(None) | ConstraintForm::Verdict => {
                    ConstraintEvaluation::Failure(no_kind_supplied(member))
                }
            }
        }
        _ => ConstraintEvaluation::Failure(no_kind_supplied(member)),
    }
}
