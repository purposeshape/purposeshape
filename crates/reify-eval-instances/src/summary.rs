//! The summary kind (PRD 5.4): what its instance's verdicts, members and
//! child instances come to, in four groups. It reads, in four batches:
//! the verdict of each constraint its declaration names, into the
//! constraints group, with the verdict on arguments, a fixed child of
//! every instance, into the arguments group; the summary of each member
//! that is an instance, a collection or a port, merged below that member's
//! step, or that member failed; the summary of each forall block, merged below
//! the block's step, or the block failed, in the constraints group; and
//! every other member, counted failed where it failed, whether or not a
//! verdict reads it (D13 item 1), with each cell that is no member, a guard
//! cell or a count cell, counted only where it failed, and, where its
//! instance writes an unknown or an objective, the planning node at
//! `solves`, counted only where it failed and made nothing to read (PRD
//! solve-on-the-core 5.4, since δ #11839). In one more batch
//! it reads the summary of each purpose instance, every entry of it merged
//! into the purposes group below the purpose instance's step, or that
//! purpose instance failed, in the purposes group. It never reads `defs`,
//! `as-value` or `problem`.
//!
//! A node whose presence is undetermined is counted once, as undetermined
//! of its class, in the group its failure would be counted in, and nothing
//! inside it is (PRD 5.4, appendix B item 4); it is never counted failed.
//! An absent node, a purpose instance under a false guard among them,
//! counts nothing. A
//! guard or count cell of undetermined presence is not counted: the member
//! that reads it is.
//!
//! Then, in two more batches, what the instance's nodes made (design 15.1,
//! rule B): the list `made` of each constraint, forall block, other member
//! and cell that is no member that answered, and the summary of each
//! instance on those lists, merged below its maker's step and its own,
//! group for group, or that instance counted once, failed or undetermined,
//! in the members group. A node that failed, or whose presence is
//! undetermined, is counted where it already is, and its list is not read.
//! Two reads are invariants, and a breach panics: an answered node's list
//! is declared, or absent where it made nothing, and every listed instance
//! has a summary. Only the instance a node belongs to reads that node's
//! list, so each made instance is counted once.
//!
//! Last, where it reads the planning node, it reads each of the instance's
//! unknown cells in one batch, and carries each that is undefined because
//! its solve decided nothing, with the solve's reason, outside the groups
//! (PRD solve-on-the-core 5.8, leaf η #11843), whether or not anything
//! reads it. An unknown cell that failed or whose presence is undetermined
//! is not read again here: the batch of other members counted it.

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref, Step};

use crate::cell_result::CellResult;
use crate::core_seam::{self, Fate, Read};
use crate::declarations::{INSTANCE, MadeList, READS, SummaryReads};
use crate::kind_ids;
use crate::step_map;
use crate::summary_result::{Below, Group, SummaryResult, Undecided};
use crate::verdict::{Verdict, VerdictState};

pub(crate) struct SummaryKind;

impl Kind for SummaryKind {
    type Out = SummaryResult;
    const ID: KindId = kind_ids::SUMMARY;
    const VERSION: u32 = 9;

    async fn run(cx: &Cx) -> Produced<SummaryResult> {
        let reads = match core_seam::need::<SummaryReads, _>(cx, &Ref::binding(READS)).await {
            Ok(reads) => reads,
            Err(answered) => return answered,
        };
        let mut summary = SummaryResult::default();
        let mut makers = count_verdicts(cx, &reads.constraints, &mut summary).await;
        count_instances(cx, &reads.instances, &mut summary).await;
        count_purposes(cx, &reads.purposes, &mut summary).await;
        makers.extend(count_blocks(cx, &reads.blocks, &mut summary).await);
        makers.extend(
            count_others(
                cx,
                &reads.others,
                &reads.non_member_cells,
                reads.solves,
                &mut summary.members,
            )
            .await,
        );
        count_made(cx, &makers, &mut summary).await;
        if reads.solves {
            carry_undecided(cx, &reads.unknowns, &mut summary.undecided).await;
        }
        core_seam::value(summary)
    }

    fn content(out: &SummaryResult) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &SummaryResult) -> u64 {
        let groups = [
            &out.constraints,
            &out.purposes,
            &out.arguments,
            &out.members,
        ];
        let listed: usize = groups
            .iter()
            .map(|group| {
                std::mem::size_of_val(group.violated.as_slice())
                    + std::mem::size_of_val(group.undetermined.as_slice())
                    + std::mem::size_of_val(group.failed.as_slice())
            })
            .sum();
        let undecided = std::mem::size_of_val(out.undecided.as_slice());
        u64::try_from(std::mem::size_of_val(out) + listed + undecided).unwrap_or(u64::MAX)
    }
}

