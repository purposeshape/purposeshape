//! What one literal-form host shows, read into typed data: each counting
//! constraint's state with where its gap or failure starts, each stated
//! `==`'s miss where it holds, and each term's value. Nothing here reads a
//! decision, a solve or a planning node of the owner: the only decision
//! nodes asked are those of unknowns below it, where a gap starts.

use reify_core::{DimensionVector, InstancePath, PathStep};
use reify_eval_instances::{
    AnswerFailure, DecisionAnswer, DemandError, Host, HostAnswer, Loaded, MeasureAnswer,
    ReasonAnswer, StoppedBy, TermAnswer, VerdictAnswer,
};
use reify_ir::Value;

use crate::case::holds;
use crate::definition::CauseAt;
use crate::design::term_name;
use crate::program::path;
use crate::tolerance;
use crate::trials::TermAt;

/// Could not be judged: what the engine answered, in words. Never a
/// verdict on the solver.
pub type Unjudged = String;

/// A place a gap or a failure starts at, and what it is as 2.1 tells
/// places apart.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub place: InstancePath,
    pub at: CauseAt,
    /// Where the place is an inner unknown whose solve answered a failure
    /// or "none found", what it answered.
    pub inner: Option<Inner>,
}

/// What an inner unknown at a cause's place answered in the literal-form
/// host: a solve's failure, or "none found" with what stopped it.
#[derive(Debug, Clone, PartialEq)]
pub enum Inner {
    Failed(AnswerFailure),
    NoneFound(StoppedBy),
}

impl State {
    /// What the inner unknowns at its starts answered.
    pub fn inner(&self) -> impl Iterator<Item = &Inner> {
        let starts: &[Start] = match self {
            State::Undetermined(starts) | State::Failed(starts) => starts,
            _ => &[],
        };
        starts.iter().filter_map(|start| start.inner.as_ref())
    }
}

/// A constraint's state in one trial.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Satisfied,
    Violated,
    Absent,
    Undetermined(Vec<Start>),
    Failed(Vec<Start>),
}

/// A term's value in one trial.
#[derive(Debug, Clone, PartialEq)]
pub enum TermRead {
    /// A number in SI units, with its dimension as an opaque key: a plain
    /// real and an integer take the key of a dimensionless scalar.
    Value {
        number: f64,
        dimension: String,
    },
    Absent,
    NoValue,
}

/// One literal-form host read.
#[derive(Debug, Clone)]
pub struct Reading {
    /// One per constraint asked, in the order asked.
    pub states: Vec<Result<State, Unjudged>>,
    /// One per constraint asked: how far a satisfied stated `==` misses, as
    /// a fraction of its tolerance; none for any other.
    pub misses: Vec<Option<Result<f64, Unjudged>>>,
    /// One per term asked, in the order asked.
    pub terms: Vec<Result<TermRead, Unjudged>>,
}

impl Reading {
    /// Only the constraints and terms at `constraints` and `terms`, by
    /// index into what was asked, in that order.
    pub fn kept(&self, constraints: &[usize], terms: &[usize]) -> Self {
        Self {
            states: constraints
                .iter()
                .map(|&k| self.states[k].clone())
                .collect(),
            misses: constraints
                .iter()
                .map(|&k| self.misses[k].clone())
                .collect(),
            terms: terms.iter().map(|&k| self.terms[k].clone()).collect(),
        }
    }
}

/// What `loaded` on `host` shows of `constraints` and `terms` inside
/// `owner`, a miss read for each of `constraints` that `equalities` names.
pub fn read(
    host: &mut Host,
    loaded: &Loaded,
    owner: &InstancePath,
    constraints: &[InstancePath],
    equalities: &[InstancePath],
    terms: &[TermAt],
) -> Reading {
    let states: Vec<Result<State, Unjudged>> = constraints
        .iter()
        .map(|constraint| state(host, loaded, owner, constraint))
        .collect();
    let misses = constraints
        .iter()
        .zip(&states)
        .map(|(constraint, state)| {
            (equalities.contains(constraint) && matches!(state, Ok(State::Satisfied)))
                .then(|| miss(host, loaded, constraint))
        })
        .collect();
    let terms = terms
        .iter()
        .map(|term| term_read(host, loaded, owner, term))
        .collect();
    Reading {
        states,
        misses,
        terms,
    }
}

