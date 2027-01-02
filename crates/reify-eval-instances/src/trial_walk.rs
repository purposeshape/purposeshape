//! The walk under a trial (PRD solve-on-the-core 5.1; built by β, #11835,
//! from the test solver's walk of instance plan 5.6): what a solve's body
//! reads through the view of one trial, and that trial ([`Trial`]) with
//! its one constructor.
//!
//! A trial supposes only the body's own unknowns ([`OwnUnknown`]), each
//! with the content its cell will hold ([`Supposed::cell_result`], which
//! for a decision is [`Decision::cell_result`], the function the unknown's
//! cell answers with): Leo's ruling of 2026-12-15 (esc-11425-3), contract
//! O18.
//!
//! The walk reads, through the trial, the verdict of each constraint the
//! owner's problem lists, a forall block's per element; the same for each
//! instance below the owner that is present, a sub, a connector or an
//! element of a collection, found through its own problem read through the
//! view; the same for each instance made by a constraint read or by a cell
//! of the instance a verdict is about; and the same for each instance made
//! by a call holding one of the constructor `auto`s a visited instance's
//! problem lists, once the cell holding the call is read. A cell read from
//! outside the owner, through the writer, is not walked, nor is an
//! instance a cell opens, and the owner's summary is never read. Each
//! instance is visited once, however many reads find it.
//!
//! Every read the walk makes to find what to read is recorded as a
//! [`Reading`], in the order it was made, and shown to the caller's
//! `stop_at`, which alone decides whether the walk goes on: the walk never
//! stops of itself at a read that fails. A read that gave nothing to read
//! further (absent, failed, or of undetermined presence) is recorded and
//! passed over. The decision of an unknown of an instance visited below the
//! owner is read only when asked for by name ([`inner_decision`]), so a
//! caller runs no inner solve it does not ask about.
//!
//! The walk of a part ([`walk_part`]; γ₂, #11837) is the same walk, and
//! what it visits is its one difference: by the relation (PRD 5.3), as
//! `part_reach` composes it. At the owner and at each instance below that
//! the part reaches, it reads only the constraints that count for the part
//! there, and of a forall block only the verdicts that do, and visits only
//! the instances one level below that it reaches, including an instance a
//! `let` makes that no constraint reads; below an instance it reaches whole,
//! it visits every instance one level below, a `let`-made one included,
//! whether or not a source reaches it. It follows
//! each undetermined verdict's cause through the trial to where its gap
//! starts (`cause_follow`) before `stop_at` is shown the verdict, and keeps
//! what the part reaches at each instance it visits. So whether the part
//! can affect a place a gap starts at ([`Walked::part_can_affect`]) is a
//! lookup in the walk's own composition. The reads that follow a cause (of
//! cells, problems and made lists) are not readings: none is recorded or
//! shown to `stop_at`, and whether it depended on the trial is not
//! reported, so [`Walked::readings`] is not all a part's trial depended
//! on. Where a structure read finds the presence of an instance undetermined,
//! the walk cannot enter it, and says with the read what the source tells of
//! its inside ([`StructureSeen::unread`]): whether it may hold a constraint,
//! and what is known of the terms of its objectives (#13325). That takes no
//! read.
//!
//! A walk of a part reads more only when asked ([`Asks`]; leaf ε₁
//! #11838, D9): with measures, the measure of each verdict that gave a
//! value, right after it and before `stop_at` is shown the verdict
//! ([`VerdictSeen::measure`]); with terms, at each instance it enters,
//! after its constraints, the cell of each objective term the part uses
//! there ([`PartReach::uses`]), kept in [`Walked::terms`] and not as
//! readings, since no stop rule judges a term. Each term names its
//! objective's line, and the part's unknowns that read that objective
//! directly; an undefined one's cause is followed to where its gap starts,
//! by reads that, like a verdict's, are not readings (leaf ζ #11842).
//! Asked nothing, it makes exactly the reads it made before; [`walk`]
//! never asks.
//!
//! INVARIANT: a walk stops at the first read its `stop_at` answers true
//! for, and makes no read after it: [`Walked::readings`] are every read it
//! made up to and including that one, in the order made, and
//! [`Walked::stopped`] says it stopped. What a solve's body reads through
//! the trial is what it depends on, so a body that stops at the first
//! verdict turning its trial down depends on no constraint read after it,
//! and an edit of only those re-runs no body. The walk probe (solve_probe)
//! pins both halves in
//! `trial_walk::tests::the_walk_reads_every_verdict_past_one_that_fails`:
//! with no stop it reads three verdicts in order, and stopped at the first
//! violated one it reads that one alone.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use reify_core::PathStep;
use reify_eval_core::{Cx, Failure, Kind, Ref, Step};

use crate::affect::Place as RelationPlace;
use crate::before_trial::{self, OwnProblem, OwnUnknown};
use crate::cause::{Cause, Class};
use crate::cause_follow::{
    self, FailureFollowing, FailureGot, FailureNext, FailureWanted, FollowerSeam, Following, Placed,
};
use crate::cell_result::CellResult;
use crate::constraint_name::{
    ConstraintName, Located, PlaceName, TermCause, TermName, TermValue, UnknownName,
};
use crate::core_seam::{self, Read, Supposition};
use crate::decision::{Decision, Supposed};
use crate::declarations::MadeList;
use crate::elements::Elements;
use crate::forall_block::{BlockElements, ForallBlockKind};
use crate::forall_values::{BlockValues, ForallValuesKind};
use crate::measured::{MeasureTree, Measured};
use crate::objective_line::{ObjectiveLine, Writer};
use crate::part_reach::{self, Affects, DirectBelow, DirectReach, PartReach};
use crate::presence::PresenceUndetermined;
use crate::problem::{ChildInstances, ConstraintShape, Problem, ProblemObjective, UnknownAt};
use crate::relation_index::RelationIndex;
use crate::solve_failure::{SolveFailure, SolvesOwn};
use crate::step_map;
use crate::trial_verdict::{TrialState, TrialVerdict};
use crate::unread::Unread;
use crate::verdict::{Verdict, VerdictState};

/// A view a solve's body opened supposing its own unknowns' cells: one
/// trial of the solve. Dropping it closes the view. Its field is this
/// module's alone and [`Trial::supposing`] is its one constructor, so no
/// code, in this crate or outside it, makes a trial that supposes any
/// other place (Leo's ruling of 2026-12-15, esc-11425-3).
pub struct Trial<'a> {
    view: Supposition<'a>,
}

impl<'a> Trial<'a> {
    /// The trial supposing each of the body's own unknowns `own` to hold
    /// what its cell will hold under what is supposed of it: a decision as
    /// its cell reads one, or nothing assigned in this trial. Each cell is
    /// at the unknown's own step below the body's instance.
    ///
    /// # Panics
    ///
    /// If an unknown is supposed twice, naming it; or if a decided value is
    /// undefined, which [`crate::Decided::new`] already refuses, or a
    /// candidate is.
    // G-allow: a solve's body opens each of its trials with it (reify-eval-solve)
    pub fn supposing<'p>(
        cx: &'a Cx,
        own: impl IntoIterator<Item = (OwnUnknown<'p>, Supposed)>,
    ) -> Self {
        let mut steps: Vec<Step> = Vec::new();
        let mut cells = Vec::new();
        for (unknown, supposed) in own {
            let step = unknown.step();
            assert!(
                !steps.contains(&step),
                "the unknown {:?} is supposed twice in one trial",
                unknown.name().typed()
            );
            let value = match &supposed {
                Supposed::Decision(Decision::Decided(decided)) => Some(decided.value()),
                Supposed::Candidate(value) => Some(value),
                Supposed::Decision(Decision::NotDecided(_)) | Supposed::NotAssigned => None,
            };
            assert!(
                value.is_none_or(|value| !value.is_undef()),
                "a trial supposes a decided value defined: {:?}",
                unknown.name().typed()
            );
            cells.push((
                before_trial::below_instance([&step]),
                supposed.cell_result(),
            ));
            steps.push(step);
        }
        Trial {
            view: core_seam::suppose(cx, cells),
        }
    }

