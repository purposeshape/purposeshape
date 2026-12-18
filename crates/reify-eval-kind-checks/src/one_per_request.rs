//! A core asked one path per request: the fresh evaluation the order check
//! and check 2 ask (PRD docs/prds/evaluation-core.md 5.5 items 2 and 4),
//! and each place of the two-places test.

use std::collections::BTreeMap;

use reify_eval_core::{
    Answer, Budget, Core, Counters, Demand, Erased, Event, Input, InputKey, Path, RequestError,
    RequestId, Snapshot,
};

/// A path of the snapshot made from input list `snapshot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    pub snapshot: usize,
    pub path: Path,
}

impl At {
    pub fn new(snapshot: usize, path: Path) -> Self {
        Self { snapshot, path }
    }
}

/// A core, and the input lists of the snapshots it is asked on; each
/// snapshot is made the first time a path of it is asked.
pub struct OnePerRequest {
    core: Core,
    inputs: Vec<Vec<(InputKey, Input)>>,
    made: BTreeMap<usize, Snapshot>,
}

impl OnePerRequest {
    pub fn new(core: Core, snapshots: impl IntoIterator<Item = Vec<(InputKey, Input)>>) -> Self {
        Self {
            core,
            inputs: snapshots.into_iter().collect(),
            made: BTreeMap::new(),
        }
    }

    /// The final or pending answer at `at` to a request for it alone, run
    /// until no section is and then ended; failing that, the error the core
    /// ended the request with, if it did.
    pub fn ask(&mut self, at: &At) -> Result<Answer<Erased>, Option<RequestError>> {
        let Self { core, inputs, made } = self;
        let snapshot = made
            .entry(at.snapshot)
            .or_insert_with(|| core.snapshot(inputs[at.snapshot].clone()));
        let request = core.evaluate(snapshot, Demand::of([at.path.clone()]), Budget::unlimited());
        core.run();
        let told = told(core.take_events(), request.id(), &at.path);
        core.end(request);
        told
    }

    /// The core's counters, for its body runs.
    pub fn counters(&self) -> &Counters {
        self.core.counters()
    }

    /// The core, drained.
    pub fn finish(mut self) -> Core {
        self.core.drain();
        self.core
    }
}

/// The final or pending answer `request` was told at `at` among `events`,
/// an intermediate one left out (contract 9); failing that, the error the
/// core ended it with, if it did.
fn told(
    events: Vec<Event>,
    request: RequestId,
    at: &Path,
) -> Result<Answer<Erased>, Option<RequestError>> {
    let mut ended = None;
    for event in events {
        match event {
            Event::Answered {
                answer: Answer::Intermediate(_),
                ..
            } => {}
            Event::Answered {
                request: to,
                path,
                answer,
                ..
            } if to == request && path == *at => return Ok(answer),
            Event::Ended {
                request: to, error, ..
            } if to == request => ended = Some(error),
            _ => {}
        }
    }
    Err(ended)
}
