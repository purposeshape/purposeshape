//! A group's solve (docs/prds/solve-on-the-core.md sections 5.4 and 5.5),
//! declared by the planning node, bound its instance and writer, passed on,
//! its group as a constant, and the reference's candidates and every row
//! of the settings table, snapshot inputs. One body, the same for every search, which orders the steps of
//! 5.5 and judges nothing itself:
//!
//! 1. the kinds of problem its group is not solved for yet
//!    ([`unbuilt_kinds::unbuilt`]), then what it reads before its first
//!    trial ([`before_first_trial`]);
//! 2. the group's present unknowns split into parts ([`parts`]), the
//!    kinds of part not solved for yet ([`unbuilt_kinds::unbuilt_part`]),
//!    and, where there is a part, the settings its search reads
//!    ([`setting_inputs::read`], section 5.10), so that a solve answering
//!    "not built yet" reads none;
//! 3. for each part, the search's proposals ([`Search`]), and what stopped
//!    the search, where a setting ran out;
//! 4. each proposal tried once, through the one trial builder ([`trials`]);
//! 5. each trial judged by [`acceptance`] alone;
//! 6. once every part's trials have run, each part's answer
//!    ([`answers`]); for a part whose one real unknown is the default's,
//!    the reference's stretch finder (`stretch`), each trial it asks for
//!    made by the same builder and judged by the same module, never a
//!    proposal of the search, so no setting counts it; then the last trial
//!    ([`last_trial`]), and the result, every present unknown's decision in
//!    its group's order, and each part's ranks in the order the parts were
//!    split. A trial that blocks the solve or reads a cycle ends it at
//!    once, so it outranks whatever any part's answer would give.
//!
//! The body claims its result deterministic: every search proposes from
//! what was read before the first trial, and the core withdraws the claim
//! where a trial took a result that is not (contract 5.6). It is generic
//! over the search, so a test registers another under the same kind id.

use std::marker::PhantomData;

use reify_core::PathStep;
use reify_eval_core::{Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref};
use reify_eval_instances::before_trial::{self, INSTANCE, OwnProblem, OwnUnknown, WRITER};
use reify_eval_instances::{
    ConstraintName, Decision, Group, PartRanks, SolveResult, TrialVerdict, UnknownName,
};
use reify_ir::Value;

use crate::acceptance::{self, JudgedTrial, Judgement, Terms};
use crate::answers::{
    self, Answered, Compared, DefaultAsk, Fitting, NothingShown, PartAnswer, PartOutcome, ShownAsk,
};
use crate::before_first_trial::Before;
use crate::reference_candidates::{self, ReferenceCandidates};
use crate::search::{Proposals, Search};
use crate::setting_inputs::{self, ReadSettings};
use crate::stretch::{Next, StretchAnswer, StretchFinder};
use crate::unbuilt_kinds::{self, GroupMember, PartMember};
use crate::{before_first_trial, core_seam, kind_ids, last_trial, parts, trials};

/// The binding holding the solve's group.
const GROUP: &str = "group";
/// The binding of the reference's candidates, a snapshot input.
const CANDIDATES: &str = "candidates";

/// The solve of `group`, as the planning node declares it.
pub(crate) fn declared(group: &Group) -> Declaration {
    let passed = |name: &str| Binding::Passed(Ref::binding(name));
    let declaration = Declaration::new(kind_ids::SOLVE)
        .bind(INSTANCE, passed(INSTANCE))
        .bind(WRITER, passed(WRITER))
        .bind(
            GROUP,
            Binding::Constant(Input::of(group.clone(), group.content())),
        )
        .bind(
            CANDIDATES,
            Binding::Input(reference_candidates::input_key()),
        );
    setting_inputs::bindings().fold(declaration, |declaration, (name, binding)| {
        declaration.bind(name, binding)
    })
}

/// The solve, its candidates proposed by the search `S`.
pub(crate) struct SolveKind<S>(PhantomData<fn() -> S>);

impl<S: Search> Kind for SolveKind<S> {
    type Out = SolveResult;
    const ID: KindId = kind_ids::SOLVE;
    const VERSION: u32 = 6;

