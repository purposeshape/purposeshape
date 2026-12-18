//! Whether a member of an instance is constrained (decision D3; PRD 5.5,
//! "As built (ρ, #10661)"): whether some present constraint written in the
//! text of the instance's definition, or of a definition below it through
//! the arguments that definition writes, can read the member.
//!
//! The kind is every instance's child `/constrained[name]`, one per name of
//! its definition's own table, bound to that instance, the holder, and
//! passed its table and definition. It reads the holder's member table,
//! which is source, the holder's guard cells, the presence of the instances
//! the holder writes and their braces guard cells, and the `constrained`
//! nodes of those instances' parameters; nothing else. So a sub, a made
//! instance and an opened value of one definition answer alike, and no
//! cell holds a definition's name.
//!
//! What can read the member is the member table's reads
//! ([`reify_eval_source::TableReads`]), as the pass of reify-eval-source
//! records them: a constraint's guards' reads included, and the subject of a
//! `constrained` predicate no read. It is
//! visited in this order, stopping at the first present constraint: the
//! holder's own constraints; then, per instance the holder writes, the
//! constraints written in its braces, once that instance is present, and
//! the `constrained` node of each parameter whose argument can read the
//! member, which counts that instance's definition's text alone. A
//! constraint is present when every guard it is under holds; an absent
//! instance has none present. A failed read blocks the node at once. A
//! node below that refuses is such a read, since a read cannot tell a
//! refusal from a failure, so it blocks the holder whatever a candidate
//! after it answers, and which of the two the holder answers can turn on
//! the order its subs are declared in; neither is a wrong value. A
//! constraint written in an else branch or a match arm is present under
//! its guard tests as any guarded one is. A unit of the holder's text that
//! may make instances and can read the member is not built (#11501), and
//! is refused unless a present constraint answers first. Otherwise a
//! constraint whose presence is undetermined leaves the node undefined, of
//! that guard's class, and with none it is false.
//!
//! The constraints a holder's declarer writes in its braces, and a
//! purpose's, are never visited: they are not in the text of the holder's
//! definition's table, which the node reads; the declarer's own node
//! counts the first, and a purpose only checks.

use reify_core::{DefinitionName, PathElement, PathName};
use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_eval_source::{MemberTable, Readable, WrittenReads, written_with_braces};
use reify_ir::Value;

use crate::cause::{Class, Undefined};
use crate::cell_result::CellResult;
use crate::core_seam::{self, Answered};
use crate::declarations::{DECLARER, DEFINITION, SUBJECT, TABLE};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::guards::{self, GuardCell, Guarded};
use crate::kind_ids;
use crate::placement::{Placement, each_member};
use crate::step_map;
use crate::table_site::TableSite;

pub(crate) struct ConstrainedKind;

impl Kind for ConstrainedKind {
    type Out = CellResult;
    const ID: KindId = kind_ids::CONSTRAINED;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<CellResult> {
        match constrained(cx).await {
            Ok(answered) | Err(answered) => answered,
        }
    }

