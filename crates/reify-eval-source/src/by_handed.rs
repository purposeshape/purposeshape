//! What a pass records of a member table, by the paths its instance is
//! handed (docs/prds/solve-on-the-core.md section 5.3, #13149): the plain
//! record, of an instance handed no path that replaces an argument, and one
//! record for each other set of such paths some instance of the program is
//! handed. In each, an argument one of its paths replaces feeds nothing, so
//! a record is that of the same table with the argument not written. Built
//! by [`crate::definition_forms`]'s `Forms::by_handed` alone.

use std::collections::{BTreeMap, BTreeSet};

use crate::handed_in::HandedIn;
use crate::table_affects::HandedPath;

/// One member table's records of one pass, each an `R`. A braces table's
/// are by the paths the instance the braces are written for is handed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ByHanded<R> {
    plain: R,
    /// The paths that replace an argument in the instance's definition, or
    /// further in: what tells the records apart.
    replacing: BTreeSet<HandedPath>,
    /// The record for each other set of those paths.
    others: BTreeMap<HandedIn, R>,
}

impl<R> ByHanded<R> {
    pub(crate) fn new(
        plain: R,
        replacing: BTreeSet<HandedPath>,
        others: BTreeMap<HandedIn, R>,
    ) -> Self {
        Self {
            plain,
            replacing,
            others,
        }
    }

    /// The record of an instance handed nothing that replaces an argument.
    pub fn plain(&self) -> &R {
        &self.plain
    }

    /// What tells the records apart in what an instance is handed: `handed`,
    /// but for the paths that replace no argument. [`Self::where_handed`]
    /// answers alike for the two.
    pub fn telling_apart(&self, handed: &HandedIn) -> HandedIn {
        handed.among(&self.replacing)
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
    /// The plain record keeps there each argument the path would replace,
    /// and leaves out one that path would have kept: the second of two
    /// unguarded arguments one braces body writes for one target (decision
    /// D19 of docs/prds/solve-on-the-core.md), where the path handed for that
    /// target is under a guard, since then none holds. That needs a path that
    /// does not resolve, so it arises only beside a compile error, and the
    /// parameter answers that it is not built. So an affect record counts too
    /// much there, but for that one case, where it counts too little.
    pub fn where_handed(&self, handed: &HandedIn) -> &R {
        if handed.is_empty() || self.others.is_empty() {
            return &self.plain;
        }
        self.others
            .get(&self.telling_apart(handed))
            .unwrap_or(&self.plain)
    }

    /// The record of each form the instance takes, the plain one first.
    pub(crate) fn records(&self) -> impl Iterator<Item = &R> {
        [self.plain()].into_iter().chain(self.others.values())
    }

    /// The records but the plain one, each with the paths it is for.
    #[cfg(test)]
    pub(crate) fn others(&self) -> impl Iterator<Item = (&HandedIn, &R)> {
        self.others.iter()
    }
}
