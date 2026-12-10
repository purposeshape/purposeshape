//! The checks of clause 3 over one case of a solve family: K6, the
//! decision is the one the meaning gives; K7, a decided solve's
//! constraints hold in the real design; K8, the real design is the
//! accepted trial's design; K9, the real design is what the accepted trial
//! saw. The meaning of a candidate is what a fresh core with no view
//! answers on its trial's edited snapshot; the real design is what the
//! host is told with no view on the snapshot the solve answered on. K7 to
//! K9 are judged where the route asked the real design there; K8 and K9
//! where K6 passed, since only there is the accepted trial's edited
//! snapshot that of the decided candidate's meaning.

use crate::probe::{Log, Sight};
use crate::sequences::design::ModelPath;
use crate::sequences::reference::Trial;

use super::mismatch::{Check, Fault, Shown, SolveShown};
use super::openers::{Decision, holds};
use super::oracle::{Edited, Truth};
use super::route::RealDesign;

/// One solve as the judge sees it.
pub struct Solve<'a> {
    pub decision: &'a Decision,
    /// The reads that decide, in their list's order.
    pub deciding: &'a [ModelPath],
    /// How many candidates the problem has.
    pub candidates: usize,
    /// The solve's log of every read of every trial, where it keeps one.
    pub log: Option<&'a Log>,
}

/// What judging one solve found.
pub struct Judged {
    pub faults: Vec<Fault>,
    /// Whether K6 was judged: the edited snapshot of each trial up to the
    /// decision is built and speaks for every deciding read the trial
    /// made, and the reference tried every candidate where none holds.
    pub k6_judged: bool,
    /// Trials up to the decision whose edited snapshot rejects their
    /// candidate by a deciding constraint that is not the first of its
    /// list.
    pub rejected_not_by_the_first: u64,
    /// Paths K8 compared, and reads K9 compared.
    pub by_k8: u64,
    pub by_k9: u64,
}

/// The index, in `deciding`, of the first deciding constraint that does
/// not hold on `edited`; none where all hold.
fn unheld(edited: &Edited, deciding: &[ModelPath]) -> Option<usize> {
    deciding
        .iter()
        .position(|read| !holds(&edited.sights[read]))
}

/// Whether `edited`, the edited snapshot of `trial`, speaks for every
/// deciding read the trial made.
fn speaks_for_the_deciding_reads(trial: &Trial, edited: &Edited, deciding: &[ModelPath]) -> bool {
    let places = trial.read_places().iter().enumerate();
    let mut made = places.filter(|(_, place)| place.as_ref().is_some_and(|p| deciding.contains(p)));
    made.all(|(read, _)| edited.compared.iter().any(|kept| kept.constraint == read))
}

/// What the host was told at `path` with no view.
///
/// # Panics
///
/// Where the real design holds no answer at `path`: it holds one at every
/// read path of the family, and a solve's deciding reads are among them.
fn host_at(real: &RealDesign, path: &ModelPath) -> Sight {
    let heard = real.get(path);
    let heard = heard.unwrap_or_else(|| panic!("the host asked for {path:?} with no view"));
    heard.clone()
}

/// Every fault of `solve` against `truth`, the host having been told
/// `real` with no view on the snapshot the solve answered on, where it
/// asked.
pub fn judge(solve: &Solve, truth: &Truth, real: Option<&RealDesign>) -> Judged {
    let trials = truth.trials();
    let decided = solve.decision.candidate();
    let held: Vec<bool> = (0..trials.len())
        .map(|at| truth.edited[at].as_ref())
        .map(|edited| edited.is_some_and(|edited| unheld(edited, solve.deciding).is_none()))
        .collect();
    let up_to = decided.map_or(trials.len(), |at| at + 1).min(trials.len());
    let spoken_for = |at: usize| {
        let edited = truth.edited[at].as_ref();
        edited.is_some_and(|edited| {
            speaks_for_the_deciding_reads(&trials[at], edited, solve.deciding)
        })
    };
    let every_candidate_tried = decided.is_some() || trials.len() == solve.candidates;
    let k6_judged = every_candidate_tried && (0..up_to).all(spoken_for);
    let meant = held.iter().position(|held| *held);
    let mut judged = Judged {
        faults: Vec::new(),
        k6_judged,
        rejected_not_by_the_first: rejected_not_by_the_first(truth, up_to, decided, solve),
        by_k8: 0,
        by_k9: 0,
    };
    let wrong_decision = (k6_judged && meant != decided).then(|| SolveShown::Decision {
        decided,
        held: held.clone(),
    });
    push(&mut judged, Check::K6, wrong_decision);
    let (Some(accepted), Some(real)) = (decided, real) else {
        return judged;
    };
    let unheld_in_the_real_design = solve.deciding.iter().find_map(|place| {
        let sight = host_at(real, place);
        (!holds(&sight)).then(|| SolveShown::Unheld {
            place: place.clone(),
            sight,
        })
    });
    push(&mut judged, Check::K7, unheld_in_the_real_design);
    if k6_judged && meant == decided {
        the_accepted_trial(solve, truth, real, accepted, &mut judged);
    }
    judged
}

/// How many trials up to the decision are rejected, on their edited
/// snapshot, by a deciding constraint that is not the first of the list.
fn rejected_not_by_the_first(
    truth: &Truth,
    up_to: usize,
    decided: Option<usize>,
    solve: &Solve,
) -> u64 {
    let rejected = (0..up_to).filter(|at| Some(*at) != decided);
    let edited = rejected.filter_map(|at| truth.edited[at].as_ref());
    let first_unheld = edited.filter_map(|edited| unheld(edited, solve.deciding));
    first_unheld.filter(|at| *at > 0).count() as u64
}

/// K8 and K9 on the trial of the candidate at `accepted`, whose edited
/// snapshot is the decision's meaning.
fn the_accepted_trial(
    solve: &Solve,
    truth: &Truth,
    real: &RealDesign,
    accepted: usize,
    judged: &mut Judged,
) {
    let edited = truth.edited[accepted]
        .as_ref()
        .expect("K6 was judged, so the accepted trial's edit is built");
    let mut places: Vec<&ModelPath> = edited.compared.iter().map(|read| &read.place).collect();
    places.sort();
    places.dedup();
    judged.by_k8 += places.len() as u64;
    let real_design = places.into_iter().find_map(|place| {
        let host = host_at(real, place);
        let meant = &edited.sights[place];
        (host != *meant).then(|| SolveShown::RealDesign {
            place: place.clone(),
            host,
            edited: meant.clone(),
        })
    });
    push(judged, Check::K8, real_design);
    let Some(log) = solve.log else {
        return;
    };
    let read_places = truth.trials()[accepted].read_places();
    let reads = log.0[accepted].iter().zip(read_places).enumerate();
    let reads: Vec<_> = reads
        .filter_map(|(read, (saw, place))| Some((read, saw, place.as_ref()?)))
        .collect();
    judged.by_k9 += reads.len() as u64;
    let seen_otherwise = reads.into_iter().find_map(|(read, saw, place)| {
        let host = host_at(real, place);
        (saw.sight != host).then(|| SolveShown::Accepted {
            trial: accepted,
            read,
            place: place.clone(),
            saw: saw.sight.clone(),
            host,
        })
    });
    push(judged, Check::K9, seen_otherwise);
}

fn push(judged: &mut Judged, check: Check, shown: Option<SolveShown>) {
    let fault = shown.map(|shown| Fault {
        check,
        shown: Shown::Solve(Box::new(shown)),
    });
    judged.faults.extend(fault);
}
