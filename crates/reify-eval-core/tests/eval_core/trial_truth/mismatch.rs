//! What a failure of the check says: the check that failed, in words;
//! what a failure of it is; and what the case showed against it, naming
//! the oracle. A `Mismatch` reads without the code.

use std::fmt;

use crate::probe::{Saw, Sight};
use crate::sequences::design::ModelPath;

use super::route::Broken;
use super::template::{K1Bound, KindOfFamily, shown};

/// A check of a case, or of what the check itself relies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Check {
    /// No disagreement of the debug mode; every answer told final.
    Always,
    /// The opener's answer is of its kind's shape: a log has a row per
    /// trial of the reference, and a read per constraint in each.
    LinesUp,
    /// K1 builds the edit and leaves out the reads the family expects.
    K1Bound,
    K1,
    K2,
    K3,
    K4,
    K6,
    K7,
    K8,
    K9,
    /// In a probe family, the trials leave no trace in the real design.
    NoTrace,
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Check::Always => {
                "Always: the debug mode never disagrees, and every answer told is final"
            }
            Check::LinesUp => {
                "the opener's answer lines up with the trials: of its kind's shape, with a row \
                 of its log for each trial the reference ran, and in it a read for each \
                 constraint"
            }
            Check::K1Bound => {
                "the bound of K1: each trial's edited snapshot is built, and leaves reads out, \
                 as the family expects"
            }
            Check::K1 => {
                "K1, the edited snapshot: a read through the view gives what a fresh core \
                 with no view answers on the snapshot edited to hold what the trial supposed"
            }
            Check::K2 => {
                "K2, not depended, so the surrounding state's: a read flagged \"did not \
                 depend\" gives what a fresh core answers on the snapshot itself (contract \
                 6, fourth bullet)"
            }
            Check::K3 => {
                "K3, did not depend only if no supposed place was read on the way: the \
                 trial's working-out of the read reached a place the trial supposed, so the \
                 flag says \"depended\". The contract does not state this direction"
            }
            Check::K4 => {
                "K4, the flag is not over-cautious: the trial's working-out of the read \
                 reached no place the trial supposed, so the flag says \"did not depend\". \
                 The contract does not state this direction"
            }
            Check::K6 => {
                "K6, the decision is the one the meaning gives: the solve decides the first \
                 candidate all of whose deciding constraints hold (absent, or an int of zero \
                 or more), each as a fresh core with no view answers it on the edited \
                 snapshot of that candidate's trial; or that no candidate holds, where none \
                 does"
            }
            Check::K7 => {
                "K7, a decided solve's constraints hold in the real design: where the solve \
                 decided, each deciding constraint, asked by the host with no view, holds \
                 (absent, or an int of zero or more)"
            }
            Check::K8 => {
                "K8, the real design is the accepted trial's design: where the solve decided, \
                 the host's answer at each read path, with no view, is what a fresh core with \
                 no view answers there on the snapshot edited to hold the decided parts"
            }
            Check::K9 => {
                "K9, the real design is what the accepted trial saw: where the solve decided, \
                 each read of the accepted trial gave the host's answer at its path, asked \
                 with no view"
            }
            Check::NoTrace => {
                "the trials leave no trace in the real design: in a probe family, the host's \
                 answer at each read path, asked with no view on the snapshot the probe \
                 answered on, is what a fresh core answers there on that snapshot"
            }
        })
    }
}

/// What a failure of a check is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Defect,
    NotItsOwnRule,
    Question,
    TheChecks,
}

impl fmt::Display for Grade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Grade::Defect => "a defect of the engine",
            Grade::NotItsOwnRule => {
                "a finding that the engine does not follow its own rule (one rule for every \
                 view); the view does not keep the requirement that it supposes only places \
                 that read its opener, so no claim is made that the answer expected is \
                 ratified meaning"
            }
            Grade::Question => {
                "a question for the project owner: the contract does not state this \
                 direction of the flag, and no definition of \"depended\" is ratified"
            }
            Grade::TheChecks => {
                "a fault of the check's own bound: what the family expects of the edited \
                 snapshot no longer holds, so the family or the test bed it reads \
                 (edited_snapshot, single_view_reads) changed; not by itself a fault of the \
                 engine"
            }
        })
    }
}