    async fn run(cx: &Cx) -> Produced<SolveResult> {
        match solved::<S>(cx).await {
            Ok(result) => core_seam::value(result),
            Err(answered) => answered,
        }
    }

    fn content(out: &SolveResult) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &SolveResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.decisions.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// The solve's result, or what it answers instead.
async fn solved<S: Search>(cx: &Cx) -> Result<SolveResult, Produced<SolveResult>> {
    let id = kind_ids::SOLVE;
    let group = core_seam::constant::<Group, SolveResult>(cx, GROUP).await?;
    let listed = core_seam::optional::<ReferenceCandidates, SolveResult>(cx, CANDIDATES).await?;
    let problem = before_trial::problem(cx)
        .await
        .map_err(|failed| core_seam::blocked_by_read(id, &failed))?;
    if let Some(kind) = unbuilt_kinds::unbuilt(&members(&group, &problem)) {
        return Err(core_seam::not_built_yet(id, kind));
    }
    let before = before_first_trial::read(cx, &problem, &group.unknowns)
        .await
        .map_err(|failed| core_seam::blocked_by_read(id, &failed))?;

    let absent: Vec<Link> = before
        .absent_links
        .iter()
        .cloned()
        .map(Link::Constraint)
        .collect();
    let parts = parts::parts(&before.own, &links(&problem, &before.own), &absent);
    let lists = listed_for(&problem, &parts, listed.as_deref());
    for (part, lists) in parts.iter().zip(&lists) {
        if let Some(kind) = unbuilt_kinds::unbuilt_part(&part_members(&problem, part, lists)) {
            return Err(core_seam::not_built_yet(id, kind));
        }
    }

    let present = present_of(&group, &before);
    // Every part's trials run before any part is answered: a block (D10)
    // or a cycle in any part outranks the failures a part's answer gives
    // (an inner solve's own, C4, or several tied real unknowns, #12086), so
    // the order the parts come in, the order the unknowns are written in,
    // never decides which the solve answers. The default's trials run
    // before any part's failure is answered, for the same reason. The search's settings are read only where
    // there is a part to search, so a solve with none is stored under none.
    let mut outcomes = Vec::with_capacity(parts.len());
    if !parts.is_empty() {
        let settings = setting_inputs::read(cx, S::SETTINGS).await?;
        for (part, lists) in parts.iter().zip(lists) {
            outcomes.push(tried::<S>(cx, &problem, &present, part, lists, &settings).await?);
        }
    }
    let mut answered = Vec::with_capacity(outcomes.len());
    let mut ranks = Vec::with_capacity(outcomes.len());
    for (part, outcome) in parts.iter().zip(outcomes) {
        let Answered {
            answer,
            ranks: part_ranks,
        } = answers::answer(outcome);
        answered.push(match answer {
            Compared::Default(ask) => defaulted(cx, &problem, &present, part, ask).await?,
            Compared::Shown(shown) => {
                shown_by_defaults(cx, &problem, &present, part, shown).await?
            }
            Compared::Answer(answer) => answer,
        });
        ranks.push(part_ranks);
    }
    let mut decided = Vec::new();
    for answer in answered {
        match answer {
            PartAnswer::Decisions(decisions) => decided.extend(decisions),
            PartAnswer::Failure(failure) => return Err(core_seam::solve_failure(id, failure)),
        }
    }
    decided.extend(
        before
            .undetermined
            .iter()
            .map(|(unknown, reason)| (unknown.clone(), Decision::NotDecided(reason.clone()))),
    );

    if !parts.is_empty() {
        let judged = last_trial::run(cx, &problem, &present, &decided, &parts).await;
        last_trial::checked(&mut decided, &parts, &judged);
    }
    Ok(SolveResult {
        decisions: present
            .iter()
            .map(|unknown| {
                decided
                    .iter()
                    .find(|(named, _)| named == unknown)
                    .cloned()
                    .expect("every present unknown is answered")
            })
            .collect(),
        parts: parts
            .into_iter()
            .zip(ranks)
            .map(|(unknowns, ranks)| PartRanks { unknowns, ranks })
            .collect(),
    })
}

/// The values listed for each unknown of each of `parts`, by its step;
/// none for an unknown nothing lists.
fn listed_for(
    problem: &OwnProblem,
    parts: &[Vec<UnknownName>],
    listed: Option<&ReferenceCandidates>,
) -> Vec<Vec<Option<Vec<Value>>>> {
    parts
        .iter()
        .map(|part| {
            part.iter()
                .map(|name| {
                    let step = before_first_trial::own_unknown(problem, name).step();
                    listed.and_then(|listed| listed.values_at(&step))
                })
                .collect()
        })
        .collect()
}

/// The present unknowns of `group`, in its order: each of a part, and
/// each of undetermined presence, which every trial supposes not
/// assigned.
fn present_of(group: &Group, before: &Before) -> Vec<UnknownName> {
    group
        .unknowns
        .iter()
        .filter(|unknown| {
            before.own.contains(unknown)
                || before
                    .undetermined
                    .iter()
                    .any(|(named, _)| named == *unknown)
        })
        .cloned()
        .collect()
}

/// What acceptance made of each candidate the search `S` proposes for
/// `part`, whose unknowns have the listed values `lists`, one per unknown
/// in its order, under `settings`, each tried once, and what stopped the
/// search; or the solve's answer, where a trial blocks it (D10) or reads a
/// cycle.
async fn tried<S: Search>(
    cx: &Cx,
    problem: &OwnProblem,
    present: &[UnknownName],
    part: &[UnknownName],
    lists: Vec<Option<Vec<Value>>>,
    settings: &ReadSettings,
) -> Result<PartOutcome<UnknownName>, Produced<SolveResult>> {
    let lists: Vec<Vec<Value>> = lists
        .into_iter()
        .map(|list| list.expect("unbuilt_part answered a part with an unlisted unknown"))
        .collect();
    let own: Vec<OwnUnknown<'_>> = part
        .iter()
        .map(|name| before_first_trial::own_unknown(problem, name))
        .collect();
    let Proposals {
        candidates,
        stopped,
    } = S::proposals(&lists, settings);
    let unknowns = own
        .iter()
        .map(|unknown| (unknown.name(), unknown.sort()))
        .collect();
    let mut outcome = PartOutcome::new(unknowns, lists, stopped);
    for candidate in candidates {
        let trial = trials::trial(cx, problem, present, part, &candidate);
        let JudgedTrial {
            judgement,
            verdicts,
        } = acceptance::judge(&trial, problem, &own, Terms::Read).await;
        match judgement {
            Judgement::Fits { closeness, terms } => outcome.fits(Fitting {
                values: candidate,
                closeness,
                terms,
                verdicts,
            }),
            Judgement::TurnedDown { by, unnamed, inner } => {
                outcome.turned_down(candidate, by, unnamed, verdicts, inner);
            }
            Judgement::ShowsNothing(nothing) => {
                outcome.showed_nothing(candidate, nothing, verdicts);
            }
            Judgement::Blocked { by, constraints } => return Err(blocked(by, constraints)),
            Judgement::Cycle => return Err(core_seam::cycle()),
        }
    }
    Ok(outcome)
}

/// The answer of `part`, whose one real unknown `ask` leaves to the
/// default: the stretch finder driven through trials ([`found_by_default`]).
/// A trial that shows nothing gives the part what it showed (C4), at that
/// trial's point: the finder's first such, which no candidate order
/// enters, since the finder's sequence is fixed by the sorted listed values
/// and the fit of each trial. One that blocks the solve or reads a cycle
/// ends it. Each trial's verdicts are kept, so a midpoint that did not fit
/// carries its own.
async fn defaulted(
    cx: &Cx,
    problem: &OwnProblem,
    present: &[UnknownName],
    part: &[UnknownName],
    ask: DefaultAsk<UnknownName>,
) -> Result<PartAnswer<UnknownName>, Produced<SolveResult>> {
    Ok(
        match found_by_default(cx, problem, present, part, &ask).await? {
            ByDefault::Found(found, tried) => PartAnswer::Decisions(ask.answered(*found, &tried)),
            ByDefault::ShowsNothing(shown) => ask.shown_nothing(*shown),
        },
    )
}

/// The answer of `part`, whose open unknowns `shown` leaves not unique:
/// each real one the default would choose shown by the values the default
/// takes with each holding of the others (entries
/// `default-never-ranks-candidates-that-differ-in-an-integer` and
/// `default-never-ranks-across-a-real-unknown-an-objective-leaves-tied`).
/// Every holding's ask runs, though one shows nothing: the asks come in
/// the order the holdings were first held, the order the candidates were
/// tried, so stopping at the first would let that order decide (C5, since
/// #13046). A trial that blocks the solve or reads a cycle in any ask ends
/// it, so it outranks a nothing in another whatever the order. Where any
/// ask's trial showed nothing, the part answers the stronger such trial
/// ([`NothingShown::stronger`]), as it does of its own trials (C4).
async fn shown_by_defaults(
    cx: &Cx,
    problem: &OwnProblem,
    present: &[UnknownName],
    part: &[UnknownName],
    shown: ShownAsk<UnknownName>,
) -> Result<PartAnswer<UnknownName>, Produced<SolveResult>> {
    let mut found = Vec::with_capacity(shown.asks.len());
    let mut kept: Option<NothingShown> = None;
    for (_, asks) in &shown.asks {
        let mut taken = Vec::with_capacity(asks.len());
        for ask in asks {
            match found_by_default(cx, problem, present, part, ask).await? {
                // Each answer listed, so that a new one decides here what
                // it takes: only a value the default claims is taken. The
                // others claim none, and where fewer than two values are
                // taken `ShownAsk::answered` shows the unknown by the
                // candidates left.
                ByDefault::Found(answer, _) => taken.push(match *answer {
                    StretchAnswer::Midpoint { value, .. }
                    | StretchAnswer::MostRoom { value, .. } => Some(value),
                    StretchAnswer::NotUnique(_)
                    | StretchAnswer::NoneFound { .. }
                    | StretchAnswer::MidpointDoesNotFit { .. } => None,
                }),
                ByDefault::ShowsNothing(nothing) => {
                    kept = Some(match kept {
                        Some(kept) => kept.stronger(*nothing),
                        None => *nothing,
                    });
                    taken.push(None);
                }
            }
        }
        found.push(taken);
    }
    Ok(match kept {
        Some(kept) => shown.shown_nothing(kept),
        None => shown.answered(found),
    })
}

/// What the default found for `ask`'s unknown, with each value it tried
/// and the verdicts its trial read; or the trial that showed nothing, its
/// values the whole candidate.
enum ByDefault {
    Found(Box<StretchAnswer>, Vec<(Value, Vec<TrialVerdict>)>),
    ShowsNothing(Box<NothingShown>),
}

/// The stretch finder for `ask`'s unknown driven through trials, each made
/// by the one trial builder and judged by acceptance alone, as any proposal
/// is, but never one of the search's, so no setting counts it. A trial
/// that blocks the solve or reads a cycle ends it. The first trial that
/// shows nothing ends the run too, for the finder cannot go on without a
/// fit verdict: it is returned whole, the candidate's values in the part's
/// order, so a caller folding several runs compares it by the part's value
/// order ([`NothingShown::stronger`]).
async fn found_by_default(
    cx: &Cx,
    problem: &OwnProblem,
    present: &[UnknownName],
    part: &[UnknownName],
    ask: &DefaultAsk<UnknownName>,
) -> Result<ByDefault, Produced<SolveResult>> {
    let own: Vec<OwnUnknown<'_>> = part
        .iter()
        .map(|name| before_first_trial::own_unknown(problem, name))
        .collect();
    let mut finder = StretchFinder::new(ask.listed.clone(), &ask.left);
    let mut tried = Vec::new();
    loop {
        match finder.next() {
            Next::Try(value) => {
                let candidate = ask.candidate(value.clone());
                let trial = trials::trial(cx, problem, present, part, &candidate);
                let JudgedTrial {
                    judgement,
                    verdicts,
                } = acceptance::judge(&trial, problem, &own, Terms::Skipped).await;
                let fits = match judgement {
                    Judgement::Fits { .. } => true,
                    Judgement::TurnedDown { .. } => false,
                    Judgement::ShowsNothing(nothing) => {
                        return Ok(ByDefault::ShowsNothing(Box::new(NothingShown {
                            values: ask.candidate(value),
                            nothing,
                            verdicts,
                        })));
                    }
                    Judgement::Blocked { by, constraints } => return Err(blocked(by, constraints)),
                    Judgement::Cycle => return Err(core_seam::cycle()),
                };
                tried.push((value, verdicts));
                finder.tell(fits);
            }
            Next::End(found) => return Ok(ByDefault::Found(found, tried)),
        }
    }
}

/// The solve blocked by what failed, by its typed steps below the
/// instance (decision D10), naming the constraints whose failure started
/// there.
fn blocked(by: Vec<PathStep>, constraints: Vec<Vec<PathStep>>) -> Produced<SolveResult> {
    core_seam::solve_failure(
        kind_ids::SOLVE,
        reify_eval_instances::SolveFailure::Blocked { by, constraints },
    )
}

/// What ties unknowns into one part (specification 1, "Link"): a
/// constraint that counts for them, which may be read absent; an instance
/// below they reach; a term of an objective they can affect.
#[derive(Debug, Clone, PartialEq)]
enum Link {
    Constraint(ConstraintName),
    Below(Vec<PathStep>),
    Term { objective: usize, term: usize },
}

/// The links among `own`, each with the unknowns of `own` it ties, from
/// the problem's relation.
fn links(problem: &OwnProblem, own: &[UnknownName]) -> Vec<(Link, Vec<UnknownName>)> {
    let relation = problem.relation();
    let mut links: Vec<(Link, Vec<UnknownName>)> = Vec::new();
    let mut tie = |link: Link, unknown: &UnknownName| match links
        .iter_mut()
        .find(|(listed, _)| *listed == link)
    {
        Some((_, tied)) => {
            if !tied.contains(unknown) {
                tied.push(unknown.clone());
            }
        }
        None => links.push((link, vec![unknown.clone()])),
    };
    for unknown in own {
        let Some(reach) = relation.of_unknown(unknown) else {
            continue;
        };
        for constraint in &reach.constraints {
            tie(Link::Constraint(constraint.clone()), unknown);
        }
        for below in &reach.below {
            tie(Link::Below(below.steps.clone()), unknown);
        }
    }
    for (objective, relation) in relation.objectives.iter().enumerate() {
        for (term, affected) in relation.terms.iter().enumerate() {
            for unknown in affected
                .affected_by
                .unknowns
                .iter()
                .filter(|u| own.contains(u))
            {
                tie(Link::Term { objective, term }, unknown);
            }
        }
    }
    links
}

/// The facts that decide the kind of `part`, one per unknown: its sort,
/// and whether candidates are listed for it.
fn part_members(
    problem: &OwnProblem,
    part: &[UnknownName],
    lists: &[Option<Vec<Value>>],
) -> Vec<PartMember> {
    part.iter()
        .zip(lists)
        .map(|(name, list)| PartMember {
            sort: before_first_trial::own_unknown(problem, name).sort(),
            listed: list.is_some(),
        })
        .collect()
}

/// The facts that decide the kind of `group`, one per unknown: whether the
/// problem's relation marks it, and whether it is a pose.
fn members(group: &Group, problem: &OwnProblem) -> Vec<GroupMember> {
    let relation = problem.relation();
    let marked = group
        .unknowns
        .first()
        .and_then(|first| relation.group_of(first))
        .map_or(&[][..], |related| related.marked.as_slice());
    group
        .unknowns
        .iter()
        .map(|unknown| GroupMember {
            marked: marked.contains(unknown),
            pose: problem
                .unknowns()
                .any(|own| own.name() == *unknown && own.placement().is_some()),
        })
        .collect()
}

#[cfg(test)]
mod tests;