/// The ref of each of `steps` of the instance, then `below` further down.
fn of_instance(steps: &[Step], below: &[Step]) -> Vec<Ref> {
    steps
        .iter()
        .map(|step| {
            let at = Ref::binding(INSTANCE).step(step.clone());
            below.iter().cloned().fold(at, Ref::step)
        })
        .collect()
}

/// Reads the verdict of each of `constraints` and the verdict on
/// arguments in one batch, each into its group; gives the step of each
/// constraint that answered a verdict.
async fn count_verdicts(cx: &Cx, constraints: &[Step], summary: &mut SummaryResult) -> Vec<Step> {
    let arguments = step_map::arguments();
    let steps: Vec<Step> = constraints.iter().chain([&arguments]).cloned().collect();
    let mut read = core_seam::read_each::<Verdict>(cx, &of_instance(&steps, &[])).await;
    let of_arguments = read
        .pop()
        .expect("the batch ends with the verdict on arguments");
    count_verdict(arguments, of_arguments, &mut summary.arguments);
    let mut answered = Vec::new();
    for (step, read) in constraints.iter().zip(read) {
        if count_verdict(step.clone(), read, &mut summary.constraints) {
            answered.push(step.clone());
        }
    }
    answered
}

/// Counts the verdict read at `step` into `group`; whether there was one.
fn count_verdict(step: Step, read: Read<Verdict>, group: &mut Group) -> bool {
    let below = Below::at(step);
    match read {
        Read::Value(verdict) => {
            match &verdict.state {
                VerdictState::Satisfied => {}
                VerdictState::Violated => group.violated.push(below),
                VerdictState::Undetermined(undefined) => {
                    group.undetermined.push((below, undefined.class()));
                }
            }
            return true;
        }
        Read::PresenceUndetermined(class) => group.undetermined.push((below, class)),
        Read::Failed => group.failed.push(below),
        Read::Absent => {}
    }
    false
}

async fn count_instances(cx: &Cx, instances: &[Step], summary: &mut SummaryResult) {
    let at = of_instance(instances, &[step_map::summary()]);
    let read = core_seam::read_each::<SummaryResult>(cx, &at).await;
    for (step, read) in instances.iter().zip(read) {
        match read {
            Read::Value(child) => summary.with_child(step, &child),
            Read::PresenceUndetermined(class) => summary
                .members
                .undetermined
                .push((Below::at(step.clone()), class)),
            Read::Failed => summary.members.failed.push(Below::at(step.clone())),
            Read::Absent => {}
        }
    }
}

/// Reads the summary of each of `purposes`, the instance's purpose
/// instances, in one batch, into the purposes group: every entry of a
/// purpose instance's summary is merged below its step; one that failed,
/// or whose presence is undetermined, is counted once.
async fn count_purposes(cx: &Cx, purposes: &[Step], summary: &mut SummaryResult) {
    let at = of_instance(purposes, &[step_map::summary()]);
    let read = core_seam::read_each::<SummaryResult>(cx, &at).await;
    for (step, read) in purposes.iter().zip(read) {
        match read {
            Read::Value(purpose) => summary.with_purpose(step, &purpose),
            Read::PresenceUndetermined(class) => summary
                .purposes
                .undetermined
                .push((Below::at(step.clone()), class)),
            Read::Failed => summary.purposes.failed.push(Below::at(step.clone())),
            Read::Absent => {}
        }
    }
}

/// Reads the summary of each of `blocks`, the instance's forall blocks, in
/// one batch, into the constraints group: a block's summary is merged
/// below its step; a block that failed, or whose presence is
/// undetermined, is counted once. Gives the step of each block that
/// answered.
async fn count_blocks(cx: &Cx, blocks: &[Step], summary: &mut SummaryResult) -> Vec<Step> {
    let at = of_instance(blocks, &[step_map::summary()]);
    let read = core_seam::read_each::<SummaryResult>(cx, &at).await;
    let mut answered = Vec::new();
    for (step, read) in blocks.iter().zip(read) {
        match read {
            Read::Value(block) => {
                summary.with_child(step, &block);
                answered.push(step.clone());
            }
            Read::PresenceUndetermined(class) => summary
                .constraints
                .undetermined
                .push((Below::at(step.clone()), class)),
            Read::Failed => summary.constraints.failed.push(Below::at(step.clone())),
            Read::Absent => {}
        }
    }
    answered
}

