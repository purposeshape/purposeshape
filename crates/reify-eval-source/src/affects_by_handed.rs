//! What the sources of a member table can affect, by the paths its instance
//! is handed (docs/prds/solve-on-the-core.md section 5.3, #13149): the plain
//! record ([`TableAffects`]), of an instance handed no path that replaces an
//! argument, and one record for each other set of such paths some instance
//! of the program is handed. In each, an argument one of its paths replaces
//! feeds nothing, so a record is that of the same table with the argument
//! not written. Written by the affect pass alone ([`crate::can_affect`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::handed_in::HandedIn;
use crate::table_affects::{HandedPath, TableAffects};

/// One member table's records. A braces table's are by the paths the
/// instance the braces are written for is handed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AffectsByHanded {
    plain: TableAffects,
    /// The paths that replace an argument in the instance's definition, or
    /// further in: what tells the records apart.
    replacing: BTreeSet<HandedPath>,
    /// The record for each other set of those paths.
    others: BTreeMap<HandedIn, TableAffects>,
}

impl AffectsByHanded {
    pub(crate) fn new(
        plain: TableAffects,
        replacing: BTreeSet<HandedPath>,
        others: BTreeMap<HandedIn, TableAffects>,
    ) -> Self {
        Self {
            plain,
            replacing,
            others,
        }
    }

    /// The record of an instance handed nothing that replaces an argument.
    pub fn plain(&self) -> &TableAffects {
        &self.plain
    }

    /// The record of an instance handed `handed`, whose other paths change
    /// nothing. Where none is held for them the plain record answers, in
    /// three cases: a path that does not resolve, a compile error the
    /// instance layer answers beside; a definition of the standard library,
    /// whose tables are recorded in the library's own compile, which sees no
    /// path a program writes (no library definition declares a sub for one to
    /// pass through); and an instance opened from a structure value that
    /// carries only some of the paths the instance it was read from is
    /// handed, since a sub on each of the others is absent or its argument's
    /// guard is false, where no instance of the program is handed just those
    /// it carries.
    ///
    /// The plain record counts too much there, since it keeps each argument
    /// the path would replace, with one exception, where it counts too
    /// little. Of two unguarded arguments one braces body writes for one
    /// target it leaves out the second (decision D19 of
    /// docs/prds/solve-on-the-core.md), which a path handed for that target
    /// under a guard would have kept, since then none holds. That needs a
    /// path that does not resolve, so it arises only beside a compile error,
    /// and the parameter answers that it is not built.
    pub fn where_handed(&self, handed: &HandedIn) -> &TableAffects {
        if handed.is_empty() || self.others.is_empty() {
            return &self.plain;
        }
        self.others
            .get(&handed.among(&self.replacing))
            .unwrap_or(&self.plain)
    }

    /// The records but the plain one, each with the paths it is for.
    #[cfg(test)]
    pub(crate) fn others(&self) -> impl Iterator<Item = (&HandedIn, &TableAffects)> {
        self.others.iter()
    }
}
