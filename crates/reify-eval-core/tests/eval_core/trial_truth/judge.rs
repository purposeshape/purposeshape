//! The checks of clauses 1 and 2 over one log (design 4), each read judged
//! alone against the truth of its design: K1, the edited snapshot; K2, not
//! depended, so the surrounding state's; K3, did not depend only if no
//! supposed place was read on the way; K4, the flag is not over-cautious.
//! Beside them, that the log lines up with the reference's trials, that
//! K1 compares what the family expects, and the line "Always". A read
//! failing several checks is reported under the first. A failure is a
//! `Mismatch`, which reads without the code and says of itself what a
//! failure of it is.

use std::fmt;

use reify_eval_core::{Answer, Erased, Outcome};

use crate::probe::{Log, Saw, Sight};
use crate::sequences::design::ModelPath;
use crate::sequences::edited_trials::sight;
use crate::sequences::reference::Trial;

use super::oracle::Truth;
use super::route::Broken;
use super::template::{K1Bound, KindOfFamily, shown};

/// A check of design section 4, or of what the check itself relies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Check {
    /// No disagreement of the debug mode; every answer told final.
    Always,
    /// The opener's log has a row per trial of the reference, and a read
    /// per constraint in each.
    LinesUp,
    /// K1 builds the edit and leaves out the reads the family expects.
    K1Bound,
    K1,
    K2,
    K3,
    K4,
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Check::Always => {
                "Always: the debug mode never disagrees, and every answer told is final"
            }
            Check::LinesUp => {
                "the log lines up with the trials: a row for each trial the reference ran, \
                 and in it a read for each constraint"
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
        })
    }
}

/// What a failure of a check is (design 2).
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

/// What a failure of `check` is, in a family of `kind`.
pub fn grade(check: Check, kind: KindOfFamily) -> Grade {
    match (check, kind) {
        (Check::Always, _) => Grade::Defect,
        (Check::K1Bound, _) => Grade::TheChecks,
        (Check::K3 | Check::K4, _) => Grade::Question,
        (Check::LinesUp | Check::K1 | Check::K2, KindOfFamily::Probe) => Grade::NotItsOwnRule,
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

/// What a case showed against a check.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Broken(Broken),
    /// The opener told something other than a log of the reference's
    /// trials: `told` in words.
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
}

/// The read of constraint `read` in trial `trial`, both from zero, of
/// `place`, and what its check's oracle gives.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadShown {
    trial: usize,
    read: usize,
    place: Option<ModelPath>,
    saw: Saw,
    against: Against,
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
        let place = place.as_ref().map_or_else(|| "no node".to_owned(), shown);
        let flagged = match saw.depended {
            true => "\"depended\"",
            false => "\"did not depend\"",
        };
        write!(
            f,
            "in trial {trial}, the read c{read}, of {place}, gave {:?}, flagged {flagged}; \
             {against}",
            saw.sight
        )
    }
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
                "in trial {trial}, the family expects {expected:?} and the trial gives {found:?}"
            ),
            Shown::Read(read) => write!(f, "{read}"),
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

/// The opener's answer as a log, or the fault that it is not one of the
/// reference's trials.
pub fn log_of(told: &Outcome<Erased>, truth: &Truth) -> Result<Log, Fault> {
    let trials: Vec<usize> = truth
        .trials()
        .iter()
        .map(|trial| trial.read_places().len())
        .collect();
    let not_lined_up = |told: String| Fault {
        check: Check::LinesUp,
        shown: Shown::NotLinedUp {
            told,
            trials: trials.clone(),
        },
    };
    let log = match told.clone().downcast::<Log>() {
        Outcome::Value(log) => Log::clone(&log),
        _ => {
            let told = sight(Answer::Final(told.clone()));
            return Err(not_lined_up(format!("{told:?}")));
        }
    };
    let rows: Vec<usize> = log.0.iter().map(Vec::len).collect();
    match rows == trials {
        true => Ok(log),
        false => Err(not_lined_up(format!("a log of {rows:?} reads"))),
    }
}

/// Every fault of `log`, which lines up with the trials of `truth`, read
/// by read, each read's under its first check failed; K1 bounded as
/// `bound` says.
pub fn judge(log: &Log, truth: &Truth, bound: K1Bound) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (at, (trial, row)) in truth.trials().iter().zip(&log.0).enumerate() {
        let found = found_bound(truth, at, trial);
        if found != bound {
            faults.push(Fault {
                check: Check::K1Bound,
                shown: Shown::Bound {
                    trial: at,
                    expected: bound,
                    found,
                },
            });
        }
        for (read, saw) in row.iter().enumerate() {
            if let Some(fault) = judged(truth, at, trial, read, saw) {
                faults.push(fault);
            }
        }
    }
    faults
}

/// What K1 compares in trial `at`.
fn found_bound(truth: &Truth, at: usize, trial: &Trial) -> K1Bound {
    let reads = trial.read_places().len();
    match &truth.edited[at] {
        Some(edited) => K1Bound {
            edit_built: true,
            left_out: reads - edited.compared.len(),
        },
        None => K1Bound {
            edit_built: false,
            left_out: reads,
        },
    }
}

/// The first of K1 to K4 the read of constraint `read` in trial `at`
/// fails, if any.
fn judged(truth: &Truth, at: usize, trial: &Trial, read: usize, saw: &Saw) -> Option<Fault> {
    let place = trial.read_places()[read].clone();
    let fault = |check, against| Fault {
        check,
        shown: Shown::Read(Box::new(ReadShown {
            trial: at,
            read,
            place: place.clone(),
            saw: saw.clone(),
            against,
        })),
    };
    let edited = truth.edited[at].as_ref();
    let compared = edited.filter(|edited| edited.compared.iter().any(|c| c.constraint == read));
    if let (Some(edited), Some(place)) = (compared, &place) {
        let answer = &edited.sights[place];
        if saw.sight != *answer {
            return Some(fault(Check::K1, Against::Edited(answer.clone())));
        }
    }
    if let (false, Some(place)) = (saw.depended, &place) {
        let answer = &truth.surrounding[place];
        if saw.sight != *answer {
            return Some(fault(Check::K2, Against::Surrounding(answer.clone())));
        }
    }
    let reached = place
        .as_ref()
        .is_some_and(|place| truth.depended[at].contains(place));
    match (reached, saw.depended) {
        (true, false) => Some(fault(Check::K3, Against::Trace { reached })),
        (false, true) => Some(fault(Check::K4, Against::Trace { reached })),
        _ => None,
    }
}