    /// What the read at `at` gave through the trial's view, and whether it
    /// depended on what the view supposes.
    pub(crate) async fn read<T: reify_eval_core::Value>(&self, at: &Ref) -> (Read<T>, bool) {
        self.view.read(at).await
    }

    /// As [`Trial::read`], with the core's failure where the read failed.
    async fn read_failing<T: reify_eval_core::Value>(
        &self,
        at: &Ref,
    ) -> (Read<T>, Option<Failure>, bool) {
        self.view.read_failing(at).await
    }
}

/// One read the walk made through a trial.
#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    /// A constraint's verdict.
    Verdict(VerdictSeen),
    /// A read that finds what to read next.
    Structure(StructureSeen),
}

/// What a constraint's verdict was through the trial.
#[derive(Debug, Clone, PartialEq)]
pub struct VerdictSeen {
    pub constraint: ConstraintName,
    pub seen: Seen,
    /// Whether the read depended on what the trial supposes.
    pub depended: bool,
    /// Its measure, read right after a verdict that gave a value where a
    /// walk of a part is asked for measures ([`Asks`]); none otherwise.
    pub measure: Option<Measure>,
    /// Where its gap starts: some for each undetermined verdict a walk of a
    /// part ([`walk_part`]) reads, none otherwise.
    pub gap: Option<Gap>,
}

/// Where an undetermined verdict's gap starts, its cause followed through
/// the trial (PRD solve-on-the-core 5.3, leaf γ₂ #11837): its first hop,
/// what the verdict itself read that was undefined, and the places its gap
/// starts at, each once. An undefined term's gap is followed the same way
/// from the term's cell, and has no first hop ([`TermSeen::gap`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    first_hop: Vec<PlaceName>,
    starts: Vec<PlaceName>,
}

impl Gap {
    /// A gap that starts at the node at `node` alone, with no first hop:
    /// where a gap's cause cannot be followed.
    fn at(node: Vec<Step>) -> Self {
        Gap {
            first_hop: Vec::new(),
            starts: vec![PlaceName::new(node, Located::Below)],
        }
    }

    /// What the verdict itself read that was undefined: read by the walk
    /// probe's tests (solve_probe) alone, as a solve's acceptance reads
    /// only the starts.
    #[cfg(test)]
    pub(crate) fn first_hop(&self) -> &[PlaceName] {
        &self.first_hop
    }

    /// Where the gap starts.
    // G-allow: a solve's acceptance asks whether its part can affect each
    pub fn starts(&self) -> &[PlaceName] {
        &self.starts
    }
}

/// What a verdict read gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Satisfied,
    Violated,
    /// Undetermined, with its own cause, one hop.
    Undetermined {
        class: Class,
        cause: VerdictCause,
    },
    Absent,
    /// Of undetermined presence; a walk of a part gives its gap
    /// ([`VerdictSeen::gap`]), its first undefined guard cell's cause
    /// followed.
    PresenceUndetermined(Class),
    /// Failed, followed to where the failure starts.
    Failed(FailedSeen),
}

/// A verdict as a solve reports it at a trial (PRD 5.8, leaf η #11843);
/// defined here so that `trial_verdict` imports nothing of the walk.
impl TrialVerdict {
    /// The verdict the walk read as `verdict`.
    // G-allow: a solve's acceptance reports each verdict of a trial with it (reify-eval-solve)
    pub fn of(verdict: &VerdictSeen) -> Self {
        let starts = || {
            verdict
                .gap
                .as_ref()
                .map_or_else(Vec::new, |gap| gap.starts().to_vec())
        };
        let state = match &verdict.seen {
            Seen::Satisfied => TrialState::Satisfied,
            Seen::Violated => TrialState::Violated,
            Seen::Undetermined { class, .. } => TrialState::Undetermined {
                class: *class,
                starts: starts(),
            },
            Seen::Absent => TrialState::Absent,
            Seen::PresenceUndetermined(class) => TrialState::PresenceUndetermined(*class),
            Seen::Failed(failed) => TrialState::Failed {
                starts: failed.starts().to_vec(),
            },
        };
        TrialVerdict {
            constraint: verdict.constraint.clone(),
            state,
        }
    }
}

/// A failed verdict, followed through the trial while what failed is the
/// core's blocked-by at a ref, each ref placed below the owner as a cause's
/// is (`cause_follow`), to the node where the failure starts. A walk of no
/// part ([`walk`]) does not follow it: it starts at the verdict. Opaque
/// like [`VerdictCause`], so the core's failure stays this crate's (D2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedSeen {
    starts: Vec<PlaceName>,
    /// A solve's own failure where the failure starts.
    own: Option<SolvesOwn>,
}

impl FailedSeen {
    /// The failure `failure` of the node where it starts, `start`
    /// ([`FailedSeen::ended`]).
    fn of(start: PlaceName, failure: &Failure) -> Self {
        let at = start.steps().to_vec();
        Self::ended(start, &at, failure)
    }

    /// The failure `failure` of the node at `at` below the owner, starting
    /// at `start`. A solve's own failure is read at the unknown's cell,
    /// which shares it, or at its decision, so the solving instance is that
    /// node's ([`cause_follow::solving_instance`]): below the owner, the
    /// failure is named from the owner ([`SolveFailure::below`]); a start
    /// outside the owner, or one that could not be placed, names no
    /// instance below it, and keeps the failure as it is. The start is the
    /// node itself, except for a constraint the solve names as blocking it,
    /// which starts where the solve's failure does (`cause_follow`).
    fn ended(start: PlaceName, at: &[Step], failure: &Failure) -> Self {
        let own = match SolveFailure::own_of(failure) {
            Some(SolvesOwn::Solve(own)) if start.located() == Located::Below => {
                let instance = cause_follow::solving_instance(at);
                Some(SolvesOwn::Solve(own.below(&instance)))
            }
            own => own,
        };
        Self {
            starts: vec![start],
            own,
        }
    }

    /// Where the failure starts: a node below the owner; outside it, a name
    /// of its writer; or, where a ref could not be placed, an unresolved
    /// start at the node that read it, never dropped.
    // G-allow: a solve's acceptance asks whether its part can affect each
    pub fn starts(&self) -> &[PlaceName] {
        &self.starts
    }

    /// The failure a solve described where it starts, which shows nothing
    /// of a trial (C4), named from the walk's owner where it starts below
    /// it: what a `Blocked` names below the owner, or at the owner's writer
    /// ([`SolveFailure::below`]); none for the cycle
    /// ([`FailedSeen::is_cycle`]) and every other failure.
    // G-allow: a solve's acceptance tells an inner solve's own failure by it
    pub fn solves_own(&self) -> Option<SolveFailure> {
        match &self.own {
            Some(SolvesOwn::Solve(failure)) => Some(failure.clone()),
            Some(SolvesOwn::Cycle) | None => None,
        }
    }

    /// Whether the failure where it starts is the core's cycle.
    // G-allow: a solve's acceptance tells a cycle by it
    pub fn is_cycle(&self) -> bool {
        self.own == Some(SolvesOwn::Cycle)
    }
}

/// An undetermined verdict's own cause, one hop: what the verdict read
/// that was undefined, relative to the constraint's bindings. It is opaque
/// and shows equality alone, so the core refs and binding names it holds
/// stay this crate's (decision D2). A walk of a part follows it further,
/// through the trial, to where the gap starts ([`VerdictSeen::gap`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictCause(Cause);