fn state(
    host: &mut Host,
    loaded: &Loaded,
    owner: &InstancePath,
    constraint: &InstancePath,
) -> Result<State, Unjudged> {
    let unjudged = |answer: &dyn std::fmt::Debug| format!("`{constraint}` answered {answer:?}");
    match host.answer(loaded, constraint) {
        Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied)) => Ok(State::Satisfied),
        Ok(HostAnswer::Verdict(VerdictAnswer::Violated)) => Ok(State::Violated),
        Ok(HostAnswer::Absent) => Ok(State::Absent),
        Ok(HostAnswer::Verdict(VerdictAnswer::Undetermined(class))) => {
            match host.gap(loaded, constraint) {
                Ok(Some(gap)) => {
                    starts(host, loaded, owner, constraint, &gap.starts_at).map(State::Undetermined)
                }
                other => Err(format!(
                    "`{constraint}` is undetermined ({class:?}) and its gap answers {other:?}"
                )),
            }
        }
        Ok(HostAnswer::Failed(AnswerFailure::PresenceUndetermined(class))) => Err(format!(
            "`{constraint}` is of undetermined presence ({class:?}): its gap cannot be read from outside"
        )),
        Ok(HostAnswer::Failed(failure)) => match host.blocked_by(loaded, constraint) {
            Ok(Some(places)) => starts(host, loaded, owner, constraint, &places).map(State::Failed),
            other => Err(format!(
                "`{constraint}` failed {failure:?} and `blocked_by` gives {other:?}"
            )),
        },
        other => Err(unjudged(&other)),
    }
}

fn starts(
    host: &mut Host,
    loaded: &Loaded,
    owner: &InstancePath,
    constraint: &InstancePath,
    places: &[Vec<PathStep>],
) -> Result<Vec<Start>, Unjudged> {
    places
        .iter()
        .map(|steps| {
            let place = InstancePath::from_steps(constraint.root().clone(), steps.clone())
                .map_err(|error| format!("a start of `{constraint}` is no path: {error}"))?;
            let (at, inner) = cause_at(host, loaded, owner, &place)?;
            Ok(Start { place, at, inner })
        })
        .collect()
}

/// What the place at `place` is: an unknown of an instance below `owner`,
/// by what its own decision node answers in this host, with that answer
/// where it is a failure or "none found"; else a place.
fn cause_at(
    host: &mut Host,
    loaded: &Loaded,
    owner: &InstancePath,
    place: &InstancePath,
) -> Result<(CauseAt, Option<Inner>), Unjudged> {
    let Some((last, above)) = place.steps().split_last() else {
        return Ok((CauseAt::Place, None));
    };
    let Ok(instance) = InstancePath::from_steps(place.root().clone(), above.to_vec()) else {
        return Ok((CauseAt::Place, None));
    };
    if !holds(owner, &instance) || !lists_unknown(host, loaded, &instance, last) {
        return Ok((CauseAt::Place, None));
    }
    let node = InstancePath::from_steps(
        place.root().clone(),
        above
            .iter()
            .cloned()
            .chain([PathStep::Solves, last.clone()])
            .collect(),
    )
    .map_err(|error| format!("`{place}`'s decision node is no path: {error}"))?;
    match host.answer(loaded, &node) {
        Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoneFound {
            stopped_by,
            ..
        }))) => Ok((CauseAt::InnerNoneFound, Some(Inner::NoneFound(stopped_by)))),
        Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(_))) => {
            Ok((CauseAt::InnerUndecided, None))
        }
        Ok(HostAnswer::Failed(failure)) => Ok((CauseAt::InnerFailed, Some(Inner::Failed(failure)))),
        other => Err(format!(
            "a gap starts at the inner unknown `{place}`, whose decision node `{node}` answers {other:?}"
        )),
    }
}

