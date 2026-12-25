//! The placements an instance's subs are written with (PRD 5.2): one cell
//! at `/at[name]` per single sub of its definition's own table written
//! with `at`, never its braces', present under that sub's guards. A pose
//! is a cell of the pose's unit, read at the instance, so it answers what
//! a `let` of the same expression answers; rule F anchors no constructor
//! `auto` in it. A sub placed `at auto` reads the instance's own unknown
//! at `/auto[name/at]` ([`crate::argument_unknowns`] lists it).
//!
//! A placement is declared under the choice of every declaration of its
//! sub's name ([`crate::name_declarations`]), so it is absent, blocked or
//! ambiguous exactly as the sub is. A name with one declaration is placed
//! as that declaration writes. Several declarations of a sub, any written
//! with `at`, are not built: their placements, and their `at auto`
//! unknowns, would collide at one step, so the placement answers that it
//! is not built.

use reify_core::PathName;
use reify_eval_core::{Declaration, Step};
use reify_eval_source::{At, MemberTable};

use crate::auto_sites::AutosAt;
use crate::declarations::{self, CellSource, UnitPlace};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::guards::GuardTest;
use crate::name_declarations::{self, Declarations};
use crate::step_map;
use crate::table_site::TableSite;

/// The placement of the sub `sub`, how it is evaluated, and the guard
/// tests of each declaration of its name, outermost first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredAt {
    sub: PathName,
    evaluated_by: AtEvaluation,
    guards: Vec<Vec<GuardTest>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum AtEvaluation {
    /// By the cell kind, from this.
    Cell(Box<CellSource>),
    /// By no kind: the placement answers this failure.
    Failure(InstanceFailure),
}

/// The placement of each single sub `table`, written at `site`, places,
/// one per name, in the order of each name's first declaration; none in
/// braces.
pub(crate) fn declared(table: &MemberTable, site: TableSite<'_>) -> Vec<DeclaredAt> {
    if site.in_braces() {
        return Vec::new();
    }
    name_declarations::of_table(table, site)
        .iter()
        .filter_map(|written| placed(written, site))
        .collect()
}

/// The placement of the name `written` declares, written at `site`, where
/// any of its declarations is written with `at`: one declaration placed as
/// it writes, several not built.
fn placed(written: &Declarations<'_>, site: TableSite<'_>) -> Option<DeclaredAt> {
    let declarations = &written.declarations;
    let evaluated_by = match declarations.as_slice() {
        [(member, _)] => match member.at.as_ref()? {
            At::Pose(Some(unit)) => AtEvaluation::Cell(Box::new(site.cell(*unit, None))),
            At::Pose(None) => {
                AtEvaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::WrittenWithNoUnit))
            }
            At::Auto(_) => AtEvaluation::Cell(Box::new(CellSource::OwnUnknown {
                site: AutosAt::placement_of(&written.name),
            })),
        },
        several if several.iter().any(|(member, _)| member.at.is_some()) => {
            assert!(
                !name_declarations::is_built(several),
                "is_built: several declarations of a sub, one written with `at`, are not built"
            );
            AtEvaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations))
        }
        _ => return None,
    };
    Some(DeclaredAt {
        sub: written.name.clone(),
        evaluated_by,
        guards: name_declarations::guard_tests(declarations, site),
    })
}

/// Whether the sub `sub` is written with `at` among `ats`, so has a
/// placement cell.
pub(crate) fn places(ats: &[DeclaredAt], sub: &PathName) -> bool {
    ats.iter().any(|at| at.sub == *sub)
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
    Some(declarations::under_choice(declaration, &at.guards))
}
