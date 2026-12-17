//! What a failure of the check says: the check that failed, in words;
//! what a failure of it is; and what the case showed against it, naming
//! the oracle. A `Mismatch` reads without the code; a walk keeps the first
//! of each check it failed (`Failures`).

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;

use crate::probe::{Saw, Sight};
use crate::sequences::design::ModelPath;
use crate::sequences::seen::Seen;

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
    /// An opener whose unknown names no place of its own answers "not
    /// supposable".
    NotSupposable,
    /// A solve whose trial reaches it again answers "cycle" and decides
    /// nothing.
    RingAtTheOpener,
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
                 6: an answer that did not depend on a view's own substitution is an answer \
                 of the state the view was opened in)"
            }
            Check::K3 => {
                "K3, the flag misses no dependence: by the reference's trace of the trial \
                 (contract 6, \"What \"depended\" means\"), working out the read depended on \
                 the trial's substitution, so the flag says \"depended\""
            }
            Check::K4 => {
                "K4, the flag is not over-cautious: by the reference's trace of the trial \
                 (contract 6, \"What \"depended\" means\"), working out the read did not \
                 depend on the trial's substitution, so the flag says \"did not depend\""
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
            Check::NotSupposable => {
                "what cannot be supposed: an opener one of whose unknowns names no place of \
                 its own (an input, a constant, or a place an earlier unknown names) answers \
                 the failure \"not supposable\" naming that unknown and tells no log, and it \
                 and every other node answer as the reference interpreter answers (contract 6, \
                 second bullet: what a view substitutes has exactly one path)"
            }
            Check::RingAtTheOpener => {
                "a ring at the opener: a solve whose trial reaches the solve again under its \
                 own view answers \"cycle\" (contract 7.7) and decides nothing: each of its \
                 parts answers a failure, no answer is an int a candidate supposed, and every \
                 node answers as the reference interpreter answers"
            }
        })
    }
}

/// What a failure of a check is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Defect,
    NotItsOwnRule,
    TheChecks,
    TheEngines,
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
            Grade::TheChecks => {
                "a fault of the check's own bound: what the family expects of the edited \
                 snapshot no longer holds, so the family or the test bed it reads \
                 (edited_snapshot, single_view_reads) changed; not by itself a fault of the \
                 engine"
            }
            Grade::TheEngines => {
                "a change in what the engine does: that an opener reached again under its own \
                 view answers \"cycle\" is the engine's behaviour, not settled meaning, so a \
                 change here is reported and is not by itself a defect"
            }
        })
    }
}

/// What a failure of `check` is, in a family of `kind`. A solve family's
/// view keeps the requirement that it supposes only places that read its
/// opener, so there a wrong answer is a defect; a probe family's does
/// not. A wrong flag (K3, K4) is a defect in both: contract 6, "What
/// "depended" means", says the core gives flags by the same rule under a
/// view that breaks the requirement.
pub fn grade(check: Check, kind: KindOfFamily) -> Grade {
    match (check, kind) {
        (Check::Always, _) => Grade::Defect,
        (Check::K1Bound, _) => Grade::TheChecks,
        (Check::K3 | Check::K4, _) => Grade::Defect,
        (Check::K6 | Check::K7 | Check::K8 | Check::K9 | Check::NoTrace, _) => Grade::Defect,
        (Check::RingAtTheOpener, _) => Grade::TheEngines,
        (Check::LinesUp | Check::K1 | Check::K2 | Check::NotSupposable, KindOfFamily::Probe) => {
            Grade::NotItsOwnRule
        }
        (Check::LinesUp | Check::K1 | Check::K2 | Check::NotSupposable, KindOfFamily::Solve) => {
            Grade::Defect
        }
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
    /// Whether, by the reference's trace of the trial (contract 6, "What
    /// "depended" means"), working out the read depended on the trial's
    /// substitution. Not whether it reached a supposed place: a supposed
    /// place its parent does not declare, or a child its body declared
    /// before the reads that depended, is reached and need not depend.
    Trace { depended: bool },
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
            Against::Trace { depended: true } => f.write_str(
                "by the reference's trace of the trial, working out the read depended on the \
                 trial's substitution",
            ),
            Against::Trace { depended: false } => f.write_str(
                "by the reference's trace of the trial, working out the read did not depend \
                 on the trial's substitution",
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
    Host(Box<HostShown>),
}

/// The host's answer at `place`, asked with no view, and what a check holds
/// it against.
#[derive(Debug, Clone, PartialEq)]
pub struct HostShown {
    pub place: ModelPath,
    pub host: Seen,
    pub against: HostAgainst,
}

/// What a check holds a host's answer against.
#[derive(Debug, Clone, PartialEq)]
pub enum HostAgainst {
    /// What the reference interpreter answers there.
    Reference(Seen),
    /// What the check states the answer must be, in words.
    Stated(String),
}

impl fmt::Display for HostShown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let HostShown {
            place,
            host,
            against,
        } = self;
        write!(
            f,
            "the host's answer at {}, with no view, is {host:?}; ",
            shown(place)
        )?;
        match against {
            HostAgainst::Reference(reference) => {
                write!(f, "the reference interpreter answers {reference:?} there")
            }
            HostAgainst::Stated(words) => write!(f, "the check states that it is {words}"),
        }
    }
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
            Shown::Host(host) => write!(f, "{host}"),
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

/// The first mismatch a walk met of each check it failed.
#[derive(Debug, Default)]
pub struct Failures(BTreeMap<Check, Mismatch>);

impl Failures {
    /// Keeps the mismatch `mismatch` makes of `fault`, where its check has
    /// failed nowhere before.
    pub fn keep(&mut self, fault: Fault, mismatch: impl FnOnce(Fault) -> Mismatch) {
        if let Entry::Vacant(entry) = self.0.entry(fault.check) {
            entry.insert(mismatch(fault));
        }
    }

    /// The first mismatch of each check failed, in the order of checks.
    pub fn mismatches(&self) -> impl Iterator<Item = &Mismatch> {
        self.0.values()
    }

    /// `reached`, where no check failed; else these failures.
    pub fn or_reached<T>(self, reached: T) -> Result<T, Failures> {
        match self.0.is_empty() {
            true => Ok(reached),
            false => Err(self),
        }
    }
}

impl fmt::Display for Failures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mismatches: Vec<_> = self.0.values().map(Mismatch::to_string).collect();
        write!(f, "{}", mismatches.join("\n\n"))
    }
}

mod tests {
    use super::{Check, Grade, grade};
    use crate::trial_truth::template::KindOfFamily;

    #[test]
    fn k3_and_k4_are_defects_of_the_engine_in_both_kinds_of_family() {
        for check in [Check::K3, Check::K4] {
            for kind in [KindOfFamily::Probe, KindOfFamily::Solve] {
                assert_eq!(
                    grade(check, kind),
                    Grade::Defect,
                    "a failure of {check:?} in a {kind:?} family is a defect of the engine"
                );
            }
        }
    }
}
