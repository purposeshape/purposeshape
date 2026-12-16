//! A route: a fixed short script of host calls on one core, each ask a
//! request of `evaluate`, then `Core::run`, then `take_events`; and what
//! the host was told, on which snapshot of the design, and how many bodies
//! of the opener each ask ran. Playing a route checks the line "Always":
//! no disagreement of the debug mode, and every answer told final.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::{
    Answer, Budget, Core, Demand, Erased, Event, Input, InputKey, Kind, KindId, Outcome, Path,
    Request, RequestId,
};

use crate::probe::{Probe, Sight};
use crate::sequences::design::{Inputs, ModelPath, Val, int, named, to_core};
use crate::sequences::edited_trials::sight;
use crate::toy::{self, Work};

use super::template::{IntInput, shown};

/// One call a host makes.
#[derive(Debug, Clone, PartialEq)]
pub enum HostCall {
    /// A request for `paths` on the host's snapshot, run to rest, its
    /// events taken; left live.
    Ask(Vec<ModelPath>),
    /// The request of the call numbered `of` ended.
    End { of: usize },
    /// The host's snapshot replaced by its edit, the int input `input`
    /// holding `by` more; the snapshot it was edited from is no longer held.
    Edit { input: String, by: i64 },
}

impl HostCall {
    pub fn in_words(&self) -> String {
        match self {
            HostCall::Ask(paths) => {
                let paths: Vec<_> = paths.iter().map(shown).collect();
                format!(
                    "a request for {} on the host's snapshot: evaluate, run, take the events",
                    paths.join(", ")
                )
            }
            HostCall::End { of } => format!("end the request of call {of}"),
            HostCall::Edit { input, by } => format!(
                "edit the host's snapshot, the input \"{input}\" {by:+}, and let go of the \
                 snapshot edited"
            ),
        }
    }
}

/// `route`, played as `script`, in words: its name, then each host call
/// numbered from one.
pub fn route_in_words(route: Route, script: &[HostCall]) -> String {
    let calls = script.iter().enumerate();
    let calls = calls.map(|(at, call)| format!("\n  {}. {}", at + 1, call.in_words()));
    format!(
        "the route, {}:{}",
        route.in_words(),
        calls.collect::<String>()
    )
}

/// What a route across an edit does with each request before the next
/// edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Requests {
    /// Left live, so that the edited snapshot inherits.
    Live,
    /// Ended, so that only the store is left.
    Ended,
}

/// The edit a route across an edit makes, and undoes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct EditOf {
    pub input: IntInput,
    pub by: i64,
    pub requests: Requests,
}

/// Which script a host plays. Q is every read path of the family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Route {
    /// The opener asked on a core that has answered nothing; then, in a
    /// solve family, Q in a request of its own.
    Cold,
    /// Q; then the opener.
    AfterTheRest,
    /// The opener; then Q.
    BeforeTheRest,
    /// One request for the opener and Q.
    Together,
    /// The opener on the snapshot S; the edit, and the opener on it; the
    /// edit undone, and the opener again.
    AcrossAnEdit(EditOf),
}

/// What a route's script names, for one case.
pub struct Asks<'a> {
    pub opener: &'a ModelPath,
    /// Q: every read path of the family.
    pub q: &'a [ModelPath],
    /// Whether the cold route asks Q after the opener.
    pub cold_asks_q: bool,
    /// The name of the input an `IntInput` is, in the case's design.
    pub input: &'a dyn Fn(IntInput) -> String,
}

impl Requests {
    pub const EVERY: [Requests; 2] = [Requests::Live, Requests::Ended];
}

impl Route {
    /// The routes across an edit of each of `inputs`, by each of `by`,
    /// with requests each way of `requests`.
    pub fn across_edits(inputs: &[IntInput], by: &[i64], requests: &[Requests]) -> Vec<Route> {
        let edits = inputs.iter().flat_map(|input| {
            by.iter().flat_map(move |by| {
                requests.iter().map(move |requests| EditOf {
                    input: *input,
                    by: *by,
                    requests: *requests,
                })
            })
        });
        edits.map(Route::AcrossAnEdit).collect()
    }

