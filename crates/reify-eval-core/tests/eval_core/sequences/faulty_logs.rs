//! The probe whose log a fault misreports, registered in the honest probe's
//! place, and the design the comparison is shown to fail on with it.

use std::marker::PhantomData;

use reify_eval_core::{Cx, Kind, KindId, Outcome, Produced};

use super::design::{Inputs, Part};
use super::under_r::{candidate, on_trial, read};
use crate::probe::{Log, Probe};

/// What a faulty probe does to the honest probe's log.
pub trait Fault: 'static {
    fn misreport(log: &Log) -> Log;
}

/// Each trial's reads are reported under another candidate: the trials of
/// the log reversed.
pub struct TrialsReversed;

impl Fault for TrialsReversed {
    fn misreport(log: &Log) -> Log {
        Log(log.0.iter().rev().cloned().collect())
    }
}

/// The probe, its log misreported by `F`, registered in the probe's place.
pub struct FaultyProbe<F>(PhantomData<fn() -> F>);

impl<F: Fault> Kind for FaultyProbe<F> {
    type Out = Log;
    const ID: KindId = Probe::ID;
    const VERSION: u32 = Probe::VERSION;

    async fn run(cx: &Cx) -> Produced<Log> {
        match <Probe as Kind>::run(cx).await {
            Produced::Deterministic(Outcome::Value(log)) => {
                Produced::Deterministic(Outcome::of(F::misreport(&log)))
            }
            honest => honest,
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The design the faulty probes are compared on: n tried at 1 and 3, read
/// through over_input, which did not depend, and over_n, which did.
pub fn faulty_design() -> Inputs {
    let candidates = [1, 3].map(|n| candidate(Part::Int(n), true, 5));
    on_trial(&candidates, &[read(&["over_input"]), read(&["over_n"])])
}
