//! The checks of clauses 1 and 2 over one log, each read judged alone
//! against the truth of its design: K1, the edited snapshot; K2, not
//! depended, so the surrounding state's; K3, the flag misses no
//! dependence; K4, the flag is not over-cautious.
//! Beside them, that the log lines up with the reference's trials and that
//! K1 compares what the family expects; and, in a probe family, that the
//! trials leave no trace in the real design. A read failing several checks
//! is reported under the first.

use std::collections::BTreeSet;

use crate::probe::{Log, Saw};
use crate::sequences::design::ModelPath;
use crate::sequences::reference::Trial;

use super::mismatch::{Against, Check, Fault, ReadShown, Shown, TracedShown};
use super::oracle::Truth;
use super::route::RealDesign;
use super::template::K1Bound;

/// The first path at which `real`, the host's answers with no view on the
/// snapshot of `truth`, is not what a fresh core answers there.
pub fn traced(real: &RealDesign, truth: &Truth) -> Option<Fault> {
    let differs = real
        .iter()
        .find(|(place, host)| truth.surrounding[*place] != **host);
    differs.map(|(place, host)| Fault {
        check: Check::NoTrace,
        shown: Shown::Traced(Box::new(TracedShown {
            place: place.clone(),
            host: host.clone(),
            fresh: truth.surrounding[place].clone(),
        })),
    })
}

/// How many reads each trial of `truth` made.
fn reads_per_trial(truth: &Truth) -> Vec<usize> {
    let trials = truth.trials().iter();
    trials.map(|trial| trial.read_places().len()).collect()
}

/// The fault that the opener told `told`, in words, which is not its
/// kind's answer over the trials of `truth`.
pub fn not_lined_up(told: String, truth: &Truth) -> Fault {
    Fault {
        check: Check::LinesUp,
        shown: Shown::NotLinedUp {
            told,
            trials: reads_per_trial(truth),
        },
    }
}

/// `log`, where it has a row per trial of `truth` and a read per read of
/// the trial in each; else the fault that it does not line up.
pub fn lined_up(log: Log, truth: &Truth) -> Result<Log, Fault> {
    let rows: Vec<usize> = log.0.iter().map(Vec::len).collect();
    match rows == reads_per_trial(truth) {
        true => Ok(log),
        false => Err(not_lined_up(format!("a log of {rows:?} reads"), truth)),
    }
}

/// Every fault of `log`, which lines up with the trials of `truth`, read
/// by read, each read's under its first check failed; K1 in each trial
/// bounded as `bounds` says for it.
pub fn judge(log: &Log, truth: &Truth, bounds: &[K1Bound]) -> Vec<Fault> {
    let mut faults = Vec::new();
    let trials = truth.trials().iter().zip(&log.0).zip(bounds);
    for (at, ((trial, row), bound)) in trials.enumerate() {
        let found = found_bound(truth, at, trial);
        if found != *bound {
            faults.push(Fault {
                check: Check::K1Bound,
                shown: Shown::Bound {
                    trial: at,
                    expected: bound.clone(),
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
    let Some(edited) = &truth.edited[at] else {
        return K1Bound::NoEdit;
    };
    let compared: BTreeSet<&ModelPath> = edited.compared.iter().map(|read| &read.place).collect();
    let places = trial.read_places().iter().flatten();
    let left_out = places.filter(|place| !compared.contains(place)).cloned();
    K1Bound::Edit {
        left_out: left_out.collect(),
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
    let depended_by_the_trace = place
        .as_ref()
        .is_some_and(|place| truth.depended[at].contains(place));
    let against = Against::Trace {
        depended: depended_by_the_trace,
    };
    match (depended_by_the_trace, saw.depended) {
        (true, false) => Some(fault(Check::K3, against)),
        (false, true) => Some(fault(Check::K4, against)),
        _ => None,
    }
}
