//! A route: a fixed short script of host calls on one core, each ask a
//! request of `evaluate`, then `Core::run`, then `take_events`; and what
//! the host was told. Playing a route checks the line "Always": no
//! disagreement of the debug mode, and every answer told final.

use std::fmt;

use reify_eval_core::{
    Answer, Budget, Core, Demand, Erased, Event, Input, InputKey, Kind, Outcome, Path,
};

use crate::probe::Probe;
use crate::sequences::design::ModelPath;
use crate::toy;

use super::template::shown;

/// One call a host makes.
#[derive(Debug, Clone, PartialEq)]
pub enum HostCall {
    /// A request for `paths` on the snapshot, run to rest, its events
    /// taken; left live.
    Ask(Vec<ModelPath>),
}

impl HostCall {
    pub fn in_words(&self) -> String {
        match self {
            HostCall::Ask(paths) => {
                let paths: Vec<_> = paths.iter().map(shown).collect();
                format!(
                    "a request for {} on the snapshot: evaluate, run, take the events",
                    paths.join(", ")
                )
            }
        }
    }
}

/// Which script a host plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Route {
    /// The opener asked on a core that has answered nothing; then, in a
    /// request of their own, the paths asked after the opener, if any.
    Cold,
}

impl Route {
    /// The host calls of this route over a design whose opener is at
    /// `opener`, where the host asks `afterwards` after the opener.
    pub fn script(self, opener: &ModelPath, afterwards: &[ModelPath]) -> Vec<HostCall> {
        match self {
            Route::Cold => [vec![opener.clone()], afterwards.to_vec()]
                .into_iter()
                .filter(|paths| !paths.is_empty())
                .map(HostCall::Ask)
                .collect(),
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Route::Cold => "cold",
        }
    }
}

/// A final outcome told at one path.
pub struct Heard {
    pub path: ModelPath,
    pub outcome: Outcome<Erased>,
}

/// What the host was told over a script, and how many bodies the core
/// started for it.
pub struct Told {
    pub heard: Vec<Heard>,
    pub body_runs: u64,
}

impl Told {
    /// What the first call that asked for `path` was told there.
    pub fn first(&self, path: &ModelPath) -> Option<&Outcome<Erased>> {
        let mut at = self.heard.iter().filter(|heard| heard.path == *path);
        at.next().map(|heard| &heard.outcome)
    }
}

/// How the line "Always" was broken, at the call numbered `call` from
/// one.
#[derive(Debug, Clone, PartialEq)]
pub enum Broken {
    Disagreed {
        call: usize,
        path: String,
        rederived: String,
    },
    Pending {
        call: usize,
        path: String,
        failure: String,
    },
    Ended {
        call: usize,
        error: String,
    },
    NothingTold {
        call: usize,
        path: String,
    },
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Broken::Disagreed {
                call,
                path,
                rederived,
            } => write!(
                f,
                "at host call {call}, the debug mode re-derived {path} as {rederived}"
            ),
            Broken::Pending {
                call,
                path,
                failure,
            } => write!(
                f,
                "at host call {call}, {path} was told a pending answer: {failure}"
            ),
            Broken::Ended { call, error } => {
                write!(f, "at host call {call}, the request was ended: {error}")
            }
            Broken::NothingTold { call, path } => write!(
                f,
                "at host call {call}, the request ran to rest and was told nothing at {path}"
            ),
        }
    }
}

/// How many bodies of the toy kinds and of the probe `core` has started.
fn body_runs(core: &Core) -> u64 {
    let counters = core.counters();
    let ids = toy::TOY_KINDS.iter().map(|(id, _)| *id).chain([Probe::ID]);
    ids.map(|id| counters.body_runs(id)).sum()
}

/// Plays `script` on `core`, on one snapshot of `inputs`: what the host
/// was told, or how the line "Always" was broken.
pub fn play(
    script: &[HostCall],
    mut core: Core,
    inputs: Vec<(InputKey, Input)>,
) -> Result<Told, Broken> {
    let snapshot = core.snapshot(inputs);
    let mut heard = Vec::new();
    let mut requests = Vec::new();
    for (call, host_call) in (1..).zip(script) {
        let HostCall::Ask(paths) = host_call;
        let demand = Demand::of(paths.iter().map(ModelPath::to_core));
        let request = core.evaluate(&snapshot, demand, Budget::unlimited());
        core.run();
        let events = core.take_events();
        heard.extend(told(call, request.id(), paths, events)?);
        requests.push(request);
    }
    Ok(Told {
        heard,
        body_runs: body_runs(&core),
    })
}

/// What the request `request` of call `call`, for `paths`, was told among
/// `events`: a final outcome at each path, or how "Always" was broken.
fn told(
    call: usize,
    request: reify_eval_core::RequestId,
    paths: &[ModelPath],
    events: Vec<Event>,
) -> Result<Vec<Heard>, Broken> {
    let mut heard = Vec::new();
    for event in events {
        match event {
            Event::Disagreed {
                path, rederived, ..
            } => {
                return Err(Broken::Disagreed {
                    call,
                    path: format!("{path:?}"),
                    rederived: format!("{rederived:?}"),
                });
            }
            Event::Ended { error, .. } => {
                return Err(Broken::Ended {
                    call,
                    error: format!("{error:?}"),
                });
            }
            Event::Answered {
                request: to,
                path,
                answer,
                ..
            } if to == request => heard.push(final_at(call, paths, &path, answer)?),
            _ => {}
        }
    }
    for path in paths {
        if !heard.iter().any(|heard| heard.path == *path) {
            return Err(Broken::NothingTold {
                call,
                path: shown(path),
            });
        }
    }
    Ok(heard)
}

/// `answer`, told at `path`, one of `paths`, as heard; how "Always" was
/// broken where it is pending.
fn final_at(
    call: usize,
    paths: &[ModelPath],
    path: &Path,
    answer: Answer<Erased>,
) -> Result<Heard, Broken> {
    let asked = paths.iter().find(|asked| asked.to_core() == *path);
    let asked = asked.expect("a request is told only at the paths it asked for");
    match answer {
        Answer::Final(outcome) => Ok(Heard {
            path: asked.clone(),
            outcome,
        }),
        Answer::Pending(failure) => Err(Broken::Pending {
            call,
            path: shown(asked),
            failure: format!("{failure:?}"),
        }),
    }
}