    /// The host calls of this route.
    pub fn script(self, asks: &Asks) -> Vec<HostCall> {
        let opener = || HostCall::Ask(vec![asks.opener.clone()]);
        let q = || HostCall::Ask(asks.q.to_vec());
        match self {
            Route::Cold if asks.cold_asks_q => vec![opener(), q()],
            Route::Cold => vec![opener()],
            Route::AfterTheRest => vec![q(), opener()],
            Route::BeforeTheRest => vec![opener(), q()],
            Route::Together => {
                let both = [asks.opener.clone()].into_iter().chain(asks.q.to_vec());
                vec![HostCall::Ask(both.collect())]
            }
            Route::AcrossAnEdit(edit) => across(edit, &(asks.input)(edit.input), opener),
        }
    }

    pub fn in_words(self) -> String {
        match self {
            Route::Cold => "cold".to_owned(),
            Route::AfterTheRest => "after the rest".to_owned(),
            Route::BeforeTheRest => "before the rest".to_owned(),
            Route::Together => "together".to_owned(),
            Route::AcrossAnEdit(edit) => {
                let requests = match edit.requests {
                    Requests::Live => "each request left live",
                    Requests::Ended => "each request ended before the next edit",
                };
                format!("across an edit, {requests}")
            }
        }
    }
}

/// The script across `edit` of the input `input`, the opener asked by
/// `opener()`.
fn across(edit: EditOf, input: &str, opener: impl Fn() -> HostCall) -> Vec<HostCall> {
    let edited = |by: i64| HostCall::Edit {
        input: input.to_owned(),
        by,
    };
    let mut calls = Vec::new();
    for then in [Some(edited(edit.by)), Some(edited(-edit.by)), None] {
        calls.push(opener());
        let asked = calls.len();
        if let (Requests::Ended, Some(_)) = (edit.requests, &then) {
            calls.push(HostCall::End { of: asked });
        }
        calls.extend(then);
    }
    calls
}

/// Which snapshot of a case's design S a host call is on: S with each
/// named int input of the map holding its value.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct OnSnapshot(BTreeMap<String, i64>);

impl OnSnapshot {
    /// Whether it is S itself.
    pub fn is_the_snapshot_itself(&self) -> bool {
        self.0.is_empty()
    }

    /// The inputs of this snapshot of `design`.
    pub fn of(&self, design: &Inputs) -> Inputs {
        let mut inputs = design.clone();
        for (input, value) in &self.0 {
            inputs.insert(named(input), int(*value));
        }
        inputs
    }

    /// The edit of this snapshot of `design` that gives `input` `by` more:
    /// the snapshot edited, and the value `input` holds on it.
    fn edited(&self, design: &Inputs, input: &str, by: i64) -> (OnSnapshot, i64) {
        let in_s = match design.get(&named(input)) {
            Some(Val::Int(value)) => *value,
            other => panic!("a route edits only an int input, and \"{input}\" holds {other:?}"),
        };
        let holds = self.0.get(input).copied().unwrap_or(in_s) + by;
        let mut edited = self.0.clone();
        match holds == in_s {
            true => edited.remove(input),
            false => edited.insert(input.to_owned(), holds),
        };
        (OnSnapshot(edited), holds)
    }

    pub fn in_words(&self) -> String {
        if self.is_the_snapshot_itself() {
            return "the snapshot S".to_owned();
        }
        let held: Vec<_> = self
            .0
            .iter()
            .map(|(input, value)| format!("\"{input}\" holding {value}"))
            .collect();
        format!("S edited, {}", held.join(", "))
    }
}

/// What one ask of a route was told.
pub struct AskTold {
    /// Its number among the route's host calls, from one.
    pub call: usize,
    pub on: OnSnapshot,
    /// A final outcome at each path it asked for.
    pub heard: Vec<(ModelPath, Outcome<Erased>)>,
    /// How many bodies of the opener's kind it ran.
    pub opener_runs: u64,
    /// Whether an earlier ask on its snapshot was still live when it was
    /// made, so that the snapshot's answers were already there.
    pub after_a_live_ask_on_it: bool,
}

impl AskTold {
    /// What it was told at `path`, if it asked for it.
    pub fn at(&self, path: &ModelPath) -> Option<&Outcome<Erased>> {
        let mut heard = self.heard.iter().filter(|(at, _)| at == path);
        heard.next().map(|(_, outcome)| outcome)
    }
}