/// Reads `others`, `cells` and, where `solves`, the planning node in one
/// batch. Counts each of `others` that failed or whose presence is
/// undetermined, and each of `cells`, the cells that are no member, and the
/// planning node, that failed; such a cell of undetermined presence is not
/// counted, since the member that reads it is. Gives the step of each of
/// `others` and `cells` that answered.
async fn count_others(
    cx: &Cx,
    others: &[Step],
    cells: &[Step],
    solves: bool,
    members: &mut Group,
) -> Vec<Step> {
    let steps: Vec<Step> = others
        .iter()
        .chain(cells)
        .cloned()
        .chain(solves.then(step_map::solves))
        .collect();
    let fates = core_seam::failures_at(cx, &of_instance(&steps, &[])).await;
    let mut answered = Vec::new();
    for (at, (step, fate)) in steps.into_iter().zip(fates).enumerate() {
        let is_member = at < others.len();
        let is_solves = at >= others.len() + cells.len();
        match fate {
            Fate::Failed => members.failed.push(Below::at(step)),
            Fate::PresenceUndetermined(class) if is_member => {
                members.undetermined.push((Below::at(step), class));
            }
            Fate::PresenceUndetermined(_) => {}
            Fate::Answered if is_solves => {}
            Fate::Answered => answered.push(step),
        }
    }
    answered
}

/// Reads each of `unknowns`, the instance's unknown cells, in one batch,
/// and carries in `undecided` each that is undefined because its solve
/// decided nothing, with the reason. One that failed, whose presence is
/// undetermined or that is absent carries nothing: its failure and presence
/// are counted with the other members.
async fn carry_undecided(cx: &Cx, unknowns: &[Step], undecided: &mut Vec<Undecided>) {
    let read = core_seam::read_each::<CellResult>(cx, &of_instance(unknowns, &[])).await;
    for (step, read) in unknowns.iter().zip(read) {
        let Read::Value(cell) = read else { continue };
        let reason = cell
            .undefined
            .as_ref()
            .and_then(|undefined| undefined.cause().undecided_reason());
        if let Some(reason) = reason {
            undecided.push(Undecided {
                at: Below::at(step.clone()),
                reason: reason.clone(),
            });
        }
    }
}

/// Reads the list of what each of `makers` made in one batch, then the
/// summary of each instance listed in another, merged below its maker's
/// step and its own; one that failed, or whose presence is undetermined,
/// is counted once, in the members group.
///
/// # Panics
///
/// If a maker's list failed or is of undetermined presence, or a listed
/// instance's summary is absent (see [`made_by`] and [`counted_at_maker`]):
/// each is an earlier stage's fault.
async fn count_made(cx: &Cx, makers: &[Step], summary: &mut SummaryResult) {
    let lists =
        core_seam::read_each::<MadeList>(cx, &of_instance(makers, &[step_map::made_list()])).await;
    let made: Vec<(&Step, Step)> = makers
        .iter()
        .zip(lists)
        .flat_map(|(maker, list)| {
            made_by(maker, list)
                .into_iter()
                .map(move |step| (maker, step))
        })
        .collect();
    if made.is_empty() {
        return;
    }
    let at: Vec<Ref> = made
        .iter()
        .map(|(maker, step)| {
            Ref::binding(INSTANCE)
                .step((*maker).clone())
                .step(step.clone())
                .step(step_map::summary())
        })
        .collect();
    let read = core_seam::read_each::<SummaryResult>(cx, &at).await;
    for ((maker, step), read) in made.into_iter().zip(read) {
        summary.with_child(maker, &counted_at_maker(maker, step, read));
    }
}

/// The steps of the instances `maker` made, from `list`, its list `made`.
/// An absent list means none: the maker made nothing, or its node is absent
/// or of a kind that declares no `made`.
///
/// # Panics
///
/// If the list failed or is of undetermined presence: a maker answered, so
/// the list of what it made is declared, or absent.
fn made_by(maker: &Step, list: Read<MadeList>) -> Vec<Step> {
    match list {
        Read::Value(list) => list.0.clone(),
        Read::Absent => Vec::new(),
        Read::PresenceUndetermined(class) => panic!(
            "the list of what {maker:?} made is of undetermined presence ({class:?}), but \
             {maker:?} answered, so the list of what it made is declared or absent"
        ),
        Read::Failed => panic!(
            "the list of what {maker:?} made failed, but {maker:?} answered, so the list of \
             what it made is declared or absent"
        ),
    }
}

/// What the instance `made`, which `maker` made, counts at `maker`, its
/// summary read as `read`: the summary merged below `made`'s step, or
/// `made` counted once, failed or undetermined, in the members group.
///
/// # Panics
///
/// If the summary is absent: a made instance is declared by its maker's
/// run, and every instance declares `/summary`.
fn counted_at_maker(maker: &Step, made: Step, read: Read<SummaryResult>) -> SummaryResult {
    let mut at_maker = SummaryResult::default();
    match read {
        Read::Value(child) => at_maker.with_child(&made, &child),
        Read::PresenceUndetermined(class) => {
            at_maker.members.undetermined.push((Below::at(made), class));
        }
        Read::Failed => at_maker.members.failed.push(Below::at(made)),
        Read::Absent => panic!(
            "the summary of the instance {made:?} that {maker:?} made is absent, but a made \
             instance is declared by its maker's run and every instance declares `/summary`"
        ),
    }
    at_maker
}
