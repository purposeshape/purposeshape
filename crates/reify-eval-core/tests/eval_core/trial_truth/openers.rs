//! The openers a case can have, what each tells the host, and the check's
//! own opener kinds. The reading solve is registered under the toy
//! solve's id, and its parts under the solved kinds' ids, in the core
//! under test and in the oracle core alike: a solve-shaped opener that
//! reads every constraint of every candidate through that candidate's view
//! whatever each gives, logs every read as the probe does, and decides as
//! the toy solve decides, by its deciding constraints alone. Its parts take
//! their part of its decision, so its views keep the requirement that a
//! view supposes only places that read its opener.

use std::any::type_name;
use std::marker::PhantomData;

use reify_eval_core::{
    Answer, Builder, Core, Cx, Erased, Failure, Hash128, Kind, KindId, Outcome, Produced, Ref,
    Store, View, Viewed,
};

use crate::constant::with_constants;
use crate::probe::{Log, Probe, Saw, Sight};
use crate::sequences::design::ModelPath;
use crate::sequences::edited_snapshot::fresh_core;
use crate::sequences::edited_trials::sight;
use crate::sequences::session::core_with_probe;
use crate::toy::{self, Problem, Register, SolvedPart};

use super::oracle::Surrounding;
use super::problem::Candidate;
use super::template::OpenerDeclared;

/// What a solve decided.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// The candidate at index `candidate` of the problem, of `parts`.
    At {
        candidate: usize,
        parts: Vec<toy::Part>,
    },
    NoCandidateHolds,
}

impl Decision {
    /// The index of the candidate decided, none where no candidate holds.
    pub fn candidate(&self) -> Option<usize> {
        match self {
            Decision::At { candidate, .. } => Some(*candidate),
            Decision::NoCandidateHolds => None,
        }
    }
}

/// A reading solve's value: its decision, and its log of every read of
/// every trial.
#[derive(Debug, Clone, PartialEq)]
pub struct Decided {
    pub decision: Decision,
    pub log: Log,
}

/// Whether a constraint that gave `sight` holds, as `toy::holds` reads
/// one: absent, or an int of zero or more.
pub fn holds(sight: &Sight) -> bool {
    match sight {
        Sight::Int(value) => *value >= 0,
        Sight::Absent => true,
        Sight::Failed(_) | Sight::Log(_) => false,
    }
}

/// How a reading solve decides, from whether each candidate's deciding
/// constraints all held, in the order of the candidates.
pub trait Rule: 'static {
    fn decided(held: &[bool]) -> Option<usize>;
}

/// The first candidate whose deciding constraints all held.
pub struct FirstThatHolds;

impl Rule for FirstThatHolds {
    fn decided(held: &[bool]) -> Option<usize> {
        held.iter().position(|held| *held)
    }
}

/// Reads the problem at "problem" and the int at "deciding": absent or a
/// failure of either is its answer. Then reads every constraint of every
/// candidate through that candidate's view (`logged_trials`), and decides
/// by `R` from the constraints whose index has its bit set in "deciding".
/// Its value is its decision and its log; it is not hashed by value.
pub struct ReadingSolve<R>(PhantomData<fn() -> R>);

impl<R: Rule> Kind for ReadingSolve<R> {
    type Out = Decided;
    const ID: KindId = toy::Solve::ID;
    const VERSION: u32 = toy::Solve::VERSION;