/// What a failure of `check` is, in a family of `kind`. A solve family's
/// view keeps the requirement that it supposes only places that read its
/// opener, so there a wrong answer is a defect; a probe family's does
/// not.
pub fn grade(check: Check, kind: KindOfFamily) -> Grade {
    match (check, kind) {
        (Check::Always, _) => Grade::Defect,
        (Check::K1Bound, _) => Grade::TheChecks,
        (Check::K3 | Check::K4, _) => Grade::Question,
        (Check::K6 | Check::K7 | Check::K8 | Check::K9 | Check::NoTrace, _) => Grade::Defect,
        (Check::LinesUp | Check::K1 | Check::K2, KindOfFamily::Probe) => Grade::NotItsOwnRule,
        (Check::LinesUp | Check::K1 | Check::K2, KindOfFamily::Solve) => Grade::Defect,
    }
}

/// What a check's oracle gives where the log does not.
#[derive(Debug, Clone, PartialEq)]
pub enum Against {
    /// What a fresh core with no view answers on the trial's edited
    /// snapshot.
    Edited(Sight),
    /// What a fresh core answers on the snapshot itself.
    Surrounding(Sight),
    /// Whether the reference's trace of the trial's working-out of the
    /// read reached a place the trial supposed.
    Trace { reached: bool },
}

impl fmt::Display for Against {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Against::Edited(sight) => write!(
                f,
                "a fresh core with no view answers {sight:?} there on the trial's edited \
                 snapshot"
            ),
            Against::Surrounding(sight) => write!(
                f,
                "a fresh core answers {sight:?} there on the snapshot itself"
            ),
            Against::Trace { reached: true } => f.write_str(
                "the reference's trace of the trial's working-out of the read reached a \
                 supposed place",
            ),
            Against::Trace { reached: false } => f.write_str(
                "the reference's trace of the trial's working-out of the read reached no \
                 supposed place",
            ),
        }
    }
}

/// The read of constraint `read` in trial `trial`, both from zero, of
/// `place`, and what its check's oracle gives.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadShown {
    pub trial: usize,
    pub read: usize,
    pub place: Option<ModelPath>,
    pub saw: Saw,
    pub against: Against,
}

impl fmt::Display for ReadShown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ReadShown {
            trial,
            read,
            place,
            saw,
            against,
        } = self;
        let flagged = match saw.depended {
            true => "\"depended\"",
            false => "\"did not depend\"",
        };
        let place = place.as_ref().map_or_else(|| "no node".to_owned(), shown);
        write!(
            f,
            "in trial {trial}, the read c{read}, of {place}, gave {:?}, flagged {flagged}; \
             {against}",
            saw.sight
        )
    }
}

/// What a solve showed against K6 to K9. Trials are numbered from zero,
/// as the case lists its candidates.
#[derive(Debug, Clone, PartialEq)]
pub enum SolveShown {
    /// The solve decided `decided` (none: no candidate holds); on the
    /// edited snapshot of each trial the reference ran, whether every
    /// deciding constraint holds.
    Decision {
        decided: Option<usize>,
        held: Vec<bool>,
    },
    /// The deciding constraint at `place`, asked by the host with no view,
    /// gave `sight`.
    Unheld { place: ModelPath, sight: Sight },
    /// The host's answer at `place` with no view, and what a fresh core
    /// answers there on the accepted trial's edited snapshot.
    RealDesign {
        place: ModelPath,
        host: Sight,
        edited: Sight,
    },
    /// The read of constraint `read` in the accepted trial, of `place`,
    /// gave `saw`; the host's answer there with no view is `host`.
    Accepted {
        trial: usize,
        read: usize,
        place: ModelPath,
        saw: Sight,
        host: Sight,
    },
}

