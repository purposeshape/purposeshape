//! The placements an instance's subs are written with (PRD 5.2): one cell
//! at `/at[name]` per single sub of its definition's own table written
//! with `at`, never its braces', present under that sub's guards. A pose
//! is a cell of the pose's unit, read at the instance, so it answers what
//! a `let` of the same expression answers; rule F anchors no constructor
//! `auto` in it. A sub placed `at auto` reads the instance's own unknown
//! at `/auto[name/at]` ([`crate::argument_unknowns`] lists it).
//!
//! A placement answers no-kind-supplied instead at or below an
//! alternative (θ₂, #10648), and, under rule E, where its name is placed
//! by more than one declaration and any is guarded; otherwise the last
//! declaration placing a name decides.

use reify_core::PathName;
use reify_eval_core::{Declaration, Step};
use reify_eval_source::{At, MemberKind, MemberTable};

use crate::auto_sites::AutosAt;
use crate::declarations::{self, CellSource, UnitPlace};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::placement::{Placement, each_member};
use crate::step_map;
use crate::table_site::TableSite;

/// The placement of the sub `sub`, how it is evaluated, and the guard
/// cells it is declared under, outermost first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredAt {
    sub: PathName,
    evaluated_by: AtEvaluation,
    guards: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum AtEvaluation {
    /// By the cell kind, from this.
    Cell(Box<CellSource>),
    /// By no kind: the placement answers this failure.
    Failure(InstanceFailure),
}

/// The placement of each single sub `table`, written at `site`, places,
/// one per name, in the order the names are first placed; none in braces.
pub(crate) fn declared(table: &MemberTable, site: TableSite<'_>) -> Vec<DeclaredAt> {
    if site.in_braces() {
        return Vec::new();
    }
    let mut written: Vec<(DeclaredAt, bool)> = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            let (Some(sub), Some(at)) = (&member.name, member.at) else {
                return;
            };
            let evaluated_by = match at {
                _ if placement.in_alternative => no_kind_supplied(true),
                At::Pose(Some(unit)) => AtEvaluation::Cell(Box::new(site.cell(unit, None))),
                At::Pose(None) => {
                    AtEvaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::WrittenWithNoUnit))
                }
                At::Auto => AtEvaluation::Cell(Box::new(CellSource::OwnUnknown {
                    site: AutosAt::placement_of(sub),
                })),
            };
            let declared = DeclaredAt {
                sub: sub.clone(),
                evaluated_by,
                guards: placement.under(site, member.guard),
            };
            written.push((declared, placement.is_guarded(member)));
        },
    );
    one_per_name(written)
}

/// Of `written`, each placement with whether it is guarded, one per name:
/// a name placed once keeps its placement; one placed more than once
/// answers no-kind-supplied under a guard where any is guarded, else the
/// last decides.
fn one_per_name(written: Vec<(DeclaredAt, bool)>) -> Vec<DeclaredAt> {
    let mut placed: Vec<DeclaredAt> = Vec::new();
    for (index, (declared, _)) in written.iter().enumerate() {
        if placed.iter().any(|at| at.sub == declared.sub) {
            continue;
        }
        let of_name: Vec<&(DeclaredAt, bool)> = written[index..]
            .iter()
            .filter(|(at, _)| at.sub == declared.sub)
            .collect();
        let decided = match of_name.as_slice() {
            [(only, _)] => only.clone(),
            several if several.iter().any(|(_, guarded)| *guarded) => DeclaredAt {
                sub: declared.sub.clone(),
                evaluated_by: no_kind_supplied(true),
                guards: Vec::new(),
            },
            several => {
                let (last, _) = several.last().expect("a name placed has a placement");
                DeclaredAt {
                    guards: Vec::new(),
                    ..last.clone()
                }
            }
        };
        placed.push(decided);
    }
    placed
}

fn no_kind_supplied(under_guard: bool) -> AtEvaluation {
    AtEvaluation::Failure(InstanceFailure::NoKindSupplied {
        member: MemberKind::Sub,
        under_guard,
    })
}

/// The step of each of `ats`, in order.
pub(crate) fn steps(ats: &[DeclaredAt]) -> impl Iterator<Item = Step> + '_ {
    ats.iter().map(|at| step_map::at(&at.sub))
}

/// The placement of the sub `sub` among `ats`, at `place`, under its
/// guards.
pub(crate) fn declaration(
    ats: &[DeclaredAt],
    sub: &PathName,
    place: &UnitPlace<'_>,
) -> Option<Declaration> {
    let at = ats.iter().find(|at| at.sub == *sub)?;
    let declaration = match &at.evaluated_by {
        AtEvaluation::Cell(source) => declarations::cell(source, place),
        AtEvaluation::Failure(failure) => declarations::unsupplied(failure),
    };
    Some(declarations::under_guards(declaration, &at.guards))
}