    async fn run(cx: &Cx) -> Produced<Decided> {
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Produced::Outcome(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Outcome(Outcome::Failure(failure)),
        };
        let deciding = match cx.read::<i64>(&Ref::binding("deciding")).await {
            Outcome::Value(deciding) => *deciding,
            Outcome::Absent => return Produced::Outcome(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Outcome(Outcome::Failure(failure)),
        };
        let log = logged_trials(cx, &problem).await;
        let held: Vec<bool> = log.0.iter().map(|row| held(row, deciding)).collect();
        let decision = match R::decided(&held) {
            Some(candidate) => Decision::At {
                candidate,
                parts: problem.candidates[candidate].clone(),
            },
            None => Decision::NoCandidateHolds,
        };
        Produced::Outcome(Outcome::of(Decided { decision, log }))
    }
}

/// Whether every read of `row` whose index has its bit set in `deciding`
/// holds.
fn held(row: &[Saw], deciding: i64) -> bool {
    let decides = |read: usize| {
        let bit = u32::try_from(read)
            .ok()
            .and_then(|read| deciding.checked_shr(read));
        bit.is_some_and(|bits| bits & 1 == 1)
    };
    let reads = row.iter().enumerate();
    reads
        .filter(|(read, _)| decides(*read))
        .all(|(_, saw)| holds(&saw.sight))
}

/// Every constraint "c0", "c1", … up to `problem`'s number, read as i64
/// through the view of each candidate in turn, whatever each gives; a
/// constraint whose value is a probe's log is read again as that log. The
/// walk of reads a solve-shaped opener of the check makes, logged as the
/// probe logs it.
pub async fn logged_trials(cx: &Cx, problem: &Problem) -> Log {
    let mut log = Vec::new();
    for candidate in &problem.candidates {
        let view = cx.suppose(toy::supposing(candidate));
        let mut trial = Vec::new();
        for index in 0..problem.constraints {
            trial.push(saw(&view, &Ref::binding(format!("c{index}"))).await);
        }
        log.push(trial);
    }
    Log(log)
}

/// What reading `constraint` through `view` gave: an i64, or, where the
/// value found is a log, that log.
async fn saw(view: &View<'_>, constraint: &Ref) -> Saw {
    let Viewed { outcome, depended } = view.read::<i64>(constraint).await;
    match outcome {
        Outcome::Failure(Failure::WrongType { found, .. }) if found == type_name::<Log>() => {
            let Viewed { outcome, depended } = view.read::<Log>(constraint).await;
            Saw::of(sight_of(outcome, |log| Sight::Log(log.clone())), depended)
        }
        outcome => Saw::of(sight_of(outcome, |value| Sight::Int(*value)), depended),
    }
}

/// `outcome` as a sight, its value as `value` renders it.
fn sight_of<T>(outcome: Outcome<T>, value: impl FnOnce(&T) -> Sight) -> Sight {
    match outcome {
        Outcome::Value(found) => value(&*found),
        Outcome::Absent => Sight::Absent,
        Outcome::Failure(failure) => Sight::Failed(failure),
    }
}

/// Reads the reading solve's value at "solve": absent is its answer, and a
/// failure, or a decision that no candidate holds, makes it blocked by the
/// solve. Then reads the i64 at "part" and answers that part of the
/// decision as `T`, as `toy::Solved<T>` answers its part of a solution:
/// past the end it is absent, and a part of the other type is a wrong type
/// naming both. Hashed by value, as `toy::Solved<T>` is.
pub struct ReadingSolved<T>(PhantomData<fn() -> T>);

impl<T: SolvedPart> Kind for ReadingSolved<T> {
    type Out = T;
    const ID: KindId = T::SOLVED;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<T> {
        let solve = Ref::binding("solve");
        let parts = match cx.read::<Decided>(&solve).await {
            Outcome::Value(decided) => match &decided.decision {
                Decision::At { parts, .. } => parts.clone(),
                Decision::NoCandidateHolds => return blocked_by(solve),
            },
            Outcome::Absent => return Produced::Outcome(Outcome::Absent),
            Outcome::Failure(_) => return blocked_by(solve),
        };
        let index = match cx.read::<i64>(&Ref::binding("part")).await {
            Outcome::Value(index) => *index,
            Outcome::Absent => return Produced::Outcome(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Outcome(Outcome::Failure(failure)),
        };
        let part = usize::try_from(index).ok().and_then(|at| parts.get(at));
        Produced::Outcome(match part {
            None => Outcome::Absent,
            Some(part) => T::of(*part).map_or_else(
                || {
                    Outcome::Failure(Failure::WrongType {
                        expected: type_name::<T>(),
                        found: part.value_type_name(),
                    })
                },
                Outcome::of,
            ),
        })
    }

    fn content(out: &T) -> Option<Hash128> {
        Some(out.content())
    }
}

fn blocked_by<T>(solve: Ref) -> Produced<T> {
    Produced::Outcome(Outcome::Failure(Failure::BlockedBy { at: solve }))
}

/// How the reading solve and its two parts are registered in a core of a
/// solve family: each honest, or a wrong kind in one's place.
#[derive(Clone, Copy)]
pub struct ReadingKinds {
    pub solve: Register,
    pub int_part: Register,
    pub flag_part: Register,
}

impl ReadingKinds {
    pub const HONEST: ReadingKinds = ReadingKinds {
        solve: Builder::kind::<ReadingSolve<FirstThatHolds>>,
        int_part: Builder::kind::<ReadingSolved<i64>>,
        flag_part: Builder::kind::<ReadingSolved<bool>>,
    };

    /// Every toy kind but the toy solve and its parts, these kinds in
    /// their places, and the probe.
    fn builder(self) -> Builder {
        let replaced = [toy::Solve::ID, i64::SOLVED, bool::SOLVED];
        let toys = toy::TOY_KINDS
            .iter()
            .filter(|(id, _)| !replaced.contains(id));
        let toys = toys.map(|(_, register)| *register);
        let probe: Register = Builder::kind::<Probe>;
        let ours = [self.solve, self.int_part, self.flag_part, probe];
        let registered = toys
            .chain(ours)
            .try_fold(Builder::new(), |builder, register| register(builder));
        registered.expect("the kinds' ids are distinct")
    }

