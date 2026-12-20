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
//! passed over. The decisions of the unknowns of
//! the instances visited below the owner are read only when asked
//! ([`inner_decisions`]), so a caller that does not ask runs no inner
//! solve for them.
//!
//! The walk of a part ([`walk_part`]; γ₂, #11837) is the same walk, and
//! what it visits is its one difference: by the relation (PRD 5.3), as
//! `part_reach` composes it. At the owner and at each instance below that
//! the part reaches, it reads only the constraints that count for the part
//! there, and visits only the instances one level below that it reaches,
//! including an instance a `let` makes that no constraint reads; below an
//! instance it reaches whole, it visits every instance one level below,
//! a `let`-made one included, whether or not a source reaches it. It follows
//! each undetermined verdict's cause through the trial to where its gap
//! starts (`cause_follow`) before `stop_at` is shown the verdict, and keeps
//! what the part reaches at each instance it visits. So whether the part
//! can affect a place a gap starts at ([`Walked::part_can_affect`]) is a
//! lookup in the walk's own composition. The reads that follow a cause (of
//! cells, problems and made lists) are not readings: none is recorded or
//! shown to `stop_at`, and whether it depended on the trial is not
//! reported, so [`Walked::readings`] is not all a part's trial depended
//! on.
//!
//! A walk of a part reads more only when asked ([`Asks`]; leaf ε₁
//! #11838, D9): with measures, the measure of each verdict that gave a
//! value, right after it and before `stop_at` is shown the verdict
//! ([`VerdictSeen::measure`]); with terms, at each instance it enters,
//! after its constraints, the cell of each objective term the part uses
//! there ([`PartReach::uses`]), kept in [`Walked::terms`] and not as
//! readings, since no stop rule judges a term. Asked nothing, it makes
//! exactly the reads it made before; [`walk`] never asks.
//!
//! INVARIANT: with a `stop_at` that stops at a read the test solver
//! rejects (a read that depended on the trial and is a verdict not
//! satisfied, or failed, or of undetermined presence), the walk makes
//! exactly the reads the test solver's walk made before it moved here, in
//! the same order: the solve body runs the corpus runner counts rest on it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use reify_core::PathStep;
use reify_eval_core::{Cx, Failure, Kind, Ref, Step};

use crate::before_trial::{self, OwnProblem, OwnUnknown};
use crate::cause::{Cause, Class};
use crate::cause_follow::{self, Following, Got, Next, Placed, ReadAs, Wanted};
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
use crate::affect::Place as RelationPlace;
use crate::part_reach::{self, Affects, PartReach};
use crate::problem::{ChildInstances, ConstraintShape, Problem, UnknownAt};
use crate::solve_failure::SolveFailure;
use crate::step_map;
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
    /// undefined, which [`crate::Decided::new`] already refuses.
    // G-allow: a solve's body opens each of its trials with it (reify-eval-solve, #11840)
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
            if let Supposed::Decision(Decision::Decided(decided)) = &supposed {
                assert!(
                    !decided.value().is_undef(),
                    "a trial supposes a decided value defined: {:?}",
                    unknown.name().typed()
                );
            }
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
/// starts at, each once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    first_hop: Vec<PlaceName>,
    starts: Vec<PlaceName>,
}

impl Gap {
    /// What the verdict itself read that was undefined.
    // G-allow: a solve's acceptance reads a gap through it (ε₂ #11840)
    pub fn first_hop(&self) -> &[PlaceName] {
        &self.first_hop
    }

    /// Where the gap starts.
    // G-allow: a solve's acceptance asks whether its part can affect each (ε₂ #11840)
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

/// A failed verdict, followed through the trial while what failed is the
/// core's blocked-by at a ref, each ref placed below the owner as a cause's
/// is (`cause_follow`), to the node where the failure starts. A walk of no
/// part ([`walk`]) does not follow it: it starts at the verdict. Opaque
/// like [`VerdictCause`], so the core's failure stays this crate's (D2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedSeen {
    starts: Vec<PlaceName>,
    own: Option<OwnFailure>,
    limit: bool,
}