fn lists_unknown(
    host: &mut Host,
    loaded: &Loaded,
    instance: &InstancePath,
    step: &PathStep,
) -> bool {
    let Ok(problem) = instance.then(PathStep::Problem) else {
        return false;
    };
    match host.answer(loaded, &problem) {
        Ok(HostAnswer::Problem(answer)) => answer
            .unknowns
            .iter()
            .any(|unknown| unknown.at.as_slice() == std::slice::from_ref(step)),
        _ => false,
    }
}

/// A miss under this fraction of its tolerance is recorded as 0. This
/// mirrors the plan's rounding mechanism (docs/prds/solve-on-the-core.md
/// 5.7, "Closeness and rounding"): it is not a statement of the
/// specification, which compares misses as they are.
const ROUNDING: f64 = 1e-6;

/// How far the satisfied `==` at `constraint` misses: its first
/// difference over the stated tolerance of a length, 0 under [`ROUNDING`];
/// an integer's is 0.
fn miss(host: &mut Host, loaded: &Loaded, constraint: &InstancePath) -> Result<f64, Unjudged> {
    let measure = host.measure(loaded, constraint);
    let first = match &measure {
        Ok(MeasureAnswer::Measure { differences, .. }) => differences.first(),
        _ => None,
    };
    match first {
        Some(Value::Int(_)) => Ok(0.0),
        Some(
            difference @ Value::Scalar {
                si_value,
                dimension,
            },
        ) if *dimension == DimensionVector::LENGTH => {
            let tolerance = tolerance::of(difference).ok_or_else(|| {
                format!("`{constraint}`'s difference {difference:?} has no tolerance")
            })?;
            let miss = si_value.abs() / tolerance;
            Ok(if miss < ROUNDING { 0.0 } else { miss })
        }
        _ => Err(format!(
            "the stated `==` `{constraint}` measures {measure:?}: no length or integer difference"
        )),
    }
}

fn term_read(
    host: &mut Host,
    loaded: &Loaded,
    owner: &InstancePath,
    term: &TermAt,
) -> Result<TermRead, Unjudged> {
    if term.instance == *owner {
        let at = path(&format!("{owner}.{}", term_name(term.term)));
        return match host.answer(loaded, &at) {
            Ok(HostAnswer::Value(value)) => term_value(&value, term),
            Ok(HostAnswer::Absent) => Ok(TermRead::Absent),
            other => Err(term_unjudged(term, &other)),
        };
    }
    match host.term(loaded, &term.instance, term.objective, term.term) {
        Ok(TermAnswer::Value(value)) => term_value(&value, term),
        Ok(TermAnswer::Undefined(_) | TermAnswer::PresenceUndetermined(_)) => Ok(TermRead::NoValue),
        Ok(TermAnswer::Absent) => Ok(TermRead::Absent),
        other => Err(term_unjudged(term, &other)),
    }
}

/// A term's value as read: no value where it is undefined.
pub fn term_value(value: &Value, term: &TermAt) -> Result<TermRead, Unjudged> {
    if value.is_undef() {
        return Ok(TermRead::NoValue);
    }
    let (number, dimension) = match value {
        Value::Scalar {
            si_value,
            dimension,
        } => (*si_value, *dimension),
        #[allow(clippy::cast_precision_loss)]
        Value::Int(integer) => (*integer as f64, DimensionVector::DIMENSIONLESS),
        Value::Real(real) => (*real, DimensionVector::DIMENSIONLESS),
        other => return Err(term_unjudged(term, &Ok::<_, DemandError>(other))),
    };
    Ok(TermRead::Value {
        number,
        dimension: format!("{dimension:?}"),
    })
}

fn term_unjudged(term: &TermAt, answer: &dyn std::fmt::Debug) -> Unjudged {
    format!(
        "term {} of objective {} of `{}` answered {answer:?}",
        term.term, term.objective, term.instance
    )
}