    fn content(out: &CellResult) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &CellResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// What the node answers; `Err` where a binding or a read blocked it.
async fn constrained(cx: &Cx) -> Result<Produced<CellResult>, Produced<CellResult>> {
    let table = core_seam::need::<MemberTable, _>(cx, &Ref::binding(TABLE)).await?;
    let definition = core_seam::need::<DefinitionName, _>(cx, &Ref::binding(DEFINITION)).await?;
    let subject = core_seam::need::<PathName, _>(cx, &Ref::binding(SUBJECT)).await?;
    let mut found = Found::default();
    for counted in counted(&table, &definition, &subject) {
        if found.visit(cx, counted).await? {
            return Ok(core_seam::value(boolean(true)));
        }
    }
    if table.reads().making.cells.contains(subject.as_str()) {
        found.refuse(InstanceFailure::NotBuilt(Unbuilt::ConstrainedThroughMake));
    }
    Ok(found.answer())
}

/// A constraint that can read the subject, present while each of its guard
/// cells, outermost first, holds under its test.
struct Constraint {
    guards: Vec<GuardCell>,
}

/// What may make the subject constrained, in the order it is visited.
enum Counted {
    /// A constraint of the holder's definition's table.
    Own(Constraint),
    /// The constraints written in the braces of the instance at `at`, which
    /// the holder writes.
    Braces {
        at: Ref,
        constraints: Vec<Constraint>,
    },
    /// The `constrained` node, at this ref, of a parameter of an instance
    /// the holder writes, given an argument that can read the subject.
    Below(Ref),
}

/// Everything in the holder's `table`, of `definition`, that may make its
/// member `subject` constrained, in the order it is visited.
fn counted(table: &MemberTable, definition: &DefinitionName, subject: &PathName) -> Vec<Counted> {
    let holder = Ref::binding(DECLARER);
    let site = TableSite::Definition(definition);
    let reads = &table.reads().constraints;
    let mut counted: Vec<Counted> = reading(table, site, reads, &holder, subject)
        .into_iter()
        .map(Counted::Own)
        .collect();
    for (written, braces) in written_with_braces(table) {
        let at = instance_at(&holder, written);
        if let Some(braces) = braces {
            let site = TableSite::Braces { writer: definition };
            let constraints = reading(braces, site, &written.braces_constraints, &at, subject);
            if !constraints.is_empty() {
                counted.push(Counted::Braces {
                    at: at.clone(),
                    constraints,
                });
            }
        }
        counted.extend(
            written
                .arguments
                .iter()
                .filter(|argument| argument.read.cells.contains(subject.as_str()))
                .map(|argument| {
                    Counted::Below(at.clone().step(step_map::constrained(&argument.parameter)))
                }),
        );
    }
    counted
}

/// The constraints of `table`, written at `site` and declared by the
/// instance at `base`, whose reads, in the table's numbering, `reads` gives,
/// that can read `subject`, each under its guard tests.
///
/// # Panics
///
/// If `reads` holds fewer reads than the table has constraints, which the
/// pass that records them never gives.
fn reading(
    table: &MemberTable,
    site: TableSite<'_>,
    reads: &[Readable],
    base: &Ref,
    subject: &PathName,
) -> Vec<Constraint> {
    let mut k = 0;
    let mut found = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            let read = member.kind.gives_verdict().then(|| {
                k += 1;
                reads
                    .get(k - 1)
                    .expect("each constraint's reads are recorded")
            });
            if read.is_some_and(|read| read.cells.contains(subject.as_str())) {
                let guards = guards::below(base, &placement.under(site, member.guard));
                found.push(Constraint { guards });
            }
        },
    );
    found
}

/// The instance `written` names, below the holder at `holder`.
fn instance_at(holder: &Ref, written: &WrittenReads) -> Ref {
    let sub = holder.clone().step(step_map::member(&written.sub));
    match &written.key {
        Some(key) => sub.step(step_map::element(&PathElement::Key(key.clone()))),
        None => sub,
    }
}

/// What the visit found, short of a present constraint: the refusals, in
/// the order met, and the refs whose presence or value was undetermined.
#[derive(Default)]
struct Found {
    refusals: Vec<InstanceFailure>,
    undetermined: Vec<(Ref, Class)>,
}