    /// A core under test with these kinds: in the debug mode, on an
    /// ungated toy kernel and an empty store.
    pub fn core(self) -> Core {
        let builder = self.builder().debug_mode().on_store(Store::default());
        toy::ungated(builder, &toy::Watch::default())
    }
}

/// The oracle core of a family under the reading solve: its kinds, the
/// probe and the constant kinds, on an ungated toy kernel and an empty
/// store.
fn reading_oracle_core() -> Core {
    let builder = with_constants(ReadingKinds::HONEST.builder());
    toy::ungated(builder, &toy::Watch::default())
}

/// What an opener told the host: its log of every read of every trial,
/// where it keeps one, and its decision, where it decides.
pub struct Opened {
    pub log: Option<Log>,
    pub decision: Option<Decision>,
}

/// The kind registered as the opener in the core under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Opener {
    /// The probe (`crate::probe`): every read of every trial, logged.
    Probe,
    /// The reading solve: every read of every trial, logged, and decided
    /// by the deciding reads.
    ReadingSolve,
    /// The toy solve (`toy::Solve`), whose constraints are the deciding
    /// reads and nothing else; no log.
    ToySolve,
}

impl Opener {
    /// The core under test: every honest kind, in the debug mode, on an
    /// ungated toy kernel and an empty store.
    pub fn core(self) -> Core {
        match self {
            Opener::Probe | Opener::ToySolve => core_with_probe::<Probe>(Store::default()),
            Opener::ReadingSolve => ReadingKinds::HONEST.core(),
        }
    }

    /// The builder of the oracle core: a fresh core on an empty store, with
    /// the same kinds under the toy ids as the core under test.
    pub fn oracle_core(self) -> fn() -> Core {
        match self {
            Opener::Probe | Opener::ToySolve => fresh_core,
            Opener::ReadingSolve => reading_oracle_core,
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Opener::Probe => "the probe",
            Opener::ReadingSolve => {
                "the reading solve, which reads every constraint of every candidate and \
                 decides by its deciding constraints"
            }
            Opener::ToySolve => "the toy solve, whose constraints are what decides",
        }
    }

    /// How the reference declares the opener to interpret the trials: the
    /// reading solve as a probe over the same bindings, whose trials read
    /// every constraint, as the reading solve does.
    pub fn declared_for_the_reference(self) -> OpenerDeclared {
        match self {
            Opener::ReadingSolve => OpenerDeclared::AsAProbe,
            Opener::Probe | Opener::ToySolve => OpenerDeclared::AsItsKind,
        }
    }

    /// The reads the opener's constraints name, in the family's order: the
    /// family's `reads`, or for the toy solve the `deciding` ones.
    pub fn reads<'a>(self, reads: &'a [ModelPath], deciding: &'a [ModelPath]) -> &'a [ModelPath] {
        match self {
            Opener::Probe | Opener::ReadingSolve => reads,
            Opener::ToySolve => deciding,
        }
    }

    /// What the answers on the snapshot itself depend on, beside the
    /// filling, where the opener supposes `unknowns` to be `candidates`
    /// and `deciding` decides: a solve's parts take its decision.
    pub fn surrounding(
        self,
        unknowns: Vec<ModelPath>,
        candidates: &[Candidate],
        deciding: &[ModelPath],
    ) -> Surrounding {
        match self {
            Opener::Probe => Surrounding::TheFilling,
            Opener::ReadingSolve | Opener::ToySolve => Surrounding::TheDecision {
                unknowns,
                candidates: candidates.to_vec(),
                deciding: deciding.to_vec(),
            },
        }
    }

    /// What the opener `told` over `candidates`, or, where it is not of the
    /// opener's shape, its sight.
    pub fn told(self, told: &Outcome<Erased>, candidates: &[Candidate]) -> Result<Opened, Sight> {
        let not_its_answer = || sight(Answer::Final(told.clone()));
        match self {
            Opener::Probe => match told.clone().downcast::<Log>() {
                Outcome::Value(log) => Ok(Opened {
                    log: Some(Log::clone(&log)),
                    decision: None,
                }),
                _ => Err(not_its_answer()),
            },
            Opener::ReadingSolve => match told.clone().downcast::<Decided>() {
                Outcome::Value(decided) => Ok(Opened {
                    log: Some(decided.log.clone()),
                    decision: Some(decided.decision.clone()),
                }),
                _ => Err(not_its_answer()),
            },
            Opener::ToySolve => {
                let decision = toy_decision(told, candidates).ok_or_else(not_its_answer)?;
                Ok(Opened {
                    log: None,
                    decision: Some(decision),
                })
            }
        }
    }
}

/// The toy solve's answer `told` over `candidates` as a decision: a
/// solution is the first candidate of its parts.
fn toy_decision(told: &Outcome<Erased>, candidates: &[Candidate]) -> Option<Decision> {
    match told.clone().downcast::<toy::Solution>() {
        Outcome::Value(solution) => {
            let parts = || solution.0.iter().copied();
            let of_parts =
                |candidate: &Candidate| candidate.iter().map(|part| part.to_core()).eq(parts());
            let candidate = candidates.iter().position(of_parts)?;
            Some(Decision::At {
                candidate,
                parts: solution.0.clone(),
            })
        }
        Outcome::Failure(Failure::OfKind { kind, code })
            if kind == toy::Solve::ID && code == toy::NO_CANDIDATE_HOLDS =>
        {
            Some(Decision::NoCandidateHolds)
        }
        _ => None,
    }
}
