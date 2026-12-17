//! The host (PRD 5.1 layer 5): it loads the second output's definition list
//! into a snapshot and answers typed paths in this crate's own terms.

mod answer;
mod body_runs;
mod core_calls;
mod core_counts;
mod core_report;
mod demand;
mod load;
mod per_kind;
#[cfg(test)]
mod scenario_g2;
#[cfg(test)]
mod scenario_g3;
mod stored_results;

use reify_core::{DefinitionName, InstancePath};
use reify_eval_core::Snapshot;
use reify_eval_source::DefinitionList;

pub use answer::{
    AnswerFailure, ChildAnswer, ChildInstancesAnswer, ConstraintAnswer, DecisionAnswer,
    GroupAnswer, GroupCounts, HostAnswer, InnerReasonAnswer, KeyedChildAnswer, LoopReportAnswer,
    ObjectiveAnswer, OutsideReadsAnswer, PlanningAnswer, ProblemAnswer, ReasonAnswer, ReportAnswer,
    SolveAnswer, SummaryAnswer, Totals, UnknownAnswer, VerdictAnswer,
};
pub use body_runs::BodyRuns;
pub use core_counts::CoreCounts;
pub use core_report::CoreReport;
pub use demand::DemandError;
pub use stored_results::StoredResults;

use crate::member_kinds::MemberKinds;
#[cfg(any(test, feature = "test-solver"))]
use crate::test_solver::TestCandidates;
use core_calls::OnCore;

pub struct Host {
    on_core: OnCore,
}

/// A loaded program. It belongs to the host that loaded it, and is answered
/// on that host only.
pub struct Loaded {
    snapshot: Snapshot,
    /// What `snapshot` was made of, which an edit of it is compared with.
    inputs: load::Inputs,
    /// The inputs it was loaded with beside its program's, which an edit
    /// keeps: the test solver's candidates, where it was loaded with them.
    extra: load::Inputs,
}

/// The limits a program is loaded under. By default nothing is bounded.
// G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    /// How many steps below its root a path may reach; a deeper one fails
    /// `limit`.
    pub path_depth: Option<u32>,
    /// How many children a node's value may declare; a node whose value
    /// declares more fails `limit`, and so does every path below it.
    pub children_per_node: Option<u32>,
}

impl Host {
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn new() -> Self {
        Self {
            on_core: OnCore::new(),
        }
    }

    /// A host whose core also evaluates the kind `K` a test defines, which a
    /// row of the table of member kinds it loads with may name.
    #[cfg(test)]
    pub(crate) fn with_kind<K: reify_eval_core::Kind>() -> Self {
        Self {
            on_core: OnCore::with_kind::<K>(),
        }
    }

    /// A host whose core runs in the core's debug mode (contract 4.4):
    /// every final answer it tells is re-derived from its snapshot's index,
    /// and every body that claims its result deterministic is run again
    /// (contract 5.6); a false claim is kept as a report (`take_reports`).
    /// `new` is the same host in plain mode.
    // G-allow: the corpus runner builds every scenario host with it, so each runs in the debug mode
    pub fn debugging() -> Self {
        Self {
            on_core: OnCore::debugging(),
        }
    }

    /// A host in the debug mode `debugging` sets, whose core also evaluates
    /// the test solver of decision D8, which a table of member kinds filled
    /// `with_test_solver` names.
    // G-allow: the corpus runner loads its entries on it (decision D8), each in the debug mode
    #[cfg(any(test, feature = "test-solver"))]
    pub fn debugging_with_test_solver() -> Self {
        Self {
            on_core: OnCore::debugging_with_test_solver(),
        }
    }

    /// The program of `definitions`, its members evaluated by
    /// `member_kinds`, with an instance at each of `roots` it defines,
    /// under the limits of `settings`.
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn load(
        &mut self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
    ) -> Loaded {
        self.loaded(
            definitions,
            member_kinds,
            roots,
            settings,
            load::Inputs::new(),
        )
    }

    /// The program `load` loads, with `candidates` for the test solver
    /// to try.
    // G-allow: the corpus runner loads its entries with their candidates (decision D8)
    #[cfg(any(test, feature = "test-solver"))]
    pub fn load_solving(
        &mut self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
        candidates: &TestCandidates,
    ) -> Loaded {
        self.loaded(
            definitions,
            member_kinds,
            roots,
            settings,
            load::Inputs::from([candidates.input()]),
        )
    }

    fn loaded(
        &mut self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
        extra: load::Inputs,
    ) -> Loaded {
        let program = load::inputs(definitions, member_kinds, roots, settings);
        let inputs = load::with_extra(program, &extra);
        Loaded {
            snapshot: self.on_core.snapshot(inputs.clone().into_iter().collect()),
            inputs,
            extra,
        }
    }

    /// How many bodies each kind has run on this host so far.
    // G-allow: a measurement of the host's core; read by scenario_h6, tests/instance_cost and the corpus runner's an_edited_default_re_runs_only_the_cells_that_read_it
    pub fn body_runs(&self) -> BodyRuns {
        self.on_core.body_runs()
    }

    /// Every counter the host's core has counted so far.
    // G-allow: a measurement of the host's core; read by tests/instance_cost and the corpus runner's the_runners_cores_run_in_debug_mode
    pub fn counts(&self) -> CoreCounts {
        self.on_core.counts()
    }

    /// How many results the host's core's store holds now, of each kind.
    // G-allow: a measurement of the host's core; read by tests/instance_cost
    pub fn stored_results(&self) -> StoredResults {
        self.on_core.stored_results()
    }

    /// Every fault the host's core has reported of itself since they were
    /// last taken, in the order it told them: a disagreement its debug mode
    /// found, or a claim of determinism proved false. None is an answer. The
    /// host keeps none of them after, so a long-lived host whose reader
    /// takes them does not grow with them.
    // G-allow: the corpus runner turns each report into a problem naming its entry, and each scenario host asserts it has none
    pub fn take_reports(&mut self) -> Vec<CoreReport> {
        self.on_core.take_reports()
    }

    /// The answer at `path` of the program `loaded`.
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn answer(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Result<HostAnswer, DemandError> {
        let at = demand::core_path(path)?;
        Ok(self.on_core.answer(&loaded.snapshot, at))
    }
}

impl Loaded {
    /// The program of `definitions`, loaded as a new snapshot made from
    /// this one, changing only the inputs that differ, and keeping the
    /// inputs this one was loaded with beside its program's. It belongs to
    /// the host this one belongs to, and this one is unchanged.
    // G-allow: the host's interface; its production caller is the session layer (#10551), and the corpus runner exercises it until then
    pub fn edit(
        &self,
        definitions: &DefinitionList,
        member_kinds: &MemberKinds,
        roots: &[DefinitionName],
        settings: &Settings,
    ) -> Loaded {
        let program = load::inputs(definitions, member_kinds, roots, settings);
        let inputs = load::with_extra(program, &self.extra);
        Loaded {
            snapshot: core_calls::edit(&self.snapshot, load::changes(&self.inputs, &inputs)),
            inputs,
            extra: self.extra.clone(),
        }
    }
}

impl Default for Host {
    fn default() -> Self {
        Self::new()
    }
}
