//! The instance node kinds of the new evaluation core, and the corpus they
//! are built under: docs/prds/instances-on-the-core.md section 5.1.

mod adapter;
pub mod affect;
mod ambiguous_declaration;
mod applied_purpose;
mod argument_unknowns;
mod arguments_verdict;
mod as_value;
mod at_cells;
mod auto_sites;
pub mod before_trial;
mod bodies;
mod cause;
mod cause_follow;
mod cell;
mod cell_result;
mod collection;
mod connectors;
mod constrained;
mod constraint;
mod constraint_evaluation;
mod constraint_form;
mod constraint_name;
mod content;
mod core_seam;
mod decision;
mod declaration_choice;
mod declarations;
mod definition_table;
mod display_list;
mod drawn_members;
mod elements;
mod export_set;
mod failure;
pub mod flat_problem;
mod forall_block;
mod forall_values;
mod formulas;
mod geometry_member;
mod given_arguments;
pub mod group_links;
mod guards;
mod handed_arguments;
mod handed_cells;
mod handed_down;
mod handed_placements;
mod host;
mod instance;
mod kernel_slot;
mod kind_ids;
pub mod loop_side;
mod made_arguments;
mod made_list;
mod measure;
mod measured;
mod member_evaluation;
mod member_kinds;
mod member_lists;
mod member_table;
mod member_values;
mod name_declarations;
mod objective_line;
mod part_reach;
mod placed_read;
mod placement;
mod placing;
pub mod planning_layout;
mod port;
mod port_members;
mod presence;
mod problem;
mod problem_formulas;
mod problem_node;
mod problem_relations;
mod rank_record;
mod relation_index;
mod relation_steps;
mod solve_failure;
#[cfg(test)]
mod solve_probe;
mod solve_reason;
mod solve_results;
mod step_map;
mod structure_value;
mod subject_bindings;
mod summary;
mod summary_check;
mod summary_result;
mod table_site;
mod term_cells;
#[cfg(test)]
mod test_support;
mod tolerance_class;
mod trial_verdict;
pub mod trial_walk;
mod unit_key;
mod unit_node;
mod unknown;
pub mod unread;
mod unsupplied;
mod verdict;
mod written_arguments;
mod written_braces;
mod written_port;

pub use affect::ProblemRelation;
pub use cause::Class;
pub use constraint_name::{
    ConstraintName, GuardName, PlaceName, TermCause, TermName, TermValue, UnknownName,
};
pub use decision::{Decided, Decision, Note, SettledBy, Stretch, Supposed};
pub use failure::{CountFailure, InstanceFailure, KernelKind, Unbuilt};
pub use host::{
    AnswerFailure, BestPointAnswer, BodyRuns, ChildAnswer, ChildInstancesAnswer, ConstraintAnswer,
    CoreCounts, CoreReport, DecisionAnswer, DemandError, DrawnAnswer, ExportedAnswer, GapAnswer,
    GroupAnswer, GroupCounts, HintAnswer, HintedUnknown, Host, HostAnswer, ImpliedState, InnerReasonAnswer, KeyedChildAnswer,
    Loaded, LoopReportAnswer, MeasureAnswer, ObjectiveAnswer, OutsideReadsAnswer, PartRanksAnswer,
    PlacementAnswer, PlanningAnswer, ProblemAnswer, ReasonAnswer, Registration, ReportAnswer,
    Settings, SnapshotInputs, SolveAnswer, StoredResults, SummaryAnswer, TermAnswer, Totals,
    TrialStateAnswer, TrialVerdictAnswer, UndecidedAnswer, UnknownAnswer, VerdictAnswer,
};
pub use kernel_slot::{CALL_NAME, CallAnswer, KernelSlot, call_argument};
pub use measured::{Comparison, MeasureTree, Measured};
pub use member_kinds::MemberKinds;
pub use objective_line::{ObjectiveLine, Writer};
pub use problem::{PlacementAuto, PlacementParameter, UnknownSort};
pub use rank_record::{PartRanks, RankDid, RankRecord};
pub use solve_failure::{BlockedAt, SolveFailure, UnbuiltSolve};
pub use solve_reason::{Edge, InnerReason, Reason, Side, StoppedBy};
pub use solve_results::{Group, LoopReport, Planning, ReadSource, SolveReport, SolveResult};
pub use structure_value::{SETTLED_VALUES_FIELD, is_reserved_field};
pub use summary_check::Check;
pub use trial_verdict::{BestPoint, TrialState, TrialVerdict};
pub use trial_walk::Trial;
