//! Every declaration of each name of one table, in table order, each with
//! where it is written ([`Placement`]): what rule E reads to make one member
//! of a name however many times the name is declared (PRD 5.4). Names are
//! gathered in the order of their first declaration, the names inside a
//! group's branches included; a member with no name is no declaration.
//!
//! It also holds the one answer to whether the evaluation of a name with its
//! declarations is built ([`is_built`]), so every reader of a name's
//! declarations agrees on it.

use reify_core::PathName;
use reify_eval_source::{Member, MemberTable};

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
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            let Some(name) = &member.name else {
                return;
            };
            let declaration = (member, placement.clone());
            match written.iter_mut().find(|written| written.name == *name) {
                Some(written) => written.declarations.push(declaration),
                None => written.push(Declarations {
                    name: name.clone(),
                    declarations: vec![declaration],
                }),
            }
        },
    );
    written
}

/// Whether the evaluation of a name with `declarations` is built: so far,
/// only where it has one declaration.
pub(crate) fn is_built(declarations: &[(&Member, Placement)]) -> bool {
    declarations.len() == 1
}