/// A solve's own failure where a failure starts: the core's cycle, kept
/// apart, or one a solve described.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OwnFailure {
    Cycle,
    Solve(SolveFailure),
}

impl FailedSeen {
    /// The failure `failure`, starting at `start`.
    fn of(start: PlaceName, failure: &Failure) -> Self {
        let own = match failure {
            Failure::Cycle => Some(OwnFailure::Cycle),
            Failure::Described { description, .. } => description
                .read::<SolveFailure>()
                .map(|failure| OwnFailure::Solve(failure.clone())),
            _ => None,
        };
        Self {
            starts: vec![start],
            own,
            limit: matches!(
                failure,
                Failure::TooDeep { .. } | Failure::TooManyChildren { .. }
            ),
        }
    }

    /// Where the failure starts: a node below the owner; outside it, a name
    /// of its writer; or, where a ref could not be placed, an unresolved
    /// start at the node that read it, never dropped.
    // G-allow: a solve's acceptance asks whether its part can affect each (ε₂ #11840)
    pub fn starts(&self) -> &[PlaceName] {
        &self.starts
    }

    /// The failure a solve described where it starts, which shows nothing
    /// of a trial (C4); none for the cycle ([`FailedSeen::is_cycle`]) and
    /// every other failure.
    // G-allow: a solve's acceptance tells an inner solve's own failure by it (ε₂ #11840)
    pub fn solves_own(&self) -> Option<SolveFailure> {
        match &self.own {
            Some(OwnFailure::Solve(failure)) => Some(failure.clone()),
            Some(OwnFailure::Cycle) | None => None,
        }
    }

    /// Whether the failure where it starts is the core's cycle.
    // G-allow: a solve's acceptance tells a cycle by it (ε₂ #11840)
    pub fn is_cycle(&self) -> bool {
        self.own == Some(OwnFailure::Cycle)
    }

    /// Whether the failure where it starts is a limit of the core's
    /// settings (depth or children), which a candidate that reaches it is
    /// turned down for (specification 2.1).
    // G-allow: a solve's acceptance turns a candidate down by it (ε₂ #11840)
    pub fn is_limit(&self) -> bool {
        self.limit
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
    /// Nothing beside the verdicts and structure.
    // G-allow: a solve's walk that reads no measure and no term asks it (ε₂ #11840)
    pub const NOTHING: Asks = Asks {
        measures: false,
        terms: false,
    };
}

/// A term's cell a walk of a part read through its trial: not a reading,
/// since no stop rule judges a term.
#[derive(Debug, Clone, PartialEq)]
pub struct TermSeen {
    pub term: TermName,
    pub value: TermValue,
    /// Whether the read depended on what the trial supposes.
    pub depended: bool,
}

/// A read that finds what to read next, and what it gave.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureSeen {
    pub at: Place,
    pub read: Structure,
    pub fate: Fate,
    /// Whether the read depended on what the trial supposes.
    pub depended: bool,
}