/// What the host was told over a script, and how many bodies the core
/// started for it.
pub struct Told {
    pub asks: Vec<AskTold>,
    pub body_runs: u64,
}

/// The host's answers at Q, with no view, on one snapshot, each as a read
/// of an i64 sees it.
pub type RealDesign = BTreeMap<ModelPath, Sight>;

impl Told {
    /// Each ask that was told at `path`, with what it was told there.
    pub fn of<'a>(
        &'a self,
        path: &'a ModelPath,
    ) -> impl Iterator<Item = (&'a AskTold, &'a Outcome<Erased>)> {
        let at = self.asks.iter().map(move |ask| (ask, ask.at(path)));
        at.filter_map(|(ask, outcome)| Some((ask, outcome?)))
    }

    /// What the first ask on `on` told at each of `q`, none where no ask on
    /// it asked for all of them.
    pub fn real_design(&self, on: &OnSnapshot, q: &[ModelPath]) -> Option<RealDesign> {
        let on_it: Vec<_> = self.asks.iter().filter(|ask| ask.on == *on).collect();
        let first_at = |path: &ModelPath| on_it.iter().find_map(|ask| ask.at(path));
        let at_each = q.iter().map(|path| {
            let outcome = first_at(path)?;
            Some((path.clone(), sight(Answer::Final(outcome.clone()))))
        });
        at_each.collect()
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
    let ids: Vec<KindId> = toy::TOY_KINDS.iter().map(|(id, _)| *id).collect();
    let ids = [ids, vec![Probe::ID]].concat();
    Work::of(core, &ids).runs()
}

/// A host playing a script on one core.
struct Host<'a> {
    core: Core,
    design: &'a Inputs,
    opener: KindId,
    snapshot: reify_eval_core::Snapshot,
    on: OnSnapshot,
    live: BTreeMap<usize, (Request, OnSnapshot)>,
    asks: Vec<AskTold>,
}

impl Host<'_> {
    fn call(&mut self, call: usize, host_call: &HostCall) -> Result<(), Broken> {
        match host_call {
            HostCall::Ask(paths) => self.ask(call, paths),
            HostCall::End { of } => {
                let (request, _) = self.live.remove(of).expect("a route ends a live request");
                self.core.end(request);
                always(call, None, self.core.take_events()).map(|_| ())
            }
            HostCall::Edit { input, by } => {
                let (on, holds) = self.on.edited(self.design, input, *by);
                let edit = (named(input).to_core(), Some(int(holds).to_core()));
                self.snapshot = self.snapshot.edit([edit]);
                self.on = on;
                Ok(())
            }
        }
    }

    fn ask(&mut self, call: usize, paths: &[ModelPath]) -> Result<(), Broken> {
        let after_a_live_ask_on_it = self.live.values().any(|(_, on)| *on == self.on);
        let before = Work::of(&self.core, &[self.opener]);
        let demand = Demand::of(paths.iter().map(ModelPath::to_core));
        let request = self
            .core
            .evaluate(&self.snapshot, demand, Budget::unlimited());
        self.core.run();
        let events = self.core.take_events();
        let opener_runs = Work::of(&self.core, &[self.opener])
            .since(&before)
            .runs_of(self.opener);
        let heard = told(call, request.id(), paths, events)?;
        self.asks.push(AskTold {
            call,
            on: self.on.clone(),
            heard,
            opener_runs,
            after_a_live_ask_on_it,
        });
        self.live.insert(call, (request, self.on.clone()));
        Ok(())
    }
}

/// The snapshot a route starts on: a design in the test's model, and the
/// core's inputs for it, which may hold what the model cannot, as a kind
/// of the check's own and what it reads.
pub struct Start<'a> {
    pub design: &'a Inputs,
    pub inputs: Vec<(InputKey, Input)>,
}

impl<'a> Start<'a> {
    /// The snapshot of `design`, all of it in the model.
    pub fn of(design: &'a Inputs) -> Self {
        Start {
            design,
            inputs: to_core(design),
        }
    }
}

