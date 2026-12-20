//! Where the members of a table an instance declares are written (PRD
//! 5.4): in the text of the instance's own definition, or in the braces its
//! declarer wrote for it. That one axis decides everything that differs
//! between the two tables as they are declared: whose units their unit ids
//! are, how a member's own unit reads its names, and the step of the guard
//! cell a member written there is under. A unit written in braces reads a
//! bare name at the instance and `self` at the writer, and its guard cells
//! are the instance's children below `/braces`.

use reify_core::DefinitionName;
use reify_eval_core::{InputKey, Step};
use reify_eval_source::{SearchReads, UnitId};

use crate::auto_sites::AutosAt;
use crate::declarations::{CellSource, ConstraintSource, MeasureSource, OwnDefault};
use crate::step_map;
use crate::unit_key;

#[derive(Debug, Clone, Copy)]
pub(crate) enum TableSite<'s> {
    /// The text of the instance's own definition, this one.
    Definition(&'s DefinitionName),
    /// The braces the instance's declarer, of the definition `writer`,
    /// wrote for it.
    Braces { writer: &'s DefinitionName },
}

impl TableSite<'_> {
    /// Whether the table is written in braces.
    pub(crate) fn in_braces(&self) -> bool {
        matches!(self, TableSite::Braces { .. })
    }

    /// The definition whose units the table's unit ids are.
    pub(crate) fn owner(&self) -> &DefinitionName {
        match self {
            TableSite::Definition(definition) => definition,
            TableSite::Braces { writer } => writer,
        }
    }

    /// The input key of the table's unit `unit`.
    pub(crate) fn unit(&self, unit: UnitId) -> InputKey {
        unit_key::of(self.owner(), unit)
    }

    /// A cell evaluating the table's unit `unit`, the constructor `auto`s
    /// it writes named at `autos_at`, where it writes any: a member's own
    /// unit names them at [`AutosAt::of_own_unit`], and a guard's at none.
    ///
    /// # Panics
    ///
    /// Given `autos_at` in braces, where reify-eval-source's `auto_anchors`
    /// anchors no constructor `auto`.
    pub(crate) fn cell(&self, unit: UnitId, autos_at: Option<AutosAt>) -> CellSource {
        CellSource::Own(vec![self.own_default(unit, autos_at)])
    }

    /// The own default of a cell one declaration of whose name has the
    /// table's unit `unit`, read as [`TableSite::cell`] reads it.
    ///
    /// # Panics
    ///
    /// As [`TableSite::cell`] says.
    pub(crate) fn own_default(&self, unit: UnitId, autos_at: Option<AutosAt>) -> OwnDefault {
        let unit = self.unit(unit);
        match self {
            TableSite::Definition(_) => OwnDefault::InDefinition { unit, autos_at },
            TableSite::Braces { .. } => {
                assert!(
                    autos_at.is_none(),
                    "a braces table anchors no constructor `auto`"
                );
                OwnDefault::InBraces { unit }
            }
        }
    }

    /// A constraint evaluating its member's own unit `unit`, with the
    /// measure `search`, the table's record of what a search reads, gives
    /// it, where it gives one; a measure's unit is of the units the
    /// constraint's own is.
    pub(crate) fn constraint(&self, unit: UnitId, search: &SearchReads) -> ConstraintSource {
        let measure = search.measure_of(unit).map(|measure| MeasureSource {
            unit: self.unit(measure.unit),
            shape: measure.shape.clone(),
        });
        let unit = self.unit(unit);
        match self {
            TableSite::Definition(_) => ConstraintSource::Own { unit, measure },
            TableSite::Braces { .. } => ConstraintSource::Braces { unit, measure },
        }
    }

    /// The step of the guard cell `k` of the table.
    pub(crate) fn guard_step(&self, k: u64) -> Step {
        match self {
            TableSite::Definition(_) => step_map::guard(k),
            TableSite::Braces { .. } => step_map::braces_guard(k),
        }
    }

    /// The step of the connector of the table's connect `k`.
    pub(crate) fn connect_step(&self, k: u64) -> Step {
        match self {
            TableSite::Definition(_) => step_map::connect(k),
            TableSite::Braces { .. } => step_map::braces_connect(k),
        }
    }
}