/// Where a structure read was made, below the owner; how an instance is
/// laid out stays this crate's, so it shows nothing but equality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place(Vec<Step>);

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Read,
    Absent,
    PresenceUndetermined(Class),
    Failed,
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
    /// not list, or that could not be placed, each once.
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
    // G-allow: a solve's body judges a trial by them (reify-eval-solve, #11840)
    pub fn readings(&self) -> &[Reading] {
        &self.readings
    }

    /// Whether `stop_at` stopped the walk.
    // G-allow: a solve's body judges a trial by it (reify-eval-solve, #11840)
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// Each term cell a walk of a part asked for terms read, at each
    /// instance it entered, in the order read: the terms the part uses
    /// there ([`Asks::terms`]).
    // G-allow: a solve compares its candidates by them (ε₂ #11840)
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
    /// unknown can affect; only those are recorded ([`Walked::unlisted`]).
    /// After [`walk`], which walks no part, it is false.
    // G-allow: a solve's acceptance asks it of each gap's start (ε₂ #11840)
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
    /// trial.
    // G-allow: a solve's tests require it empty, naming each place (ε₂ #11840)
    pub fn unlisted(&self) -> &[PlaceName] {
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

    /// Each place the gaps of its readings reached that an entered
    /// instance's relation does not list, or that could not be placed,
    /// each once.
    fn unlisted_places(&self) -> Vec<PlaceName> {
        let mut unlisted: Vec<PlaceName> = Vec::new();
        let gaps = self.readings.iter().filter_map(|reading| match reading {
            Reading::Verdict(VerdictSeen { gap: Some(gap), .. }) => Some(gap),
            _ => None,
        });
        let failed = self.readings.iter().filter_map(|reading| match reading {
            Reading::Verdict(VerdictSeen {
                seen: Seen::Failed(failed),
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
    /// [`Walked::unlisted`] records. The part is taken to affect it.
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
    /// blocked by ([`SolveFailure::is_solves_own`]).
    SolvesOwn(SolveFailure),
    /// Its solve is on a cycle.
    Cycle,
    Failed,
}

/// The walk of the owner, whose problem is `owner`, and of every instance
/// found below it, through `trial`, until `stop_at` says to stop at a
/// reading it was just shown.
// G-allow: a solve's body judges each trial through it (reify-eval-solve, #11840)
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
// G-allow: a solve's body judges each trial of a part through it (reify-eval-solve, #11840)
pub async fn walk_part(
    trial: &Trial<'_>,
    owner: &OwnProblem,
    part: &[OwnUnknown<'_>],
    asks: Asks,
    stop_at: impl FnMut(&Reading) -> bool,
) -> Walked {
    let names: Vec<UnknownName> = part.iter().map(OwnUnknown::name).collect();
    let mut walked = Walk::new(trial, stop_at, Some(Part::of(&names)), asks)
        .walked(owner)
        .await;
    walked.unlisted = walked.unlisted_places();
    walked
}

/// The decision of each unknown of each instance `walked` visited below
/// the owner, read through `trial` at `<instance>/solves/<unknown step>`,
/// in the order the walk visited them and each problem lists them.
// G-allow: a solve's body tells an inner "none found" from an inner "no value fits" through it (reify-eval-solve, #11840)
pub async fn inner_decisions(trial: &Trial<'_>, walked: &Walked) -> Vec<InnerDecision> {
    let mut decisions = Vec::new();
    let below = walked.entered.iter().filter(|entered| !entered.at.is_empty());
    for Entered { at, problem, .. } in below {
        for unknown in &problem.get().unknowns {
            let step = unknown.step();
            let decision_at = joined(at, [&step_map::solves(), &step]);
            let read = match trial
                .read_failing::<Decision>(&before_trial::below_instance(&decision_at))
                .await
            {
                (Read::Value(decision), _, _) => DecisionSeen::Decision((*decision).clone()),
                (Read::Absent, _, _) => DecisionSeen::Absent,
                (Read::PresenceUndetermined(class), _, _) => {
                    DecisionSeen::PresenceUndetermined(class)
                }
                (Read::Failed, Some(Failure::Cycle), _) => DecisionSeen::Cycle,
                (Read::Failed, Some(Failure::Described { description, .. }), _)
                    if description.read::<SolveFailure>().is_some() =>
                {
                    DecisionSeen::SolvesOwn(
                        description
                            .read::<SolveFailure>()
                            .expect("checked above")
                            .clone(),
                    )
                }
                (Read::Failed, _, _) => DecisionSeen::Failed,
            };
            decisions.push(InnerDecision {
                unknown: UnknownName::below_owner(joined(at, [&step])),
                read,
            });
        }
    }
    decisions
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
    entered: Vec<Entered>,
    part: Option<Part>,
    asks: Asks,
    terms: Vec<TermSeen>,
}

/// What a walk of a part keeps as it goes: what the part reaches at each
/// instance found, and what it reaches one level below each instance
/// entered.
struct Part {
    reach: HashMap<Vec<Step>, PartReach>,
    below: HashMap<Vec<Step>, Vec<(Vec<PathStep>, PartReach)>>,
}

impl Part {
    /// The part made of the owner's unknowns `names`.
    fn of(names: &[UnknownName]) -> Self {
        Self {
            reach: HashMap::from([(Vec::new(), PartReach::of_part(names))]),
            below: HashMap::new(),
        }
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
            }
            if self.found.insert(at.clone()) {
                self.pending.push(at);
            }
        }
    }

    /// Keeps the instance at `at`, whose problem is `problem`, as entered,
    /// and for a part what the part reaches there and one level below;
    /// gives what the part reaches there, none for a walk of everything.
    fn enter(&mut self, at: Vec<Step>, problem: EnteredProblem) -> Option<PartReach> {
        let relation = &problem.get().relation;
        let reach = self.part.as_mut().map(|part| {
            let reach = part.reach.get(&at).cloned().unwrap_or(PartReach::Whole);
            part.below.insert(at.clone(), reach.below(relation));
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
            let Some(problem) = self
                .structure::<Problem>(problem_at, Structure::Problem)
                .await?
            else {
                continue;
            };
            let reach = self.enter(at.clone(), EnteredProblem::Read(Arc::clone(&problem)));
            self.instance(&at, &problem, reach.as_ref()).await?;
        }
        Ok(())
    }

    /// The constraints of the instance at `at`, whose problem is
    /// `problem`, those of them that count for the part where it reaches
    /// the instance as `reach`, all of them for a walk of everything; the
    /// instances below it, and those its constraints and the cells they
    /// read made, are left to visit.
    async fn instance(
        &mut self,
        at: &[Step],
        problem: &Problem,
        reach: Option<&PartReach>,
    ) -> Result<(), Stopped> {
        let counting = reach.map(|reach| reach.counting(&problem.relation));
        for constraint in &problem.constraints {
            if let Some(counting) = &counting
                && !counting.contains(&ConstraintName::below_owner(vec![constraint.at.clone()]))
            {
                continue;
            }
            let constraint_at = joined(at, [&constraint.at]);
            let verdicts = match constraint.shape {
                ConstraintShape::Verdict => vec![constraint_at],
                ConstraintShape::OverCollection(_) => {
                    match self
                        .structure::<BlockElements>(constraint_at.clone(), Structure::Block)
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
                        .structure::<BlockValues>(constraint_at.clone(), Structure::Block)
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
                self.verdict(at, problem, verdict).await?;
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
    /// `reach`, read through the trial and kept.
    async fn terms_used(&mut self, at: &[Step], problem: &Problem, reach: &PartReach) {
        for (objective, term) in reach.uses(&problem.relation) {
            let name = TermName::new(at.to_vec(), objective, term);
            let (read, depended) = self
                .trial
                .read::<CellResult>(&before_trial::below_instance(&name.steps()))
                .await;
            self.terms.push(TermSeen {
                term: name,
                value: term_value(read),
                depended,
            });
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
                        .structure::<CellResult>(joined(at, maker), Structure::MakerCell)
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
                        .structure::<MadeList>(list, Structure::MadeList)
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
                .structure::<CellResult>(joined(at, maker), Structure::MakerCell)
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
                .structure::<MadeList>(list, Structure::MadeList)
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
                .structure::<Elements>(child_at.clone(), Structure::Elements)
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

    /// The `T` at `at` below the owner, read through the trial and
    /// recorded as a `read`; none where it gave no value.
    async fn structure<T: reify_eval_core::Value>(
        &mut self,
        at: Vec<Step>,
        read: Structure,
    ) -> Result<Option<Arc<T>>, Stopped> {
        let (got, depended) = self
            .trial
            .read::<T>(&before_trial::below_instance(&at))
            .await;
        let (value, fate) = match got {
            Read::Value(value) => (Some(value), Fate::Read),
            Read::Absent => (None, Fate::Absent),
            Read::PresenceUndetermined(class) => (None, Fate::PresenceUndetermined(class)),
            Read::Failed => (None, Fate::Failed),
        };
        self.record(Reading::Structure(StructureSeen {
            at: Place(at),
            read,
            fate,
            depended,
        }))?;
        Ok(value)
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
        let guard_at = joined(at, &guard.steps);
        if let (Read::Value(cell), _) = trial
            .read::<CellResult>(&before_trial::below_instance(&guard_at))
            .await
            && let Some(undefined) = &cell.undefined
        {
            let following = Following::of_guard(verdict.to_vec(), guard_at, undefined);
            return followed(trial, following).await;
        }
    }
    Gap {
        first_hop: Vec::new(),
        starts: vec![PlaceName::new(verdict.to_vec(), Located::Below)],
    }
}

/// The failure `failure` of the verdict at `verdict`, followed through
/// `trial` while it is the core's blocked-by at a ref, each ref placed
/// below the owner as a cause's is, to the node where it starts. A ref
/// outside the owner starts outside it; one that cannot be placed is an
/// unresolved start at the node that read it; a node found twice, or one
/// that gives no failure through the trial, starts where it is.
async fn follow_failure(trial: &Trial<'_>, verdict: &[Step], failure: Failure) -> FailedSeen {
    let mut node = verdict.to_vec();
    let mut is_verdict = true;
    let mut failure = failure;
    let mut seen: HashSet<Vec<Step>> = HashSet::from([node.clone()]);
    loop {
        let Failure::BlockedBy { at: read } = &failure else {
            return FailedSeen::of(PlaceName::new(node, Located::Below), &failure);
        };
        let problem = match cause_follow::problem_for(&node, is_verdict) {
            Some(instance) => {
                let at = joined(&instance, [&step_map::problem()]);
                match trial
                    .read::<Problem>(&before_trial::below_instance(&at))
                    .await
                    .0
                {
                    Read::Value(problem) => Some(problem),
                    _ => None,
                }
            }
            None => None,
        };
        let next = match cause_follow::placed(&node, is_verdict, problem.as_deref(), read) {
            Placed::Below(next) => next,
            Placed::Outside => {
                let outside = PlaceName::new(read.steps().to_vec(), Located::Outside);
                return FailedSeen::of(outside, &failure);
            }
            Placed::Unplaced => {
                return FailedSeen::of(PlaceName::new(node, Located::Unresolved), &failure);
            }
        };
        if !seen.insert(next.clone()) {
            return FailedSeen::of(PlaceName::new(next, Located::Below), &failure);
        }
        let (_, found, _) = trial
            .read_failing::<CellResult>(&before_trial::below_instance(&next))
            .await;
        match found {
            Some(Failure::WrongType { .. }) | None => {
                return FailedSeen::of(PlaceName::new(next, Located::Below), &failure);
            }
            Some(found) => {
                node = next;
                is_verdict = false;
                failure = found;
            }
        }
    }
}

/// Where the gap `following` follows starts, its reads made through
/// `trial`.
async fn followed(trial: &Trial<'_>, mut following: Following) -> Gap {
    loop {
        match following.next() {
            Next::Read(wanted) => {
                let mut got = Vec::with_capacity(wanted.len());
                for wanted in &wanted {
                    got.push(read_for_follower(trial, wanted).await);
                }
                following.answer(got);
            }
            Next::End(followed) => {
                return Gap {
                    first_hop: followed.first_hop,
                    starts: followed.starts,
                };
            }
        }
    }
}

/// What the follower's read `wanted` gives through `trial`.
async fn read_for_follower(trial: &Trial<'_>, wanted: &Wanted) -> Got {
    let at = before_trial::below_instance(&wanted.node());
    match wanted.read() {
        ReadAs::Cell => Got::of(trial.read::<CellResult>(&at).await.0, Got::Cell),
        ReadAs::Problem => Got::of(trial.read::<Problem>(&at).await.0, Got::Problem),
        ReadAs::MadeList => Got::of(trial.read::<MadeList>(&at).await.0, Got::MadeList),
    }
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