/// A constraint's measure as the walk read it (PRD solve-on-the-core 5.6,
/// leaf ε₁ #11838).
#[derive(Debug, Clone, PartialEq)]
pub enum Measure {
    /// The constraint is no combination of numeric comparisons.
    None,
    /// Its comparisons, with both sides, under the connectives as written.
    Of(MeasureTree),
    /// The read of the measure gave no value although the verdict did:
    /// the measure is not there, as below the built-in verdict on
    /// arguments.
    Absent,
    /// Whether the measure is there is undetermined, of this class.
    PresenceUndetermined(Class),
    /// The read of the measure failed.
    Failed,
}

/// What a walk of a part reads beside its verdicts and structure, each
/// only when asked, so a walk asked nothing makes exactly the reads it
/// made before (D9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asks {
    /// Each verdict's measure, read right after a verdict that gave a
    /// value.
    pub measures: bool,
    /// The cells of the objective terms the part uses, at each instance
    /// entered, after its constraints.
    pub terms: bool,
}

impl Asks {
    /// Nothing beside the verdicts and structure: what this crate's
    /// `walk` and the walk probe (solve_probe) ask.
    pub(crate) const NOTHING: Asks = Asks {
        measures: false,
        terms: false,
    };
}

/// A term's cell a walk of a part read through its trial: not a reading,
/// since no stop rule judges a term.
#[derive(Debug, Clone, PartialEq)]
pub struct TermSeen {
    pub term: TermName,
    /// The objective the term is of, as a solve's comparison names it: its
    /// line, sense, writer and braces instance (leaf ζ #11842).
    pub objective: ObjectiveLine,
    /// The term's text, where it is its objective's whole expression: the
    /// objective's expression's source text, as the instance's problem
    /// records it (`ProblemObjective::text`), where the objective is this
    /// one term (leaf η #11843). A term's cell holds its subexpression with
    /// its constant factors and its sign, and a `let` changes no answer, so
    /// an objective of one term has exactly that term's value: the line
    /// `minimize t * load`, with `load` constant, is the term `t` scaled by
    /// `load`, and its text is `t * load`. None for each term of an
    /// objective of several: nothing re-renders an expression.
    pub text: Option<Arc<str>>,
    pub value: TermValue,
    /// Whether the read depended on what the trial supposes.
    pub depended: bool,
    /// Where its gap starts, for a term undefined through the trial, its
    /// cause followed as an undetermined verdict's is (`cause_follow`);
    /// none for any other term (leaf ζ #11842).
    pub gap: Option<Gap>,
    /// The part's unknowns that read the term's objective directly, in the
    /// part's order, each composed down to the term's instance as the
    /// part's reach is, by the routes that read it directly
    /// ([`part_reach::DirectReach`]; specification 1, "Reads directly").
    pub read_directly_by: Vec<UnknownName>,
}

/// A read that finds what to read next, and what it gave.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureSeen {
    pub at: Place,
    pub read: Structure,
    pub fate: Fate,
    /// Where its gap starts: some for each structure read of undetermined
    /// presence a walk of a part ([`walk_part`]) reads, as
    /// [`VerdictSeen::gap`] is, none otherwise. A structure read carries no
    /// "depended on the trial" flag: that flag is sound only as "cannot
    /// affect", so a solve judges a structure read by where it starts
    /// ([`Walked::part_can_affect`]), as it judges a verdict.
    pub gap: Option<Gap>,
    /// What may be inside what the read did not find, as the source says it:
    /// some for each structure read of undetermined presence a walk of a part
    /// reads, as the gap is, none otherwise.
    pub unread: Option<Unread>,
}

/// Where a structure read was made, below the owner; how an instance is
/// laid out stays this crate's, so it shows nothing but equality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place(Vec<Step>);

impl Place {
    /// The place the read is of, typed below the owner: an instance's
    /// problem by the instance, a made list by the node that made it
    /// (`step_map::place_of`). Read by the gap probe's tests alone.
    #[cfg(test)]
    pub(crate) fn typed(&self) -> Vec<PathStep> {
        typed(step_map::place_of(&self.0))
    }
}

/// What a structure read reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Structure {
    /// An instance's problem.
    Problem,
    /// A forall block's elements or values.
    Block,
    /// The list of what a constraint or a cell made.
    MadeList,
    /// The cell holding a call that makes an instance from an `auto`.
    MakerCell,
    /// A collection's elements.
    Elements,
}

/// What a structure read gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    Read,
    Absent,
    /// Of undetermined presence; a walk of a part gives its gap
    /// ([`StructureSeen::gap`]) and what may be inside
    /// ([`StructureSeen::unread`]).
    PresenceUndetermined(Class),
    /// Failed, followed to where the failure starts, as a verdict's is.
    Failed(FailedSeen),
}

/// What a walk read, and whether its caller stopped it.
#[derive(Debug, Clone)]
pub struct Walked {
    readings: Vec<Reading>,
    stopped: bool,
    /// Each instance the walk entered, the owner first, in the order
    /// entered.
    entered: Vec<Entered>,
    /// Each place a gap reached that an entered instance's relation does
    /// not list, or that could not be placed, each once: recorded for the
    /// walk probe's tests alone (`Walked::unlisted`).
    #[cfg(test)]
    unlisted: Vec<PlaceName>,
    /// Each term cell read, where terms were asked, in the order read.
    terms: Vec<TermSeen>,
}

/// An instance a walk entered: its steps below the owner (none for the
/// owner), its problem, and, for a walk of a part, what the part reaches
/// there.
#[derive(Debug, Clone)]
struct Entered {
    at: Vec<Step>,
    problem: EnteredProblem,
    reach: Option<PartReach>,
}

/// An entered instance's problem, shared and never copied: the owner's as
/// the body holds it, or one read through the trial.
#[derive(Debug, Clone)]
enum EnteredProblem {
    Owner(OwnProblem),
    Read(Arc<Problem>),
}

impl EnteredProblem {
    fn get(&self) -> &Problem {
        match self {
            EnteredProblem::Owner(owner) => owner.as_problem(),
            EnteredProblem::Read(problem) => problem,
        }
    }
}

impl Walked {
    /// Every read, in the order made.
    // G-allow: a solve's body judges a trial by them (reify-eval-solve)
    pub fn readings(&self) -> &[Reading] {
        &self.readings
    }

    /// Whether `stop_at` stopped the walk.
    // G-allow: the solve seam's public walk; its tests read it through the test-only walk probe (solve_probe)
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// Each term cell a walk of a part asked for terms read, at each
    /// instance it entered, in the order read: the terms the part uses
    /// there ([`Asks::terms`]).
    pub fn terms(&self) -> &[TermSeen] {
        &self.terms
    }

    /// Whether the part a [`walk_part`] walked can affect `place`, a first
    /// hop or a start of a gap it gave (specification 2.1). At an instance
    /// the walk entered, as the part reaches it there, which the walk kept
    /// when it entered it. At one it never entered, yes where the part can
    /// affect that instance itself, as what holds it names it, as with an
    /// element past a collection's count the part moves; failing that, yes
    /// where the part reaches toward the instance (`stop_at` stopped the
    /// walk first, or the instance's problem gave no value through the
    /// trial), and no where it reaches none of it. No for a place outside
    /// the owner. Yes where the place's instance's relation does not list
    /// it or the place could not be placed, for where it cannot tell, an
    /// unknown can affect; only those are recorded (`Walked::unlisted`, test-only).
    /// After [`walk`], which walks no part, it is false.
    // G-allow: a solve's acceptance asks it of each gap's start
    pub fn part_can_affect(&self, place: &PlaceName) -> bool {
        match self.affects(place) {
            Answer::Yes | Answer::Unlisted | Answer::Unentered => true,
            Answer::No => false,
        }
    }