impl fmt::Display for SolveShown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let decided = |at: &Option<usize>| match at {
            Some(at) => format!("the candidate of trial {at}"),
            None => "that no candidate holds".to_owned(),
        };
        match self {
            SolveShown::Decision { decided: at, held } => {
                let meant = held.iter().position(|held| *held);
                write!(
                    f,
                    "the solve decided {}; on the edited snapshot of each trial the reference \
                     ran, whether every deciding constraint holds: {held:?}, so the meaning \
                     decides {}",
                    decided(at),
                    decided(&meant)
                )
            }
            SolveShown::Unheld { place, sight } => write!(
                f,
                "the deciding constraint {}, asked by the host with no view, gave {sight:?}, \
                 which does not hold",
                shown(place)
            ),
            SolveShown::RealDesign {
                place,
                host,
                edited,
            } => write!(
                f,
                "the host's answer at {}, with no view, is {host:?}; a fresh core with no \
                 view answers {edited:?} there on the snapshot edited to hold the decided \
                 parts",
                shown(place)
            ),
            SolveShown::Accepted {
                trial,
                read,
                place,
                saw,
                host,
            } => write!(
                f,
                "in the accepted trial {trial}, the read c{read}, of {}, gave {saw:?}; the \
                 host's answer there, with no view, is {host:?}",
                shown(place)
            ),
        }
    }
}

/// What a case showed against a check.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Broken(Broken),
    /// The opener told something other than its kind's answer over the
    /// reference's trials: `told` in words.
    NotLinedUp {
        told: String,
        trials: Vec<usize>,
    },
    /// Trial `trial`, from zero, against the family's bound.
    Bound {
        trial: usize,
        expected: K1Bound,
        found: K1Bound,
    },
    Read(Box<ReadShown>),
    Solve(Box<SolveShown>),
    Traced(Box<TracedShown>),
}

/// The host's answer at `place` with no view, and what a fresh core
/// answers there on the same snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct TracedShown {
    pub place: ModelPath,
    pub host: Sight,
    pub fresh: Sight,
}

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Shown::Broken(broken) => write!(f, "{broken}"),
            Shown::NotLinedUp { told, trials } => write!(
                f,
                "the opener told {told}, where the reference ran {} trials of {trials:?} reads",
                trials.len()
            ),
            Shown::Bound {
                trial,
                expected,
                found,
            } => write!(
                f,
                "in trial {trial}, the family expects {} and the trial gives {}",
                expected.in_words(),
                found.in_words()
            ),
            Shown::Read(read) => write!(f, "{read}"),
            Shown::Solve(solve) => write!(f, "{solve}"),
            Shown::Traced(traced) => {
                let TracedShown { place, host, fresh } = &**traced;
                write!(
                    f,
                    "the host's answer at {}, with no view, is {host:?}; a fresh core answers \
                 {fresh:?} there on the same snapshot",
                    shown(place)
                )
            }
        }
    }
}

/// One check failed by one case.
#[derive(Debug, Clone, PartialEq)]
pub struct Fault {
    pub check: Check,
    pub shown: Shown,
}

/// A fault, what a failure of its check is, and the case in words.
#[derive(Debug, Clone, PartialEq)]
pub struct Mismatch {
    pub fault: Fault,
    pub grade: Grade,
    pub case: String,
}

impl Mismatch {
    pub fn new(fault: Fault, kind: KindOfFamily, case: String) -> Self {
        let grade = grade(fault.check, kind);
        Mismatch { fault, grade, case }
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.fault.check)?;
        writeln!(f, "a failure of it is {}", self.grade)?;
        writeln!(f, "{}", self.case)?;
        write!(f, "{}", self.fault.shown)
    }
}