impl Found {
    /// Visits `counted`: whether it is a present constraint. `Err` where a
    /// read failed.
    ///
    /// # Panics
    ///
    /// If an instance reads as a cell, or a `constrained` node answers
    /// other than a `Bool` cell: each is this crate's fault.
    async fn visit(&mut self, cx: &Cx, counted: Counted) -> Result<bool, Produced<CellResult>> {
        match counted {
            Counted::Own(constraint) => self.constraint(cx, constraint).await,
            Counted::Braces { at, constraints } => match guards::read(cx, &at).await {
                Answered::NotACell => {
                    for constraint in constraints {
                        if self.constraint(cx, constraint).await? {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                }
                Answered::Absent => Ok(false),
                Answered::PresenceUndetermined(class) => Ok(self.undetermined(at, class)),
                Answered::Failed => Err(core_seam::blocked_by(at)),
                other => panic!("the instance at {at:?} is no cell, but it answered {other:?}"),
            },
            Counted::Below(at) => match node_answer(&guards::read(cx, &at).await) {
                NodeAnswer::Known(holds) => Ok(holds),
                NodeAnswer::Undetermined(class) => Ok(self.undetermined(at, class)),
                NodeAnswer::Failed => Err(core_seam::blocked_by(at)),
            },
        }
    }

    /// Visits `constraint`: whether it is present. `Err` where a guard
    /// failed.
    async fn constraint(
        &mut self,
        cx: &Cx,
        constraint: Constraint,
    ) -> Result<bool, Produced<CellResult>> {
        match guards::read_list(cx, constraint.guards).await {
            Guarded::Holds => Ok(true),
            Guarded::DoesNotHold => Ok(false),
            Guarded::Undetermined { at, class } => Ok(self.undetermined(at, class)),
            Guarded::Failed(at) => Err(core_seam::blocked_by(at)),
        }
    }

    fn refuse(&mut self, refusal: InstanceFailure) {
        self.refusals.push(refusal);
    }

    /// Records that what is at `at` is undetermined, of `class`: no
    /// constraint is known present there.
    fn undetermined(&mut self, at: Ref, class: Class) -> bool {
        self.undetermined.push((at, class));
        false
    }

    /// What the node answers when no constraint was present: the first
    /// refusal, else undefined by what was undetermined, else false.
    fn answer(self) -> Produced<CellResult> {
        if let Some(refusal) = self.refusals.first() {
            return core_seam::failed(kind_ids::CONSTRAINED, refusal);
        }
        match Undefined::read(self.undetermined) {
            Some(undefined) => {
                core_seam::value(CellResult::new(Value::Undef, Some(undefined), &[]))
            }
            None => core_seam::value(boolean(false)),
        }
    }
}

fn boolean(holds: bool) -> CellResult {
    CellResult::new(Value::Bool(holds), None, &[])
}

/// What a read of a `constrained` node means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeAnswer {
    /// Whether a present constraint can read the member.
    Known(bool),
    /// No constraint is known present, and one's presence is undetermined,
    /// of this class.
    Undetermined(Class),
    /// The read failed, which blocks the reader.
    Failed,
}

/// What `answered`, a read of a `constrained` node, means: its `Bool` as
/// is; false where the holder is absent, since no constraint of an absent
/// instance is present; undetermined of the class of its cause, or of the
/// guard leaving the holder's presence undetermined.
///
/// # Panics
///
/// On any other answer: the node answers a `Bool` cell or fails.
pub(crate) fn node_answer(answered: &Answered) -> NodeAnswer {
    match answered {
        Answered::Value(Value::Bool(holds), _) => NodeAnswer::Known(*holds),
        Answered::Absent => NodeAnswer::Known(false),
        Answered::Undefined(undefined) => NodeAnswer::Undetermined(undefined.class()),
        Answered::PresenceUndetermined(class) => NodeAnswer::Undetermined(*class),
        Answered::Failed => NodeAnswer::Failed,
        Answered::Value(..) | Answered::NotACell => {
            panic!("a `constrained` node answers a Bool cell or fails, not {answered:?}")
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::Value;

    use super::{NodeAnswer, node_answer};
    use crate::cause::{Class, Undefined};
    use crate::core_seam::Answered;

    #[test]
    fn a_read_of_the_node_means_its_bool_its_undetermined_class_or_a_failure() {
        assert_eq!(
            node_answer(&Answered::Value(Value::Bool(true), None)),
            NodeAnswer::Known(true)
        );
        assert_eq!(
            node_answer(&Answered::Value(Value::Bool(false), None)),
            NodeAnswer::Known(false)
        );
        assert_eq!(
            node_answer(&Answered::Absent),
            NodeAnswer::Known(false),
            "no constraint of an absent instance is present"
        );
        assert_eq!(
            node_answer(&Answered::Undefined(Undefined::argument(Class::Other))),
            NodeAnswer::Undetermined(Class::Other),
            "undetermined of the class of its cause"
        );
        assert_eq!(
            node_answer(&Answered::PresenceUndetermined(Class::Partial)),
            NodeAnswer::Undetermined(Class::Partial),
            "undetermined of the class of the guard leaving the holder's presence undetermined"
        );
        assert_eq!(node_answer(&Answered::Failed), NodeAnswer::Failed);
    }

    #[test]
    #[should_panic(expected = "a `constrained` node answers a Bool cell or fails, not Value(Undef")]
    fn an_undefined_value_with_no_cause_is_no_answer_of_the_node() {
        node_answer(&Answered::Value(Value::Undef, None));
    }

    #[test]
    #[should_panic(expected = "a `constrained` node answers a Bool cell or fails, not NotACell")]
    fn a_read_of_no_cell_is_no_answer_of_the_node() {
        node_answer(&Answered::NotACell);
    }
}
