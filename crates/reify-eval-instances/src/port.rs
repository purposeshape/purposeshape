//! The port kind (PRD 5.2 and 5.4, design 15.2): a port,
//! `port p : in T { .. }`, is a named group of cells. It reads its guards
//! first ([`guards::hold`]), then what its body writes, and answers which
//! members it declares and how; it computes nothing of its own.
//!
//! It declares each member of its body that has a unit, which only an
//! unguarded `param` or `let` has, as a cell at its name, running a unit of
//! its declarer's and reading its names at that declarer, where the unit
//! was compiled ([`CellSource::InPort`]); it passes on to each the subjects
//! it was passed, as every node that runs a unit does. Every other named
//! member answers no-kind-supplied of its kind, under a guard where it is
//! written under one of the body's, none of which has a guard cell; a name
//! declared more than once answers so under a guard where any declaration
//! is under one, else as its last declaration decides (rule E). Each member
//! that gives a verdict answers no-kind-supplied at `/constraint[k]` below
//! the port, numbered in the body's own order, so the port renumbers none
//! of its declarer's. It declares its `summary`, which reads, relative to
//! the port, its verdicts as constraints and its members as others.

use reify_core::{DefinitionName, PathName};
use reify_eval_core::{Cx, Declaration, Hash128, InputKey, Kind, KindId, Produced, Ref, Step};
use reify_eval_source::{Member, MemberTable};

use crate::content::content_of;
use crate::core_seam;
use crate::declarations::{self, CellSource, PORT, SummaryReads, UnitPlace};
use crate::failure::InstanceFailure;
use crate::guards;
use crate::kind_ids;
use crate::step_map;
use crate::subject_bindings::{SUBJECT_NAMES, SubjectNames};
use crate::unit_key;
use crate::written_port::WrittenPort;

pub(crate) struct PortKind;

/// What a port declares: each named member of its body, how it is
/// evaluated, the failure of each member that gives a verdict, the `k`th
/// at position `k`, and the subjects it passes on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PortGroup {
    members: Vec<PortMember>,
    constraints: Vec<InstanceFailure>,
    subjects: SubjectNames,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PortMember {
    name: PathName,
    evaluated_by: PortEvaluation,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum PortEvaluation {
    /// By the cell kind, from the declarer's unit at this key.
    Cell(InputKey),
    /// By no kind: the member answers this failure.
    Failure(InstanceFailure),
}

impl Kind for PortKind {
    type Out = PortGroup;
    const ID: KindId = kind_ids::PORT;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<PortGroup> {
        if let Err(answered) = guards::hold(cx, Self::ID).await {
            return answered;
        }
        let subjects =
            match core_seam::optional::<SubjectNames, _>(cx, &Ref::binding(SUBJECT_NAMES)).await {
                Ok(subjects) => subjects.as_deref().cloned().unwrap_or_default(),
                Err(answered) => return answered,
            };
        match core_seam::need::<WrittenPort, _>(cx, &Ref::binding(PORT)).await {
            Ok(port) => core_seam::value(PortGroup::of(&port, subjects)),
            Err(answered) => answered,
        }
    }

    fn content(out: &PortGroup) -> Option<Hash128> {
        Some(content_of(out))
    }

    fn declares(out: &PortGroup, step: &Step) -> Option<Declaration> {
        if *step == step_map::summary() {
            return Some(declarations::summary(&out.summary_reads()));
        }
        if let Some(k) = step_map::constraint_index(step) {
            let failure = out.constraints.get(usize::try_from(k).ok()?)?;
            return Some(declarations::unsupplied(failure));
        }
        let name = step_map::member_name(step)?;
        let member = out.members.iter().find(|member| member.name == name)?;
        Some(match &member.evaluated_by {
            PortEvaluation::Cell(unit) => declarations::cell(
                &CellSource::InPort { unit: unit.clone() },
                &UnitPlace::below_a_node(step, &out.subjects),
            ),
            PortEvaluation::Failure(failure) => declarations::unsupplied(failure),
        })
    }

    fn steps(out: &PortGroup) -> impl Iterator<Item = Step> {
        out.member_steps()
            .chain(out.constraint_steps())
            .chain([step_map::summary()])
    }
}

impl PortGroup {
    /// What the body `port` declares, passing on `subjects`.
    fn of(port: &WrittenPort, subjects: SubjectNames) -> Self {
        let mut written: Vec<(&PathName, Vec<(&Member, bool)>)> = Vec::new();
        let mut constraints = Vec::new();
        each_written(&port.table, false, &mut |member, under_guard| {
            if member.kind.gives_verdict() {
                constraints.push(no_kind_supplied(member, under_guard));
            }
            let Some(name) = &member.name else {
                return;
            };
            match written.iter_mut().find(|(written, _)| *written == name) {
                Some((_, declarations)) => declarations.push((member, under_guard)),
                None => written.push((name, vec![(member, under_guard)])),
            }
        });
        let members = written
            .into_iter()
            .map(|(name, declarations)| PortMember {
                name: name.clone(),
                evaluated_by: evaluation(&port.declarer, &declarations),
            })
            .collect();
        Self {
            members,
            constraints,
            subjects,
        }
    }

    fn member_steps(&self) -> impl Iterator<Item = Step> + '_ {
        self.members
            .iter()
            .map(|member| step_map::member(&member.name))
    }

    fn constraint_steps(&self) -> impl Iterator<Item = Step> + '_ {
        (0..).take(self.constraints.len()).map(step_map::constraint)
    }

    fn summary_reads(&self) -> SummaryReads {
        SummaryReads {
            constraints: self.constraint_steps().collect(),
            others: self.member_steps().collect(),
            ..SummaryReads::default()
        }
    }
}

/// What the first member giving a verdict in the port body `cells`
/// answers, which no kind evaluates yet (#11763); `None` where the body
/// writes none. Its declarer's problem is refused with it rather than
/// listed without the verdict.
pub(crate) fn unlisted_verdict(cells: &MemberTable) -> Option<InstanceFailure> {
    let mut found = None;
    each_written(cells, false, &mut |member, under_guard| {
        if found.is_none() && member.kind.gives_verdict() {
            found = Some(no_kind_supplied(member, under_guard));
        }
    });
    found
}

/// Visits each member of `table`, in table order, with whether it is
/// written under a guard: its own, or that of a group whose branch holds
/// it, or `under_guard` for the whole table.
fn each_written<'t>(
    table: &'t MemberTable,
    under_guard: bool,
    visit: &mut impl FnMut(&'t Member, bool),
) {
    for member in table {
        visit(member, under_guard || member.guard.is_some());
        for branch in &member.branches {
            each_written(branch, true, visit);
        }
    }
}

/// How a name of a body written by `declarer`, with `declarations`, each
/// with whether it is under a guard, is evaluated.
fn evaluation(declarer: &DefinitionName, declarations: &[(&Member, bool)]) -> PortEvaluation {
    if let Some((guarded, _)) = declarations.iter().find(|(_, under_guard)| *under_guard) {
        return PortEvaluation::Failure(no_kind_supplied(guarded, true));
    }
    let (deciding, _) = declarations
        .last()
        .expect("a written name has a declaration");
    match deciding.unit {
        Some(unit) => PortEvaluation::Cell(unit_key::of(declarer, unit)),
        None => PortEvaluation::Failure(no_kind_supplied(deciding, false)),
    }
}

fn no_kind_supplied(member: &Member, under_guard: bool) -> InstanceFailure {
    InstanceFailure::NoKindSupplied {
        member: member.kind,
        under_guard,
    }
}
