//! Every declaration of each name of one table, in table order, each with
//! where it is written ([`Placement`]): what rule E reads to make one member
//! of a name however many times the name is declared (PRD 5.4). Names are
//! gathered in the order of their first declaration, the names inside a
//! group's branches included; a member with no name is no declaration.
//!
//! It also holds the one answer to whether the evaluation of a name with its
//! declarations is built ([`is_built`]), the names of a table it does not
//! build ([`unbuilt_names`]), and the guard tests its node chooses a
//! declaration by ([`guard_tests`]), so the instance, its problem, its
//! unknowns and its placement cells agree on them.

use std::collections::HashMap;

use reify_core::PathName;
use reify_eval_source::{DeclaredType, Member, MemberKind, MemberTable};

use crate::guards::GuardTest;
use crate::placement::{Placement, each_member};
use crate::table_site::TableSite;

/// Every declaration of one name, in table order, each with where it is
/// written.
pub(crate) struct Declarations<'t> {
    pub(crate) name: PathName,
    pub(crate) declarations: Vec<(&'t Member, Placement)>,
}

/// Every declaration of each name `table`, written at `site`, declares, in
/// the order of each name's first declaration.
pub(crate) fn of_table<'t>(table: &'t MemberTable, site: TableSite<'_>) -> Vec<Declarations<'t>> {
    let mut written: Vec<Declarations<'t>> = Vec::new();
    let mut index: HashMap<PathName, usize> = HashMap::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            let Some(name) = &member.name else {
                return;
            };
            let at = *index.entry(name.clone()).or_insert_with(|| {
                written.push(Declarations {
                    name: name.clone(),
                    declarations: Vec::new(),
                });
                written.len() - 1
            });
            written[at].declarations.push((member, placement.clone()));
        },
    );
    written
}

/// The names `table`, written at `site`, declares whose declarations
/// [`is_built`] does not build, in the order of each name's first
/// declaration: those whose instance answers they are not built, which its
/// unknowns leave out and its problem refuses.
pub(crate) fn unbuilt_names(table: &MemberTable, site: TableSite<'_>) -> Vec<PathName> {
    of_table(table, site)
        .into_iter()
        .filter(|written| !is_built(&written.declarations))
        .map(|written| written.name)
        .collect()
}

/// The guard tests of each of `declarations`, written at `site`, in table
/// order, each outermost first: what the name's node chooses its
/// declaration by.
pub(crate) fn guard_tests(
    declarations: &[(&Member, Placement)],
    site: TableSite<'_>,
) -> Vec<Vec<GuardTest>> {
    declarations
        .iter()
        .map(|(member, placement)| placement.under(site, member.guard))
        .collect()
}

/// Whether the evaluation of a name with `declarations` is built (rule E,
/// PRD 5.4): always for one declaration; for several, where every one is a
/// single sub whose definition resolved, written with no `at`, or every one
/// is a cell that is no unknown, and none writes an `auto`, by name or by
/// path, a claim. Each excluded form gives every declaration a node at one
/// step, `/auto[site]` or `/at[name]`, that the choice among them does not
/// reach.
pub(crate) fn is_built(declarations: &[(&Member, Placement)]) -> bool {
    if let [_] = declarations {
        return true;
    }
    let members = || declarations.iter().map(|(member, _)| *member);
    let subs = members().all(|member| {
        member.kind == MemberKind::Sub
            && matches!(member.declared_type, DeclaredType::Definition(_))
            && member.at.is_none()
    });
    let cells = members().all(|member| member.kind == MemberKind::Cell && !member.unknown);
    (subs || cells) && members().all(writes_no_auto)
}

/// Whether `member` writes no `auto`: as an argument, by name or by path (a
/// claim, leaf ψ₄, introduced by #12087), or as a constructor call's
/// argument rule F anchors, in its own expression or an argument.
fn writes_no_auto(member: &Member) -> bool {
    let by_path = member.path_arguments.iter().map(|path| &path.argument);
    member.constructor_autos.is_empty()
        && member
            .arguments
            .iter()
            .chain(by_path)
            .all(|argument| !argument.unknown && argument.constructor_autos.is_empty())
}