    /// Each place a gap reached that an entered instance's relation does
    /// not list, or that could not be placed, each once, in the order the
    /// gaps were read: a defect of the relation, which tests require empty,
    /// so it is loud in a test rather than in a user's solve. A place in an
    /// instance the walk never entered is not one: [`Walked::part_can_affect`]
    /// answers it true without listing it, whether `stop_at` stopped the
    /// walk first or that instance's problem gave no value through the
    /// trial. A test-only record: no solve reads it, so it is kept only
    /// where the walk probe's tests (solve_probe) require it empty.
    #[cfg(test)]
    pub(crate) fn unlisted(&self) -> &[PlaceName] {
        &self.unlisted
    }

    /// Whether the part can affect `place`: no outside the owner; unlisted
    /// where it cannot be placed; otherwise as [`Walked::affects_at`]
    /// answers for the instance holding it.
    fn affects(&self, place: &PlaceName) -> Answer {
        match place.located() {
            Located::Outside => Answer::No,
            Located::Unresolved => Answer::Unlisted,
            Located::Below => match part_reach::held(place.steps()) {
                Some((instance, held)) => self.affects_at(&instance, &held),
                None => Answer::Unlisted,
            },
        }
    }

    /// Whether the part can affect `held`, a place of the instance at
    /// `instance`, in this order: no where the walk entered no instance on
    /// the way down to it with a part's reach (a walk of everything);
    /// where it entered that instance, as the part reaches it there
    /// ([`PartReach::affects`]); otherwise as [`Walked::unentered`]
    /// answers from the nearest instance above it the walk entered.
    fn affects_at(&self, instance: &[Step], held: &RelationPlace) -> Answer {
        let nearest = self
            .entered
            .iter()
            .filter(|entered| instance.starts_with(&entered.at))
            .max_by_key(|entered| entered.at.len());
        let Some(Entered {
            at,
            problem,
            reach: Some(reach),
        }) = nearest
        else {
            return Answer::No;
        };
        let relation = &problem.get().relation;
        if at.len() == instance.len() {
            reach.affects(relation, held).into()
        } else {
            let reached = reach.reaches_toward(relation, &typed(&instance[at.len()..]));
            self.unentered(instance, reached)
        }
    }

    /// Whether the part can affect a place of the instance at `instance`,
    /// which the walk never entered, where `reached` says whether the part
    /// reaches toward it from the nearest instance above it the walk
    /// entered: yes where the part can affect the instance itself, as what
    /// holds it names it (an element of a collection whose count the part
    /// moves, absent from the trial, is one); otherwise unentered where it
    /// reaches toward it, and no where it reaches none of it.
    fn unentered(&self, instance: &[Step], reached: bool) -> Answer {
        if let Some((holder, itself)) = part_reach::held(instance)
            && self.affects_at(&holder, &itself) == Answer::Yes
        {
            Answer::Yes
        } else if reached {
            Answer::Unentered
        } else {
            Answer::No
        }
    }

    /// Each place the gaps and failures of its readings, verdicts and
    /// structure reads alike, reached that an entered instance's relation
    /// does not list, or that could not be placed, each once.
    #[cfg(test)]
    fn unlisted_places(&self) -> Vec<PlaceName> {
        let mut unlisted: Vec<PlaceName> = Vec::new();
        let gaps = self.readings.iter().filter_map(|reading| match reading {
            Reading::Verdict(VerdictSeen { gap: Some(gap), .. })
            | Reading::Structure(StructureSeen { gap: Some(gap), .. }) => Some(gap),
            _ => None,
        });
        let failed = self.readings.iter().filter_map(|reading| match reading {
            Reading::Verdict(VerdictSeen {
                seen: Seen::Failed(failed),
                ..
            })
            | Reading::Structure(StructureSeen {
                fate: Fate::Failed(failed),
                ..
            }) => Some(failed.starts()),
            _ => None,
        });
        let places = gaps
            .flat_map(|gap| gap.first_hop.iter().chain(&gap.starts))
            .chain(failed.flatten());
        for place in places {
            if self.affects(place) == Answer::Unlisted && !unlisted.contains(place) {
                unlisted.push(place.clone());
            }
        }
        unlisted
    }
}

/// What a walk of a part answers for a place a gap reached: the walk's own
/// answer, beside what one instance's relation answers
/// ([`part_reach::Affects`]), since whether the walk entered the instance
/// holding the place is the walk's fact, not the relation's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// The part can affect it.
    Yes,
    /// The part cannot affect it.
    No,
    /// The relation of the entered instance holding it does not list it,
    /// or it could not be placed: a defect of the relation, which
    /// `Walked::unlisted` records in a test. The part is taken to affect it.
    Unlisted,
    /// It is in an instance the walk never entered that the part reaches
    /// toward. The part is taken to affect it, and it is not recorded.
    Unentered,
}

impl From<Affects> for Answer {
    fn from(affects: Affects) -> Self {
        match affects {
            Affects::Yes => Answer::Yes,
            Affects::No => Answer::No,
            Affects::Unlisted => Answer::Unlisted,
        }
    }
}

/// An unknown's decision below the owner, read through the trial.
#[derive(Debug, Clone, PartialEq)]
pub struct InnerDecision {
    pub unknown: UnknownName,
    pub read: DecisionSeen,
}

/// What a decision read gave.
#[derive(Debug, Clone, PartialEq)]
pub enum DecisionSeen {
    Decision(Decision),
    Absent,
    PresenceUndetermined(Class),
    /// Its solve's own failure, which a reader shares rather than is
    /// blocked by ([`SolveFailure::is_solves_own`]), named from the walk's
    /// owner ([`SolveFailure::below`]).
    SolvesOwn(SolveFailure),
    /// Its solve is on a cycle.
    Cycle,
    Failed,
}

/// The walk of the owner, whose problem is `owner`, and of every instance
/// found below it, through `trial`, until `stop_at` says to stop at a
/// reading it was just shown.
// G-allow: the solve seam's public walk; its tests judge each trial through it in the test-only walk probe (solve_probe)
pub async fn walk(
    trial: &Trial<'_>,
    owner: &OwnProblem,
    stop_at: impl FnMut(&Reading) -> bool,
) -> Walked {
    Walk::new(trial, stop_at, None, Asks::NOTHING)
        .walked(owner)
        .await
}