/// Plays `script` on `core`, starting on the snapshot `start`, the opener's
/// kind being `opener`: what the host was told, or how the line "Always"
/// was broken.
pub fn play(
    script: &[HostCall],
    mut core: Core,
    start: Start,
    opener: KindId,
) -> Result<Told, Broken> {
    let snapshot = core.snapshot(start.inputs);
    let mut host = Host {
        core,
        design: start.design,
        opener,
        snapshot,
        on: OnSnapshot::default(),
        live: BTreeMap::new(),
        asks: Vec::new(),
    };
    for (call, host_call) in (1..).zip(script) {
        host.call(call, host_call)?;
    }
    Ok(Told {
        body_runs: body_runs(&host.core),
        asks: host.asks,
    })
}

/// The events of call `call`, checked against the line "Always": the
/// answers told to `request` among them, if a request is given.
fn always(
    call: usize,
    request: Option<RequestId>,
    events: Vec<Event>,
) -> Result<Vec<(Path, Answer<Erased>)>, Broken> {
    let mut answers = Vec::new();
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
            } if Some(to) == request => answers.push((path, answer)),
            _ => {}
        }
    }
    Ok(answers)
}

/// What the request `request` of call `call`, for `paths`, was told among
/// `events`: a final outcome at each path, or how "Always" was broken.
fn told(
    call: usize,
    request: RequestId,
    paths: &[ModelPath],
    events: Vec<Event>,
) -> Result<Vec<(ModelPath, Outcome<Erased>)>, Broken> {
    let answers = always(call, Some(request), events)?;
    let heard: Vec<_> = answers
        .into_iter()
        .map(|(path, answer)| final_at(call, paths, &path, answer))
        .collect::<Result<_, _>>()?;
    for path in paths {
        if !heard.iter().any(|(heard, _)| heard == path) {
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
) -> Result<(ModelPath, Outcome<Erased>), Broken> {
    let asked = paths.iter().find(|asked| asked.to_core() == *path);
    let asked = asked.expect("a request is told only at the paths it asked for");
    match answer {
        Answer::Final(outcome) => Ok((asked.clone(), outcome)),
        Answer::Pending { failure, .. } => Err(Broken::Pending {
            call,
            path: shown(asked),
            failure: format!("{failure:?}"),
        }),
        Answer::Intermediate(outcome) => {
            panic!("no kind of a trial-truth family emits a partial: {outcome:?}")
        }
    }
}

mod tests {
    use super::{Asks, EditOf, HostCall, Requests, Route};
    use crate::sequences::design::ModelPath;
    use crate::sequences::under_r::at;
    use crate::trial_truth::template::IntInput;

    fn script(route: Route) -> Vec<HostCall> {
        let opener = at(&["p"]);
        let q = [at(&["x"])];
        let asks = Asks {
            opener: &opener,
            q: &q,
            cold_asks_q: false,
            input: &|_| "i0".to_owned(),
        };
        route.script(&asks)
    }

    #[test]
    fn a_route_across_an_edit_asks_the_opener_on_s_on_the_edit_and_on_s_again() {
        let ask = || HostCall::Ask(vec![at(&["p"])]);
        let edit = |by| HostCall::Edit {
            input: "i0".to_owned(),
            by,
        };
        let across = |requests| {
            Route::AcrossAnEdit(EditOf {
                input: IntInput::I,
                by: 1,
                requests,
            })
        };
        assert_eq!(
            script(across(Requests::Live)),
            [ask(), edit(1), ask(), edit(-1), ask()]
        );
        assert_eq!(
            script(across(Requests::Ended)),
            [
                ask(),
                HostCall::End { of: 1 },
                edit(1),
                ask(),
                HostCall::End { of: 4 },
                edit(-1),
                ask()
            ]
        );
    }

    #[test]
    fn the_routes_around_q_ask_it_after_before_and_with_the_opener() {
        let (p, x) = (at(&["p"]), at(&["x"]));
        let ask = |paths: &[&ModelPath]| {
            HostCall::Ask(paths.iter().map(|path| (*path).clone()).collect())
        };
        assert_eq!(script(Route::Cold), [ask(&[&p])]);
        assert_eq!(script(Route::AfterTheRest), [ask(&[&x]), ask(&[&p])]);
        assert_eq!(script(Route::BeforeTheRest), [ask(&[&p]), ask(&[&x])]);
        assert_eq!(script(Route::Together), [ask(&[&p, &x])]);
    }
}