/// The walk of the part `part` of the owner's unknowns, whose problem is
/// `owner`, through `trial`, until `stop_at` says to stop at a reading it
/// was just shown: at each instance the part reaches, the constraints that
/// count for it, each undetermined verdict's cause followed to where its
/// gap starts, before `stop_at` is shown it; then each instance one level
/// below that it reaches (`part_reach`). The reads that follow a cause are
/// not readings: none is recorded or shown to `stop_at`, and whether it
/// depended on the trial is not reported. What `asks` asks is read beside
/// them ([`Asks`]).
// G-allow: a solve's body judges each trial of a part through it (reify-eval-solve)
pub async fn walk_part(
    trial: &Trial<'_>,
    owner: &OwnProblem,
    part: &[OwnUnknown<'_>],
    asks: Asks,
    stop_at: impl FnMut(&Reading) -> bool,
) -> Walked {
    let names: Vec<UnknownName> = part.iter().map(OwnUnknown::name).collect();
    let walked = Walk::new(trial, stop_at, Some(Part::of(&names)), asks)
        .walked(owner)
        .await;
    #[cfg(test)]
    let walked = Walked {
        unlisted: walked.unlisted_places(),
        ..walked
    };
    walked
}

/// The decision of the unknown that `place` names, read through `trial`,
/// where it is an unknown of an instance `walked` visited below the owner. No
/// other decision is read: a trial that read one its judgement does not use
/// would rest on that unknown's solve, and could wait on it for nothing
/// (#13156).
// G-allow: a solve's body tells an inner "none found" from an inner "no value fits" through it (reify-eval-solve)
pub async fn inner_decision(
    trial: &Trial<'_>,
    walked: &Walked,
    place: &PlaceName,
) -> Option<InnerDecision> {
    let named = place.typed();
    let (at, step) =
        inner_unknowns(walked).find(|(at, step)| typed(&joined(at, [step])) == named)?;
    Some(decision_of(trial, at, &step).await)
}

/// The decision of each unknown of each instance `walked` visited below the
/// owner, read through `trial`, in the order of [`inner_unknowns`].
#[cfg(test)]
pub(crate) async fn inner_decisions(trial: &Trial<'_>, walked: &Walked) -> Vec<InnerDecision> {
    let mut decisions = Vec::new();
    for (at, step) in inner_unknowns(walked) {
        decisions.push(decision_of(trial, at, &step).await);
    }
    decisions
}

/// Each unknown of each instance `walked` visited below the owner: the
/// instance, by steps below the owner, and the unknown's step below it, in
/// the order the walk visited them and each problem lists them.
fn inner_unknowns(walked: &Walked) -> impl Iterator<Item = (&[Step], Step)> {
    walked
        .entered
        .iter()
        .filter(|entered| !entered.at.is_empty())
        .flat_map(|Entered { at, problem, .. }| {
            let unknowns = problem.get().unknowns.iter();
            unknowns.map(move |unknown| (at.as_slice(), unknown.step()))
        })
}

/// The decision of the unknown at `step` below the instance at `at`, read
/// through `trial` at `<at>/solves/<step>`.
async fn decision_of(trial: &Trial<'_>, at: &[Step], step: &Step) -> InnerDecision {
    let decision_at = joined(at, [&step_map::solves(), step]);
    let read = match trial
        .read_failing::<Decision>(&before_trial::below_instance(&decision_at))
        .await
    {
        (Read::Value(decision), _, _) => DecisionSeen::Decision((*decision).clone()),
        (Read::Absent, _, _) => DecisionSeen::Absent,
        (Read::PresenceUndetermined(class), _, _) => DecisionSeen::PresenceUndetermined(class),
        (Read::Failed, failure, _) => match failure.as_ref().and_then(SolveFailure::own_of) {
            Some(SolvesOwn::Cycle) => DecisionSeen::Cycle,
            // `at` is the solving instance.
            Some(SolvesOwn::Solve(failure)) => DecisionSeen::SolvesOwn(failure.below(at)),
            None => DecisionSeen::Failed,
        },
    };
    InnerDecision {
        unknown: UnknownName::below_owner(joined(at, [step])),
        read,
    }
}

/// The caller stopped the walk.
struct Stopped;

/// One trial's walk: the instances still to visit, every instance found so
/// far, each by its steps below the owner, and what was read. What it
/// visits is its one axis: everything found, or, for a part, what the part
/// reaches.
struct Walk<'t, 'cx, F> {
    trial: &'t Trial<'cx>,
    stop_at: F,
    readings: Vec<Reading>,
    pending: Vec<Vec<Step>>,
    found: HashSet<Vec<Step>>,
    /// The instance each instance found was found from, by steps below the
    /// owner: for a sub or an element, its declarer, which wrote its braces.
    found_from: HashMap<Vec<Step>, Vec<Step>>,
    entered: Vec<Entered>,
    part: Option<Part>,
    asks: Asks,
    terms: Vec<TermSeen>,
}

/// What a walk of a part keeps as it goes: what the part reaches at each
/// instance found, and what it reaches one level below each instance
/// entered; the same for what each of its unknowns reaches directly.
struct Part {
    reach: HashMap<Vec<Step>, PartReach>,
    below: HashMap<Vec<Step>, Vec<(Vec<PathStep>, PartReach)>>,
    direct: HashMap<Vec<Step>, DirectReach>,
    direct_below: HashMap<Vec<Step>, DirectBelow>,
}

impl Part {
    /// The part made of the owner's unknowns `names`.
    fn of(names: &[UnknownName]) -> Self {
        Self {
            reach: HashMap::from([(Vec::new(), PartReach::of_part(names))]),
            below: HashMap::new(),
            direct: HashMap::from([(Vec::new(), DirectReach::of_part(names))]),
            direct_below: HashMap::new(),
        }
    }

    /// What each unknown of the part reaches directly of the instance at
    /// `at`, found from the entered instance at `from`; each reaching it
    /// whole where the walk kept nothing below `from`, for where it cannot
    /// tell, it counts.
    fn direct_of(&self, from: &[Step], at: &[Step]) -> DirectReach {
        match (self.direct_below.get(from), at.get(from.len()..)) {
            (Some(below), Some(steps)) => below.at(&typed(steps)),
            _ => self.direct_whole(),
        }
    }

    /// Each unknown of the part reaching an instance whole.
    fn direct_whole(&self) -> DirectReach {
        self.direct
            .get(&Vec::new())
            .cloned()
            .unwrap_or_default()
            .whole()
    }

    /// What the part reaches of the instance at `at`, found from the
    /// visited instance at `from`; none where it reaches none of it.
    fn reach_of(&self, from: &[Step], at: &[Step]) -> Option<PartReach> {
        let reach = self.reach.get(from)?;
        let below = self.below.get(from).map_or(&[][..], Vec::as_slice);
        part_reach::reach_at(reach, below, &typed(at.get(from.len()..)?))
    }

    /// Whether the part may reach an instance at or below the member at
    /// `at`, of the visited instance at `from`.
    fn may_reach(&self, from: &[Step], at: &[Step]) -> bool {
        if self.reach.get(from) == Some(&PartReach::Whole) {
            return true;
        }
        let steps = typed(&at[from.len()..]);
        self.below
            .get(from)
            .is_some_and(|below| below.iter().any(|(listed, _)| listed.starts_with(&steps)))
    }
}

impl<'t, 'cx, F: FnMut(&Reading) -> bool> Walk<'t, 'cx, F> {
    fn new(trial: &'t Trial<'cx>, stop_at: F, part: Option<Part>, asks: Asks) -> Self {
        Walk {
            trial,
            stop_at,
            readings: Vec::new(),
            pending: Vec::new(),
            found: HashSet::new(),
            found_from: HashMap::new(),
            entered: Vec::new(),
            part,
            asks,
            terms: Vec::new(),
        }
    }

    /// The walk of the owner, whose problem is `owner`, and what it read.
    async fn walked(mut self, owner: &OwnProblem) -> Walked {
        let stopped = self.all(owner).await.is_err();
        Walked {
            readings: self.readings,
            stopped,
            entered: self.entered,
            #[cfg(test)]
            unlisted: Vec::new(),
            terms: self.terms,
        }
    }

    /// Records `reading`; `Err` where the caller stops at it.
    fn record(&mut self, reading: Reading) -> Result<(), Stopped> {
        let stop = (self.stop_at)(&reading);
        self.readings.push(reading);
        if stop { Err(Stopped) } else { Ok(()) }
    }

    /// Leaves each of `instances`, found from the instance at `from`, to
    /// visit where no read found it before; for a part, only where the part
    /// reaches it.
    fn found(&mut self, from: &[Step], instances: impl IntoIterator<Item = Vec<Step>>) {
        for at in instances {
            if let Some(part) = &mut self.part {
                let Some(reach) = part.reach_of(from, &at) else {
                    continue;
                };
                part.reach.entry(at.clone()).or_insert(reach);
                if !part.direct.contains_key(&at) {
                    let direct = part.direct_of(from, &at);
                    part.direct.insert(at.clone(), direct);
                }
            }
            if self.found.insert(at.clone()) {
                self.found_from.insert(at.clone(), from.to_vec());
                self.pending.push(at);
            }
        }
    }

    /// Keeps the instance at `at`, whose problem is `problem`, as entered,
    /// and for a part what the part reaches there and one level below;
    /// gives what the part reaches there, none for a walk of everything.
    fn enter(&mut self, at: Vec<Step>, problem: EnteredProblem) -> Option<PartReach> {
        let index = RelationIndex::of(&problem.get().relation);
        let reach = self.part.as_mut().map(|part| {
            let reach = part.reach.get(&at).cloned().unwrap_or(PartReach::Whole);
            part.below.insert(at.clone(), reach.below(&index));
            let direct = match part.direct.get(&at) {
                Some(direct) => direct.clone(),
                None => {
                    let whole = part.direct_whole();
                    part.direct.insert(at.clone(), whole.clone());
                    whole
                }
            };
            part.direct_below
                .insert(at.clone(), direct.below(index.relation()));
            reach
        });
        self.entered.push(Entered {
            at,
            problem,
            reach: reach.clone(),
        });
        reach
    }

    /// The owner, whose problem is `owner`, then every instance found
    /// below it.
    async fn all(&mut self, owner: &OwnProblem) -> Result<(), Stopped> {
        let reach = self.enter(Vec::new(), EnteredProblem::Owner(owner.clone()));
        self.instance(&[], owner.as_problem(), reach.as_ref())
            .await?;
        while let Some(at) = self.pending.pop() {
            let problem_at = joined(&at, [&step_map::problem()]);
            let from = self.found_from[&at].clone();
            let Some(problem) = self
                .structure::<Problem>(&from, problem_at, Structure::Problem)
                .await?
            else {
                continue;
            };
            let reach = self.enter(at.clone(), EnteredProblem::Read(Arc::clone(&problem)));
            self.instance(&at, &problem, reach.as_ref()).await?;
        }
        Ok(())
    }

    /// The verdicts of the instance at `at`, whose problem is `problem`,
    /// those of them that count for the part where it reaches the instance
    /// as `reach`, all of them for a walk of everything; a block none of
    /// whose verdicts counts is not read. The instances below it, and those
    /// its constraints and the cells they read made, are left to visit.
    async fn instance(
        &mut self,
        at: &[Step],
        problem: &Problem,
        reach: Option<&PartReach>,
    ) -> Result<(), Stopped> {
        let counted = reach.map(|reach| reach.counted(&problem.relation));
        for constraint in &problem.constraints {
            let name = ConstraintName::below_owner(vec![constraint.at.clone()]);
            if counted
                .as_ref()
                .is_some_and(|counted| !counted.any_of(&name))
            {
                continue;
            }
            let constraint_at = joined(at, [&constraint.at]);
            let verdicts = match constraint.shape {
                ConstraintShape::Verdict => vec![constraint_at],
                ConstraintShape::OverCollection(_) => {
                    match self
                        .structure::<BlockElements>(at, constraint_at.clone(), Structure::Block)
                        .await?
                    {
                        Some(block) => {
                            block_verdicts(&constraint_at, ForallBlockKind::steps(&block))
                        }
                        None => continue,
                    }
                }
                ConstraintShape::OverValues => {
                    match self
                        .structure::<BlockValues>(at, constraint_at.clone(), Structure::Block)
                        .await?
                    {
                        Some(block) => {
                            block_verdicts(&constraint_at, ForallValuesKind::steps(&block))
                        }
                        None => continue,
                    }
                }
            };
            for verdict in verdicts {
                let name = ConstraintName::below_owner(verdict[at.len()..].to_vec());
                if counted
                    .as_ref()
                    .is_none_or(|counted| counted.verdict(&name))
                {
                    self.verdict(at, problem, verdict).await?;
                }
            }
        }
        if self.asks.terms
            && let Some(reach) = reach
        {
            self.terms_used(at, problem, reach).await;
        }
        self.made_by_autos(at, problem).await?;
        self.children(at, problem).await?;
        self.named_below(at, problem).await
    }

    /// The cell of each objective term of the instance at `at`, whose
    /// problem is `problem`, that the part uses there, reaching it as
    /// `reach`, read through the trial and kept, with the part's unknowns
    /// that read its objective directly; an undefined one's cause followed
    /// to where its gap starts.
    async fn terms_used(&mut self, at: &[Step], problem: &Problem, reach: &PartReach) {
        // `enter` keeps a direct reach for every instance a part's walk
        // enters, and only a part's walk reaches here with a reach. A
        // missing one is a defect: an empty reach would say no unknown reads
        // any term directly, and let the default choose one an objective
        // reads, the opposite of where it cannot tell, it counts.
        let direct = self
            .part
            .as_ref()
            .and_then(|part| part.direct.get(at))
            .cloned()
            .expect("an instance a part's walk entered has a direct reach");
        // Bound before the loop: the index is not `Sync`, so it must be gone
        // by the loop's reads.
        let used = reach.uses(&RelationIndex::of(&problem.relation));
        let readers = direct.readers(&problem.relation, &used);
        for (objective, term) in used {
            let written = objective_of(problem, objective);
            let line = self.objective_line(at, written);
            let text = match problem.relation.objectives[objective].terms.len() {
                1 => Some(Arc::clone(&written.text)),
                _ => None,
            };
            let name = TermName::new(at.to_vec(), objective, term);
            let steps = name.steps();
            let (read, depended) = self
                .trial
                .read::<CellResult>(&before_trial::below_instance(&steps))
                .await;
            let gap = match &read {
                Read::Value(cell) => match &cell.undefined {
                    Some(undefined) => {
                        Some(followed(self.trial, Following::of_cell(steps, undefined)).await)
                    }
                    None => None,
                },
                _ => None,
            };
            self.terms.push(TermSeen {
                term: name,
                objective: line,
                text,
                value: term_value(read),
                depended,
                gap,
                read_directly_by: readers[&objective].clone(),
            });
        }
    }

    /// The objective `objective` of the instance at `at`, as a solve's
    /// comparison names it. Its writer is that instance, or for a line its
    /// declarer wrote in its braces, the declarer: the instance it was
    /// found from, which for the owner is outside the owner.
    fn objective_line(&self, at: &[Step], objective: &ProblemObjective) -> ObjectiveLine {
        let (writer, in_braces_of) = if objective.in_braces {
            let writer = match self.found_from.get(at) {
                Some(declarer) => Writer::Below(typed(declarer)),
                None => Writer::OwnersWriter,
            };
            (writer, Some(typed(at)))
        } else {
            (Writer::Below(typed(at)), None)
        };
        ObjectiveLine {
            writer,
            line: Arc::clone(&objective.line),
            sense: objective.sense,
            in_braces_of,
        }
    }

    /// The measure of the verdict at `verdict`, read through the trial.
    async fn measure(&self, verdict: &[Step]) -> Measure {
        let at = joined(verdict, [&step_map::measure()]);
        match self
            .trial
            .read::<Measured>(&before_trial::below_instance(&at))
            .await
            .0
        {
            Read::Value(measured) => match &*measured {
                Measured::None => Measure::None,
                Measured::Of(tree) => Measure::Of(tree.clone()),
            },
            Read::Absent => Measure::Absent,
            Read::PresenceUndetermined(class) => Measure::PresenceUndetermined(class),
            Read::Failed => Measure::Failed,
        }
    }

    /// For a part, leaves to visit each instance one level below the
    /// instance at `at`, whose problem is `problem`, that the part reaches
    /// there and no child of the problem declares: a made instance, once
    /// the cell that makes it is read, and each instance a member reached
    /// whole made. Below an instance reached whole that is every one the
    /// relation lists, a `let`-made one included; a sub, a collection or a
    /// connector is a child, and `children` visits it. A keyed entry names
    /// no maker and adds no read. Nothing for a walk of everything.
    async fn named_below(&mut self, at: &[Step], problem: &Problem) -> Result<(), Stopped> {
        let named: Vec<Vec<Step>> = match &self.part {
            Some(part) => part
                .below
                .get(at)
                .into_iter()
                .flatten()
                .filter_map(|(steps, _)| step_map::core_steps(steps).ok())
                .collect(),
            None => return Ok(()),
        };
        for steps in named {
            match steps.split_last() {
                Some((last, maker)) if step_map::made_chain(last).is_some() => {
                    if self
                        .structure::<CellResult>(at, joined(at, maker), Structure::MakerCell)
                        .await?
                        .is_some()
                    {
                        self.found(at, [joined(at, &steps)]);
                    }
                }
                Some((member, [])) if !problem.children.iter().any(|child| child.at == *member) => {
                    let cell = joined(at, [member]);
                    let list = joined(&cell, [&step_map::made_list()]);
                    if let Some(made) = self
                        .structure::<MadeList>(at, list, Structure::MadeList)
                        .await?
                    {
                        self.found(at, made.0.iter().map(|step| joined(&cell, [step])));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Leaves to visit each instance made by a call holding one of the
    /// constructor `auto`s the problem of the instance at `at` lists, once
    /// the cell whose unit holds that call is read, as a verdict about it
    /// reads it. A trial that reached the cell only through what it made
    /// left it to run again at a second place (scenario H6).
    async fn made_by_autos(&mut self, at: &[Step], problem: &Problem) -> Result<(), Stopped> {
        let made: Vec<Vec<Step>> = problem
            .unknowns
            .iter()
            .filter_map(|unknown| match &unknown.at {
                UnknownAt::Argument(site) => step_map::made_by(site),
                UnknownAt::Member(_) => None,
            })
            .collect();
        for steps in made {
            let (_, maker) = steps
                .split_last()
                .expect("an instance made is a step below its maker");
            if self
                .structure::<CellResult>(at, joined(at, maker), Structure::MakerCell)
                .await?
                .is_some()
            {
                self.found(at, [joined(at, &steps)]);
            }
        }
        Ok(())
    }

    /// The verdict at `verdict`, of the instance at `at`; where it gave
    /// one, what it, and the cells of that instance it is about, made are
    /// left to visit.
    async fn verdict(
        &mut self,
        at: &[Step],
        problem: &Problem,
        verdict: Vec<Step>,
    ) -> Result<(), Stopped> {
        let (read, failure, depended) = self
            .trial
            .read_failing::<Verdict>(&before_trial::below_instance(&verdict))
            .await;
        let (about, seen, gap, measure) = match read {
            Read::Value(read) => {
                let gap = match self.part {
                    Some(_) => follow(self.trial, &verdict, &read).await,
                    None => None,
                };
                let measure = match self.asks.measures {
                    true => Some(self.measure(&verdict).await),
                    false => None,
                };
                (Some(read.about.clone()), seen(&read.state), gap, measure)
            }
            Read::Absent => (None, Seen::Absent, None, None),
            Read::PresenceUndetermined(class) => {
                let gap = match self.part {
                    Some(_) => Some(follow_presence(self.trial, at, problem, &verdict).await),
                    None => None,
                };
                (None, Seen::PresenceUndetermined(class), gap, None)
            }
            Read::Failed => {
                let failure = failure.expect("a failed read gives its failure");
                let failed = match self.part {
                    Some(_) => follow_failure(self.trial, &verdict, failure).await,
                    None => {
                        FailedSeen::of(PlaceName::new(verdict.clone(), Located::Below), &failure)
                    }
                };
                (None, Seen::Failed(failed), None, None)
            }
        };
        self.record(Reading::Verdict(VerdictSeen {
            constraint: ConstraintName::below_owner(verdict.clone()),
            seen,
            depended,
            measure,
            gap,
        }))?;
        let Some(about) = about else {
            return Ok(());
        };
        let about = about
            .iter()
            .filter(|about| about.binding_name() == before_trial::INSTANCE)
            .map(|about| joined(at, about.steps()));
        for maker in [verdict].into_iter().chain(about) {
            let list = joined(&maker, [&step_map::made_list()]);
            if let Some(made) = self
                .structure::<MadeList>(at, list, Structure::MadeList)
                .await?
            {
                self.found(at, made.0.iter().map(|step| joined(&maker, [step])));
            }
        }
        Ok(())
    }

    /// Leaves each instance the problem of the instance at `at` declares
    /// as a child to visit, a sub, a connector or each element of a
    /// collection, each through its own step.
    async fn children(&mut self, at: &[Step], problem: &Problem) -> Result<(), Stopped> {
        for child in &problem.children {
            let child_at = joined(at, [&child.at]);
            if let ChildInstances::One { .. } = child.instances {
                self.found(at, [child_at]);
                continue;
            }
            if self
                .part
                .as_ref()
                .is_some_and(|part| !part.may_reach(at, &child_at))
            {
                continue;
            }
            if let Some(elements) = self
                .structure::<Elements>(at, child_at.clone(), Structure::Elements)
                .await?
            {
                self.found(
                    at,
                    elements
                        .steps()
                        .map(|element| joined(&child_at, [&element])),
                );
            }
        }
        Ok(())
    }

    /// The `T` at `at` below the owner, read through the trial from the
    /// entered instance at `from` and recorded as a `read`; none where it
    /// gave no value. A walk of a part follows one that gave no value
    /// because it failed or its presence is undetermined to where that
    /// starts, as it follows a verdict.
    async fn structure<T: reify_eval_core::Value>(
        &mut self,
        from: &[Step],
        at: Vec<Step>,
        read: Structure,
    ) -> Result<Option<Arc<T>>, Stopped> {
        let (got, failure, _) = self
            .trial
            .read_failing::<T>(&before_trial::below_instance(&at))
            .await;
        let follows = self.part.is_some();
        let mut unread = None;
        let (value, fate, gap) = match got {
            Read::Value(value) => (Some(value), Fate::Read, None),
            Read::Absent => (None, Fate::Absent, None),
            Read::PresenceUndetermined(class) => {
                unread = self.unread(from, &at);
                let gap = match follows {
                    true => {
                        let cell = failure.as_ref().and_then(PresenceUndetermined::of).map(
                            |undetermined| self.placed_from(from, &at, &undetermined.undefined_at),
                        );
                        let place = step_map::place_of(&at).to_vec();
                        Some(follow_structure_presence(self.trial, place, cell).await)
                    }
                    false => None,
                };
                (None, Fate::PresenceUndetermined(class), gap)
            }
            Read::Failed => {
                let failure = failure.expect("a failed read gives its failure");
                let place = step_map::place_of(&at).to_vec();
                let failed = match follows {
                    true => {
                        let hop = cause_follow::blocked_at(&failure)
                            .map(|read| (self.placed_from(from, &at, read), read.clone()));
                        followed_failure(self.trial, FailureFollowing::new(place, failure, hop))
                            .await
                    }
                    false => FailedSeen::of(PlaceName::new(place, Located::Below), &failure),
                };
                (None, Fate::Failed(failed), None)
            }
        };
        self.record(Reading::Structure(StructureSeen {
            at: Place(at),
            read,
            fate,
            gap,
            unread,
        }))?;
        Ok(value)
    }

    /// What may be inside what the node at `at`, read from the entered
    /// instance at `from`, could not show a walk of a part
    /// ([`Unread::of`]); none for a walk of everything.
    fn unread(&self, from: &[Step], at: &[Step]) -> Option<Unread> {
        let part = self.part.as_ref()?;
        // The place of a made list is what made it, and where that is a
        // structural query's list, which no typed step names, its holder.
        let place = step_map::place_of(step_map::place_of(at)).get(from.len()..)?;
        Some(Unread::of(
            &self.entered_at(from)?.problem.get().relation,
            &typed(from),
            &typed(place),
            part.reach.get(from)?,
            part.direct.get(from)?,
        ))
    }

    /// The instance at `at` as the walk entered it, where it did.
    fn entered_at(&self, at: &[Step]) -> Option<&Entered> {
        self.entered.iter().rev().find(|entered| entered.at == at)
    }

    /// Where `read`, a ref the node at `at` reported to a structure read
    /// made from the entered instance at `from`, is below the owner, by the
    /// problem `from` was entered with ([`cause_follow::placed_from_reader`]).
    /// Asked only of a read that gave no value, so a read that gives one
    /// looks up no entered instance.
    fn placed_from(&self, from: &[Step], at: &[Step], read: &Ref) -> Placed {
        let problem = self.entered_at(from).map(|entered| entered.problem.get());
        cause_follow::placed_from_reader(from, problem, at, read)
    }
}

/// What a read of a term's cell gave, as a term's value shows it.
pub(crate) fn term_value(read: Read<CellResult>) -> TermValue {
    match read {
        Read::Value(cell) => match &cell.undefined {
            None => TermValue::Value(cell.value.clone()),
            Some(undefined) => TermValue::Undefined {
                class: undefined.class(),
                cause: TermCause(undefined.cause().clone()),
            },
        },
        Read::Absent => TermValue::Absent,
        Read::PresenceUndetermined(class) => TermValue::PresenceUndetermined(class),
        Read::Failed => TermValue::Failed,
    }
}

/// What a verdict in `state` shows.
fn seen(state: &VerdictState) -> Seen {
    match state {
        VerdictState::Satisfied => Seen::Satisfied,
        VerdictState::Violated => Seen::Violated,
        VerdictState::Undetermined(undefined) => Seen::Undetermined {
            class: undefined.class(),
            cause: VerdictCause(undefined.cause().clone()),
        },
    }
}

/// Where the gap of `verdict`, read at `at` below the owner, starts, its
/// cause followed through `trial` ([`cause_follow`]); none where it is not
/// undetermined.
async fn follow(trial: &Trial<'_>, at: &[Step], verdict: &Verdict) -> Option<Gap> {
    Some(followed(trial, Following::of(at.to_vec(), verdict)?).await)
}

/// Where the gap of the verdict of undetermined presence at `verdict`, of
/// the instance at `at` whose problem is `problem`, starts: its first
/// guard cell read undefined through `trial`, outermost first, followed as
/// an undetermined verdict's cause is; at the verdict where none is.
async fn follow_presence(
    trial: &Trial<'_>,
    at: &[Step],
    problem: &Problem,
    verdict: &[Step],
) -> Gap {
    let guards = verdict
        .get(at.len())
        .and_then(|step| {
            problem
                .constraints
                .iter()
                .find(|constraint| constraint.at == *step)
        })
        .map(|constraint| constraint.guards.clone())
        .unwrap_or_default();
    for guard in guards {
        if let Some(gap) = follow_guard_cell(trial, verdict, joined(at, &guard.steps)).await {
            return gap;
        }
    }
    Gap::at(verdict.to_vec())
}

/// Where the gap of the node at `node` starts through the guard cell at
/// `cell`, read through `trial`: where the cell holds an undefined value,
/// followed from it as an undetermined verdict's cause is; none where it
/// holds a value or gives none. The one step both presence followers take.
async fn follow_guard_cell(trial: &Trial<'_>, node: &[Step], cell: Vec<Step>) -> Option<Gap> {
    let (Read::Value(read), _) = trial
        .read::<CellResult>(&before_trial::below_instance(&cell))
        .await
    else {
        return None;
    };
    let undefined = read.undefined.as_ref()?;
    Some(followed(trial, Following::of_guard(node.to_vec(), cell, undefined)).await)
}

/// Where the gap of a structure read of undetermined presence, of the
/// place `place`, starts: the cell `cell` its node reported undefined, where
/// it could be placed, read through `trial` and, where it holds an
/// undefined value, followed as an undetermined verdict's guard cell is; at
/// the read's place otherwise.
async fn follow_structure_presence(
    trial: &Trial<'_>,
    place: Vec<Step>,
    cell: Option<Placed>,
) -> Gap {
    if let Some(Placed::Below(cell)) = cell
        && let Some(gap) = follow_guard_cell(trial, &place, cell).await
    {
        return gap;
    }
    Gap::at(place)
}

/// The failure `failure` of the verdict at `verdict`, followed through
/// `trial`, its first hop placed as a verdict's ref is
/// ([`FailureFollowing::of_node`]).
async fn follow_failure(trial: &Trial<'_>, verdict: &[Step], failure: Failure) -> FailedSeen {
    followed_failure(
        trial,
        FailureFollowing::of_node(verdict.to_vec(), true, failure),
    )
    .await
}

/// Where the failure `following` follows starts, its reads made through
/// `trial`: the one follower a verdict's failure and a structure read's are
/// followed by, which [`crate::Host::blocked_by`] drives through the final
/// answer.
async fn followed_failure(trial: &Trial<'_>, mut following: FailureFollowing) -> FailedSeen {
    loop {
        match following.next() {
            FailureNext::Read(wanted) => {
                let at = before_trial::below_instance(&wanted.node());
                let got = match wanted {
                    FailureWanted::Problem(_) => match trial.read::<Problem>(&at).await.0 {
                        Read::Value(problem) => FailureGot::Problem(Some(problem)),
                        _ => FailureGot::Problem(None),
                    },
                    FailureWanted::Failure(_) => {
                        FailureGot::Failure(trial.read_failing::<CellResult>(&at).await.1)
                    }
                };
                following.answer(got);
            }
            FailureNext::End { start, at, failure } => {
                return FailedSeen::ended(start, &at, &failure);
            }
        }
    }
}

/// Where the gap `following` follows starts, its reads made through
/// `trial`.
async fn followed(trial: &Trial<'_>, following: Following) -> Gap {
    let followed = cause_follow::drive(following, &mut Through(trial)).await;
    Gap {
        first_hop: followed.first_hop,
        starts: followed.starts,
    }
}

/// The follower's reads made through a trial. A trial reads one ref at a
/// time, so a batch is read in its order.
struct Through<'t, 'v>(&'t Trial<'v>);

impl FollowerSeam for Through<'_, '_> {
    async fn read_each<T: reify_eval_core::Value>(&mut self, at: &[Vec<Step>]) -> Vec<Read<T>> {
        let mut read = Vec::with_capacity(at.len());
        for at in at {
            read.push(self.0.read::<T>(&before_trial::below_instance(at)).await.0);
        }
        read
    }
}

/// The objective at `index` of `problem`, which its relation lists at the
/// same position.
fn objective_of(problem: &Problem, index: usize) -> &ProblemObjective {
    problem.objectives.get(index).unwrap_or_else(|| {
        panic!(
            "a problem's relation lists its objectives as the problem does: objective {index} of \
             {}",
            problem.objectives.len()
        )
    })
}

/// `steps` typed.
fn typed(steps: &[Step]) -> Vec<PathStep> {
    steps.iter().flat_map(step_map::typed).collect()
}

fn joined<'a>(at: &'a [Step], then: impl IntoIterator<Item = &'a Step>) -> Vec<Step> {
    at.iter().chain(then).cloned().collect()
}

/// The verdict of each element of the block at `block`, which declares
/// children at `steps`: every one but its summary.
fn block_verdicts(block: &[Step], steps: impl Iterator<Item = Step>) -> Vec<Vec<Step>> {
    steps
        .filter(|step| *step != step_map::summary())
        .map(|step| joined(block, [&step]))
        .collect()
}

#[cfg(test)]
mod tests;
