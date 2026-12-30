//! Following an undetermined verdict's cause through the instances below a
//! solve's owner, cell by cell, to where its gap starts (PRD
//! solve-on-the-core 5.3, specification 1 "Cause"; leaf γ₂ #11837). It is
//! a pure state machine, as a unit's rounds are (`adapter/rounds.rs`):
//! [`Following::next`] gives the reads still missing, or the end, and
//! [`Following::answer`] takes their answers in the order asked. The walk
//! under a trial drives it through the trial, and [`crate::Host::gap`] by
//! plain reads of the final answer, so both follow by one rule. One driver
//! ([`drive`]) answers its reads for every place it is followed from, each
//! through its own [`FollowerSeam`]: the walk's trial, plain reads before
//! the first trial (`before_trial`), and the host's final answer.
//!
//! A cause's refs are relative to the bindings of the node that read them
//! (`crate::cause`), and the core resolves no other node's bindings, so the
//! follower places each binding below the owner from what the instance
//! layer declares (`crate::declarations`). An objective term's cell is
//! followed from its own cause as a cell is (`Following::of_cell`; leaf ζ
//! #11842). A constraint's `instance` is its own instance, and so is a
//! cell's, except a parameter given a call-form argument, whose unit's
//! names are read at the writer, as its instance's problem lists. An
//! instance's `writer` is its declarer (a collection's
//! element's, the collection's); the owner's is outside it; a made or an
//! opened instance has none. A forall block's constraint's `element` is its
//! element of the collection the block ranges over, which the problem
//! records. A node's `place` is the node itself. A node's `declarer` is the
//! node one step up, where a guarded node reports the guard cells it stands
//! under and a `constrained` node those of the constraints it counts. No
//! other binding is placed.
//!
//! The rules. A parameter with no value, a literal `undef`, an operation
//! with no value, an unknown its solve or the trial assigned nothing, and a
//! made instance's parameter whose argument had no value start the gap at
//! the node itself. A read of undefined things follows each: an undefined
//! cell by its own cause; a read of nothing there starts at the first of
//! its steps that is not there; a read of undetermined presence, one that
//! failed, and one that gave a value start at the place read. A verdict
//! that read a parameter back out of a value its cell made follows each
//! value it is about that was made with arguments that had no value into
//! the instances that cell made, to each such parameter. A binding that
//! cannot be placed is a start, unresolved, at the node that read it,
//! never dropped and never a first hop; a name of the owner's writer is a
//! start outside the owner. A start at a node no typed step names, a
//! structural query's list or a `constrained` node, is named by the instance
//! or collection that holds it. Each place is followed once, so it ends;
//! and an undetermined verdict never ends without a start: where nothing
//! else is found, the gap starts at the verdict.
//!
//! A failure is followed here too ([`FailureFollowing`], leaf η #11843):
//! while what failed is the core's blocked-by at a ref, the ref is placed by
//! the same binding placement and the node there read, to where the
//! failure starts. The walk under a trial and [`crate::Host::blocked_by`]
//! both drive it, so they name one start. A node that reads an unknown
//! whose solve is blocked starts at the unknown, unless the solve names it
//! among the constraints that blocked it: then it starts where the solve's
//! failure starts (esc-11843-1).

use std::collections::{HashMap, HashSet, VecDeque};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use reify_core::PathName;
use reify_eval_core::{Failure, Ref, Step};
use reify_ir::Value;

use crate::cause::{Cause, Undefined};
use crate::cell_result::CellResult;
use crate::constraint_name::{Located, PlaceName};
use crate::core_seam::Read;
use crate::declarations::{self, CollectionAt, MadeList};
use crate::problem::{ChildInstances, ConstraintShape, HandedRead, Problem};
use crate::solve_failure::{SolveFailure, SolvesOwn};
use crate::step_map;
use crate::verdict::{Verdict, VerdictState};

/// A read the follower asks for: of what, at the node below the owner
/// [`Wanted::node`] gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
    at: Vec<Step>,
    read: ReadAs,
}

/// What a [`Wanted`] read reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadAs {
    /// A cell's result.
    Cell,
    /// An instance's problem.
    Problem,
    /// The list of what a node made.
    MadeList,
}

impl Wanted {
    /// The steps below the owner of the node to read.
    pub(crate) fn node(&self) -> Vec<Step> {
        match self.read {
            ReadAs::Cell => self.at.clone(),
            ReadAs::Problem => joined(&self.at, [&step_map::problem()]),
            ReadAs::MadeList => joined(&self.at, [&step_map::made_list()]),
        }
    }
}

/// What a [`Wanted`] read gave.
#[derive(Debug, Clone)]
pub(crate) enum Got {
    Cell(Arc<CellResult>),
    Problem(Arc<Problem>),
    MadeList(Arc<MadeList>),
    Absent,
    PresenceUndetermined,
    /// It failed, or gave a value of another type.
    Failed,
}

impl Got {
    /// What `read` gave, a value as `value` makes it one.
    pub(crate) fn of<T>(read: Read<T>, value: impl FnOnce(Arc<T>) -> Got) -> Got {
        match read {
            Read::Value(read) => value(read),
            Read::Absent => Got::Absent,
            Read::PresenceUndetermined(_) => Got::PresenceUndetermined,
            Read::Failed => Got::Failed,
        }
    }
}

/// What the follower asks next, or how it ends.
pub(crate) enum Next {
    Read(Vec<Wanted>),
    End(Followed),
}

/// Where a verdict's cause went: its first hop, what the verdict itself
/// read that was undefined, and where its gap starts, each once, in the
/// order found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Followed {
    pub(crate) first_hop: Vec<PlaceName>,
    pub(crate) starts: Vec<PlaceName>,
}

/// A seam the follower's reads are made through: one for each place
/// [`drive`] is driven from.
pub(crate) trait FollowerSeam {
    /// What the nodes `at`, each as steps below the owner, give, read as
    /// `T`, in `at`'s order.
    fn read_each<T: reify_eval_core::Value>(
        &mut self,
        at: &[Vec<Step>],
    ) -> impl Future<Output = Vec<Read<T>>> + Send;
}

/// Where `following`'s cause goes, its reads made through `seam`. The reads
/// a step asks of one kind are asked as one batch, and each answer goes back
/// in the order asked.
pub(crate) async fn drive(mut following: Following, seam: &mut impl FollowerSeam) -> Followed {
    loop {
        match following.next() {
            Next::Read(wanted) => {
                let got = read_wanted(&wanted, seam).await;
                following.answer(got);
            }
            Next::End(followed) => return followed,
        }
    }
}

/// The answer of `future`, which never waits: a seam that reads final
/// answers reads them at once, so the host follows with [`drive`] too.
///
/// # Panics
///
/// Where `future` waits.
pub(crate) fn at_once<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("a follower whose seam reads final answers never waits"),
    }
}

/// What each of `wanted` gives through `seam`, in `wanted`'s order: the
/// reads of each kind, in the order first asked, as one batch.
async fn read_wanted(wanted: &[Wanted], seam: &mut impl FollowerSeam) -> Vec<Got> {
    let mut batches: Vec<(ReadAs, Vec<usize>)> = Vec::new();
    for (index, wanted) in wanted.iter().enumerate() {
        match batches.iter_mut().find(|(read, _)| *read == wanted.read) {
            Some((_, indices)) => indices.push(index),
            None => batches.push((wanted.read, vec![index])),
        }
    }
    let mut got: Vec<Option<Got>> = vec![None; wanted.len()];
    for (read, indices) in batches {
        let at: Vec<Vec<Step>> = indices.iter().map(|&index| wanted[index].node()).collect();
        let batch = read_batch(read, &at, seam).await;
        assert_eq!(batch.len(), indices.len(), "one answer per read asked");
        for (index, answer) in indices.into_iter().zip(batch) {
            got[index] = Some(answer);
        }
    }
    got.into_iter()
        .map(|answer| answer.expect("every read asked is in one batch"))
        .collect()
}

/// What the nodes `at` give through `seam`, each read as `read` reads.
async fn read_batch(read: ReadAs, at: &[Vec<Step>], seam: &mut impl FollowerSeam) -> Vec<Got> {
    fn gave<T>(reads: Vec<Read<T>>, value: fn(Arc<T>) -> Got) -> Vec<Got> {
        reads.into_iter().map(|read| Got::of(read, value)).collect()
    }
    match read {
        ReadAs::Cell => gave(seam.read_each::<CellResult>(at).await, Got::Cell),
        ReadAs::Problem => gave(seam.read_each::<Problem>(at).await, Got::Problem),
        ReadAs::MadeList => gave(seam.read_each::<MadeList>(at).await, Got::MadeList),
    }
}

/// The following of one undetermined verdict, or of one undefined cell.
pub(crate) struct Following {
    /// The verdict or cell followed: where the gap starts where nothing
    /// else is found.
    verdict: Vec<Step>,
    ready: VecDeque<Task>,
    asked: Vec<(Wanted, Waiting)>,
    /// Each instance's problem read so far; none where the read gave none.
    problems: HashMap<Vec<Step>, Option<Arc<Problem>>>,
    followed: HashSet<Vec<Step>>,
    first_hop: Vec<PlaceName>,
    starts: Vec<PlaceName>,
}

/// What a node followed is: a verdict, a cell, or a parameter of an
/// instance a node made, which was made with its argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Node {
    Verdict,
    Cell,
    MadeParameter,
}

/// Why a place is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    /// A cause read it undefined: whatever it gives, the gap goes there.
    Cause,
    /// A verdict that read a parameter back out of a made value is about
    /// it: only a made value, or an undefined parameter, is followed.
    About,
}

enum Task {
    /// Why the node at `at` is undefined; `about` is a verdict's.
    Explain {
        at: Vec<Step>,
        node: Node,
        undefined: Undefined,
        about: Vec<Ref>,
    },
    /// Each of `refs`, read by the node at `at`, placed and read.
    Resolve {
        at: Vec<Step>,
        node: Node,
        refs: Vec<Ref>,
        via: Via,
    },
    /// The place at `at`, the first `base` steps of which are there, read;
    /// a first hop where `hop` once it is found to be one.
    Visit {
        at: Vec<Step>,
        node: Node,
        base: usize,
        via: Via,
        hop: bool,
    },
}

/// What an asked read is for.
enum Waiting {
    /// The problem of `instance`, then `then`.
    Problem { instance: Vec<Step>, then: Task },
    /// The place a `Visit` reads.
    Visited {
        at: Vec<Step>,
        node: Node,
        base: usize,
        via: Via,
        hop: bool,
    },
    /// The first `len` steps of `at`, a read of nothing there.
    Prefix { at: Vec<Step>, len: usize },
    /// What the cell at `at` made, whose value's `fields` had no value.
    Made {
        at: Vec<Step>,
        fields: Vec<PathName>,
    },
}

/// Where a binding is.
enum Base {
    Below(Vec<Step>),
    Outside,
    Unplaced,
}

impl Following {
    /// The following of `verdict`, read at `at` below the owner; none where
    /// it is not undetermined.
    pub(crate) fn of(at: Vec<Step>, verdict: &Verdict) -> Option<Self> {
        let VerdictState::Undetermined(undefined) = &verdict.state else {
            return None;
        };
        Some(Self::from_node(
            at,
            Node::Verdict,
            undefined,
            verdict.about.clone(),
        ))
    }

    /// The following of the cell at `at` below the owner, read undefined
    /// for `undefined`: an objective term's cell (leaf ζ #11842), whose
    /// bindings place as a cell's do, followed as an undetermined
    /// verdict's cause is. What a cell reads is no first hop, so the gap
    /// has none; where nothing else is found, it starts at the cell.
    pub(crate) fn of_cell(at: Vec<Step>, undefined: &Undefined) -> Self {
        Self::from_node(at, Node::Cell, undefined, Vec::new())
    }

    /// The following of the node at `at`, of the kind `node`, undefined
    /// for `undefined`; `about` is a verdict's.
    fn from_node(at: Vec<Step>, node: Node, undefined: &Undefined, about: Vec<Ref>) -> Self {
        let mut following = Self {
            verdict: at.clone(),
            ready: VecDeque::new(),
            asked: Vec::new(),
            problems: HashMap::new(),
            followed: HashSet::from([at.clone()]),
            first_hop: Vec::new(),
            starts: Vec::new(),
        };
        following.ready.push_back(Task::Explain {
            at,
            node,
            undefined: undefined.clone(),
            about,
        });
        following
    }

    /// The following of the guard cell at `guard`, read undefined, of the
    /// verdict of undetermined presence at `verdict`: the cell's cause is
    /// followed as an undetermined verdict's is. A guard cell is no place a
    /// relation lists, so it is no first hop, and the gap has none. It is a
    /// start where it is itself the cause, a literal `undef` or an operation
    /// with no value; where nothing is found the gap starts at the verdict.
    pub(crate) fn of_guard(verdict: Vec<Step>, guard: Vec<Step>, undefined: &Undefined) -> Self {
        let mut following = Self {
            verdict: verdict.clone(),
            ready: VecDeque::new(),
            asked: Vec::new(),
            problems: HashMap::new(),
            followed: HashSet::from([verdict, guard.clone()]),
            first_hop: Vec::new(),
            starts: Vec::new(),
        };
        following.ready.push_back(Task::Explain {
            at: guard,
            node: Node::Cell,
            undefined: undefined.clone(),
            about: Vec::new(),
        });
        following
    }

    /// The reads still missing, or the end.
    pub(crate) fn next(&mut self) -> Next {
        while let Some(task) = self.ready.pop_front() {
            self.run(task);
        }
        if !self.asked.is_empty() {
            return Next::Read(
                self.asked
                    .iter()
                    .map(|(wanted, _)| wanted.clone())
                    .collect(),
            );
        }
        if self.starts.is_empty() {
            self.start(self.verdict.clone(), Located::Below, false);
        }
        Next::End(Followed {
            first_hop: std::mem::take(&mut self.first_hop),
            starts: std::mem::take(&mut self.starts),
        })
    }

    /// The answers to the reads `next` gave, in its order.
    ///
    /// # Panics
    ///
    /// If there are not exactly as many answers as reads.
    pub(crate) fn answer(&mut self, got: Vec<Got>) {
        let asked = std::mem::take(&mut self.asked);
        assert_eq!(asked.len(), got.len(), "one answer per read asked");
        for ((_, waiting), got) in asked.into_iter().zip(got) {
            self.resume(waiting, got);
        }
    }

    fn ask(&mut self, at: Vec<Step>, read: ReadAs, waiting: Waiting) {
        self.asked.push((Wanted { at, read }, waiting));
    }

    fn run(&mut self, task: Task) {
        match task {
            Task::Explain {
                at,
                node,
                undefined,
                about,
            } => self.explain(at, node, &undefined, about),
            Task::Resolve {
                at,
                node,
                refs,
                via,
            } => self.resolve(at, node, refs, via),
            Task::Visit {
                at,
                node,
                base,
                via,
                hop,
            } => {
                if self.followed.insert(at.clone()) {
                    let waiting = Waiting::Visited {
                        at: at.clone(),
                        node,
                        base,
                        via,
                        hop,
                    };
                    self.ask(at, ReadAs::Cell, waiting);
                }
            }
        }
    }

    fn resume(&mut self, waiting: Waiting, got: Got) {
        match waiting {
            Waiting::Problem { instance, then } => {
                let problem = match got {
                    Got::Problem(problem) => Some(problem),
                    _ => None,
                };
                self.problems.insert(instance, problem);
                self.ready.push_back(then);
            }
            Waiting::Visited {
                at,
                node,
                base,
                via,
                hop,
            } => self.visited(at, node, base, via, hop, got),
            Waiting::Prefix { at, len } => match got {
                Got::Absent => self.start(at[..len].to_vec(), Located::Below, false),
                _ => self.missing(at, len),
            },
            Waiting::Made { at, fields } => {
                let Got::MadeList(made) = got else { return };
                for step in &made.0 {
                    for field in &fields {
                        self.ready.push_back(Task::Visit {
                            at: joined(&at, [step, &step_map::member(field)]),
                            node: Node::MadeParameter,
                            base: at.len() + 1,
                            via: Via::About,
                            hop: false,
                        });
                    }
                }
            }
        }
    }

    /// Why the node at `at` is undefined: a root cause starts its gap
    /// there; a read follows what it read; a verdict that read a parameter
    /// back out of a made value follows what it is about.
    fn explain(&mut self, at: Vec<Step>, node: Node, undefined: &Undefined, about: Vec<Ref>) {
        let verdict = node == Node::Verdict;
        match undefined.cause() {
            Cause::Read(refs) => self.ready.push_back(Task::Resolve {
                at,
                node,
                refs: refs.clone(),
                via: Via::Cause,
            }),
            Cause::ArgumentHadNoValue if verdict => self.ready.push_back(Task::Resolve {
                at,
                node,
                refs: about,
                via: Via::About,
            }),
            Cause::NoValueGiven
            | Cause::LiteralUndef
            | Cause::OperationHadNoValue
            | Cause::ArgumentHadNoValue
            | Cause::Undecided(_)
            | Cause::NotAssignedInTrial => self.start(at, Located::Below, verdict),
        }
    }

    /// Each of `refs`, read by the node at `at`, placed below the owner
    /// and left to read, once the problem of the node's instance is read
    /// where placing a binding needs it.
    fn resolve(&mut self, at: Vec<Step>, node: Node, refs: Vec<Ref>, via: Via) {
        let instance = instance_of(&at, node);
        if needs_problem(&at, node) && !self.problems.contains_key(&instance) {
            let then = Task::Resolve {
                at,
                node,
                refs,
                via,
            };
            let waiting = Waiting::Problem {
                instance: instance.clone(),
                then,
            };
            self.ask(instance, ReadAs::Problem, waiting);
            return;
        }
        let problem = self.problems.get(&instance).cloned().flatten();
        let first = node == Node::Verdict;
        for read in refs {
            match base(
                &at,
                node,
                &instance,
                problem.as_deref(),
                read.binding_name(),
            ) {
                Base::Below(base) => {
                    let place = joined(&base, read.steps());
                    if first && via == Via::Cause {
                        self.hop(PlaceName::new(place.clone(), Located::Below));
                    }
                    self.ready.push_back(Task::Visit {
                        at: place,
                        node: Node::Cell,
                        base: base.len(),
                        via,
                        hop: first && via == Via::About,
                    });
                }
                Base::Outside if via == Via::Cause => {
                    self.start(read.steps().to_vec(), Located::Outside, first);
                }
                Base::Unplaced if via == Via::Cause => {
                    self.start(at.clone(), Located::Unresolved, false);
                }
                Base::Outside | Base::Unplaced => {}
            }
        }
    }

    /// What the read of the place at `at` gave, read `via` as it was.
    fn visited(&mut self, at: Vec<Step>, node: Node, base: usize, via: Via, hop: bool, got: Got) {
        match (got, via) {
            (Got::Cell(cell), _) if cell.undefined.is_some() => {
                let undefined = cell.undefined.clone().expect("checked above");
                self.ready.push_back(Task::Explain {
                    at,
                    node,
                    undefined,
                    about: Vec::new(),
                });
            }
            (Got::Cell(cell), Via::About) => {
                let fields = undefined_fields(&cell.value);
                if cell.made_with.is_none() || fields.is_empty() {
                    return;
                }
                if hop {
                    self.hop(PlaceName::new(at.clone(), Located::Below));
                }
                self.ask(at.clone(), ReadAs::MadeList, Waiting::Made { at, fields });
            }
            (_, Via::About) => {}
            (Got::Absent, Via::Cause) => self.missing(at, base),
            (_, Via::Cause) => self.start(at, Located::Below, false),
        }
    }

    /// A read of `at` found nothing there, and its first `there` steps are
    /// there: the gap starts at the first of its steps that is not.
    fn missing(&mut self, at: Vec<Step>, there: usize) {
        let len = there + 1;
        if len >= at.len() {
            self.start(at, Located::Below, false);
            return;
        }
        let prefix = at[..len].to_vec();
        self.ask(prefix, ReadAs::Cell, Waiting::Prefix { at, len });
    }

    /// The gap starts at `place`; a first hop too where `hop`.
    fn start(&mut self, steps: Vec<Step>, located: Located, hop: bool) {
        let place = PlaceName::new(steps, located);
        if hop {
            self.hop(place.clone());
        }
        if !self.starts.contains(&place) {
            self.starts.push(place);
        }
    }

    fn hop(&mut self, place: PlaceName) {
        if !self.first_hop.contains(&place) {
            self.first_hop.push(place);
        }
    }
}

/// A read the failure follower asks for ([`FailureFollowing`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FailureWanted {
    /// The problem of the instance at these steps below the owner, which
    /// placing a ref read by a node of it needs.
    Problem(Vec<Step>),
    /// The failure of the node at these steps below the owner, read as a
    /// cell's is: none where it gives a value or is absent.
    Failure(Vec<Step>),
}

impl FailureWanted {
    /// The steps below the owner of the node to read.
    pub(crate) fn node(&self) -> Vec<Step> {
        match self {
            FailureWanted::Problem(instance) => joined(instance, [&step_map::problem()]),
            FailureWanted::Failure(at) => at.clone(),
        }
    }
}

/// What a [`FailureWanted`] read gave.
#[derive(Debug, Clone)]
pub(crate) enum FailureGot {
    /// The instance's problem; none where the read gave none.
    Problem(Option<Arc<Problem>>),
    /// The node's failure; none where it gave a value or is absent.
    Failure(Option<Failure>),
}

/// What the failure follower asks next, or how it ends: where the failure
/// starts, and the last node whose failure was followed to it, `at` below
/// the owner, with that failure.
pub(crate) enum FailureNext {
    Read(FailureWanted),
    End {
        start: PlaceName,
        at: Vec<Step>,
        failure: Failure,
    },
}

/// The following of one failure while it is the core's blocked-by at a
/// ref, each ref placed below the owner as a cause's is, to the node where
/// it starts (leaf η #11843; factored from the trial walk, which since
/// #12640 followed a verdict's failure and a structure read's by one loop).
/// A pure state machine like [`Following`]: the walk under a trial drives
/// it through the trial, and [`crate::Host::blocked_by`] by plain reads of
/// the final answer, so the two cannot disagree on where a failure starts.
///
/// The rules. A failure that is no blocked-by starts where it is. A ref
/// outside the owner starts outside it, named below its writer; one that
/// cannot be placed is an unresolved start at the node that read it, never
/// dropped. A node found twice, or one that gives no failure, starts where
/// it is. A node found failing for its solve's own "blocked" (an unknown,
/// or its decision) starts where it is, unless that solve names the node
/// that read it among the constraints that blocked it: then the failure
/// starts where the solve's does, at its `by` ([`named_blocking`]).
pub(crate) struct FailureFollowing {
    /// The node whose failure is followed now.
    node: Vec<Step>,
    failure: Failure,
    seen: HashSet<Vec<Step>>,
    state: FailureState,
}

enum FailureState {
    /// The ref the node's failure is blocked by, placed; none where its
    /// failure is no blocked-by.
    Hop(Option<(Placed, Ref)>),
    /// The ref `read` the node (a verdict where `verdict`) is blocked by,
    /// to place.
    Place {
        verdict: bool,
        read: Ref,
    },
    /// `Place`, waiting for the problem of the node's instance.
    AwaitProblem {
        verdict: bool,
        read: Ref,
    },
    /// Waiting for the failure of the node at `0`, the next hop.
    AwaitFailure(Vec<Step>),
    /// The failure starts at this place.
    StartsAt(PlaceName),
    Ended,
}

impl FailureFollowing {
    /// The following of `failure`, the failure of the node at `node` below
    /// the owner, already read, whose first hop the caller placed: `hop`
    /// is where the ref the failure is blocked by is, and that ref; none
    /// where the failure is no blocked-by.
    pub(crate) fn new(node: Vec<Step>, failure: Failure, hop: Option<(Placed, Ref)>) -> Self {
        Self {
            seen: HashSet::from([node.clone()]),
            node,
            failure,
            state: FailureState::Hop(hop),
        }
    }

    /// The following of `failure`, the failure of the node at `node` below
    /// the owner (a verdict where `verdict`, read as a cell's otherwise),
    /// its first hop placed as every later one is ([`placed`]).
    pub(crate) fn of_node(node: Vec<Step>, verdict: bool, failure: Failure) -> Self {
        let state = match blocked_at(&failure) {
            Some(read) => FailureState::Place {
                verdict,
                read: read.clone(),
            },
            None => FailureState::Hop(None),
        };
        Self {
            seen: HashSet::from([node.clone()]),
            node,
            failure,
            state,
        }
    }

    /// The read still missing, or the end.
    ///
    /// # Panics
    ///
    /// If a read it asked is not answered yet, or it has ended.
    pub(crate) fn next(&mut self) -> FailureNext {
        loop {
            match std::mem::replace(&mut self.state, FailureState::Ended) {
                FailureState::Hop(None) => {
                    return self.end(PlaceName::new(self.node.clone(), Located::Below));
                }
                FailureState::Hop(Some((placed, read))) => match placed {
                    Placed::Below(next) => {
                        if !self.seen.insert(next.clone()) {
                            return self.end(PlaceName::new(next, Located::Below));
                        }
                        self.state = FailureState::AwaitFailure(next.clone());
                        return FailureNext::Read(FailureWanted::Failure(next));
                    }
                    Placed::Outside => {
                        return self.end(PlaceName::new(read.steps().to_vec(), Located::Outside));
                    }
                    Placed::Unplaced => {
                        return self.end(PlaceName::new(self.node.clone(), Located::Unresolved));
                    }
                },
                FailureState::Place { verdict, read } => match problem_for(&self.node, verdict) {
                    Some(instance) => {
                        self.state = FailureState::AwaitProblem { verdict, read };
                        return FailureNext::Read(FailureWanted::Problem(instance));
                    }
                    None => {
                        let placed = placed(&self.node, verdict, None, &read);
                        self.state = FailureState::Hop(Some((placed, read)));
                    }
                },
                FailureState::StartsAt(start) => return self.end(start),
                FailureState::AwaitProblem { .. } | FailureState::AwaitFailure(_) => {
                    panic!("a failure follower's read is answered before it is asked again")
                }
                FailureState::Ended => panic!("a failure follower that ended is asked no more"),
            }
        }
    }

    /// The answer to the read `next` gave.
    ///
    /// # Panics
    ///
    /// If it asked no read, or `got` answers a read of another kind.
    pub(crate) fn answer(&mut self, got: FailureGot) {
        self.state = match (std::mem::replace(&mut self.state, FailureState::Ended), got) {
            (FailureState::AwaitProblem { verdict, read }, FailureGot::Problem(problem)) => {
                let placed = placed(&self.node, verdict, problem.as_deref(), &read);
                FailureState::Hop(Some((placed, read)))
            }
            (FailureState::AwaitFailure(next), FailureGot::Failure(found)) => match found {
                Some(Failure::WrongType { .. }) | None => {
                    FailureState::StartsAt(PlaceName::new(next, Located::Below))
                }
                Some(found) => {
                    let named = named_blocking(&self.node, &next, &found);
                    let state = match (named, blocked_at(&found)) {
                        (Some(start), _) => FailureState::StartsAt(start),
                        (None, Some(read)) => FailureState::Place {
                            verdict: false,
                            read: read.clone(),
                        },
                        (None, None) => FailureState::Hop(None),
                    };
                    self.node = next;
                    self.failure = found;
                    state
                }
            },
            _ => panic!("a failure follower is answered what it asked"),
        };
    }

    fn end(&mut self, start: PlaceName) -> FailureNext {
        FailureNext::End {
            start,
            at: self.node.clone(),
            failure: self.failure.clone(),
        }
    }
}

/// Where the failure of the node at `from` starts when the node it read,
/// at `read`, failed with `failure`, a solve's own "blocked" that names
/// `from` among the constraints whose failure blocked it: where the
/// solve's failure starts, its `by` below the solving instance
/// ([`solving_instance`]). None for every other failure, and where the
/// solve names no such constraint, so that reader starts at the node it
/// read, as every reader of an unknown whose solve failed does. The one
/// home of the rule, for both drivers of [`FailureFollowing`]
/// (esc-11843-1): the ruled `blocked_by` rows of
/// `solve-left-out/counting-constraint-that-fails-blocks-the-solve` give a
/// constraint that reads only the blocked unknown the unknown, and the
/// constraint whose own failure blocked the solve where that failure
/// starts.
fn named_blocking(from: &[Step], read: &[Step], failure: &Failure) -> Option<PlaceName> {
    let Some(SolvesOwn::Solve(SolveFailure::Blocked { by, constraints })) =
        SolveFailure::own_of(failure)
    else {
        return None;
    };
    let instance = solving_instance(read);
    let below = |steps: &[reify_core::PathStep]| {
        step_map::core_steps(steps)
            .ok()
            .map(|core| joined(&instance, &core))
    };
    let named = constraints
        .iter()
        .any(|constraint| below(constraint).is_some_and(|at| at == from));
    if !named {
        return None;
    }
    below(&by).map(|at| PlaceName::new(at, Located::Below))
}

/// The instance whose solve answered a solve's own failure at the node at
/// `at` below the owner: the instance whose `solves` node holds it, for a
/// node at or below one; for an unknown's cell, which shares its solve's
/// failure, the cell's instance ([`cell_instance`]).
pub(crate) fn solving_instance(at: &[Step]) -> Vec<Step> {
    match at.iter().position(|step| *step == step_map::solves()) {
        Some(solves) => at[..solves].to_vec(),
        None => cell_instance(at),
    }
}

/// The ref `failure` is the core's blocked-by at, where it is one: the
/// next hop a failure is followed by ([`FailureFollowing`]); none for
/// every other failure, which starts where it is.
pub(crate) fn blocked_at(failure: &Failure) -> Option<&Ref> {
    match failure {
        Failure::BlockedBy { at } => Some(at),
        _ => None,
    }
}

/// Whether the node at `at` below the owner is a constraint's verdict: a
/// constraint, an instance's own or one in a sub's braces, or a forall
/// block's constraint's element. Its refs are placed as a verdict's
/// ([`placed`]); every other node's as a cell's.
pub(crate) fn is_verdict(at: &[Step]) -> bool {
    at.last().is_some_and(step_map::is_constraint) || is_element_constraint(at)
}

/// Where a ref is, placed below the owner by the binding placement causes
/// are followed by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Placed {
    Below(Vec<Step>),
    /// A name of the owner's writer, outside the owner.
    Outside,
    /// A binding that cannot be placed.
    Unplaced,
}

/// The node a failure is read at: a verdict's, or any other node's, read
/// as a cell's is.
fn node(verdict: bool) -> Node {
    if verdict { Node::Verdict } else { Node::Cell }
}

/// The instance whose problem placing a ref read by the node at `at` (a
/// verdict where `verdict`) needs, where it needs one.
pub(crate) fn problem_for(at: &[Step], verdict: bool) -> Option<Vec<Step>> {
    let node = node(verdict);
    needs_problem(at, node).then(|| instance_of(at, node))
}

/// Where `read`, a ref the node at `at` (a verdict where `verdict`) read,
/// is below the owner, the problem of the node's instance `problem` where
/// [`problem_for`] names one: what a core failure's blocked-by is followed
/// through.
pub(crate) fn placed(at: &[Step], verdict: bool, problem: Option<&Problem>, read: &Ref) -> Placed {
    let node = node(verdict);
    match base(
        at,
        node,
        &instance_of(at, node),
        problem,
        read.binding_name(),
    ) {
        Base::Below(base) => Placed::Below(joined(&base, read.steps())),
        Base::Outside => Placed::Outside,
        Base::Unplaced => Placed::Unplaced,
    }
}

/// Where `read`, a ref the node a structure read read at `node` reported
/// in its failure or its undetermined presence, is below the owner. The
/// read was made from the entered instance at `from`, whose problem is
/// `problem`; such a ref is relative to an ancestor of the node, not to the
/// node, so [`placed`] cannot place it. A guarded member's node, and every
/// node below it, reports the member's presence by its guard cells, of its
/// declarer `from`: `declarer/guard[k]` is `from` then the guard's steps. A
/// list collection's node reports its count cell, `count`, the counted
/// child's count cell in `from`. Any other binding cannot be placed.
pub(crate) fn placed_from_reader(
    from: &[Step],
    problem: Option<&Problem>,
    node: &[Step],
    read: &Ref,
) -> Placed {
    match read.binding_name() {
        declarations::DECLARER => Placed::Below(joined(from, read.steps())),
        declarations::COUNT if read.steps().is_empty() => {
            let child = node.get(from.len());
            let count = problem
                .into_iter()
                .flat_map(|problem| &problem.children)
                .find(|listed| Some(&listed.at) == child)
                .and_then(|listed| match &listed.instances {
                    ChildInstances::Counted { count } => Some(count),
                    ChildInstances::One { .. } | ChildInstances::Keyed(_) => None,
                });
            match count {
                Some(count) => Placed::Below(joined(from, [count])),
                None => Placed::Unplaced,
            }
        }
        _ => Placed::Unplaced,
    }
}

/// The instance of the cell at `at`, whose bindings it reads through: one
/// step up ([`instance_of`]).
pub(crate) fn cell_instance(at: &[Step]) -> Vec<Step> {
    instance_of(at, Node::Cell)
}

/// The instance whose bindings the node at `at` reads through: a forall
/// block's constraint's is the block's instance, two steps up; every other
/// node's is one step up.
fn instance_of(at: &[Step], node: Node) -> Vec<Step> {
    let up = if node == Node::Verdict && is_element_constraint(at) {
        2
    } else {
        1
    };
    at[..at.len().saturating_sub(up)].to_vec()
}

fn is_element_constraint(at: &[Step]) -> bool {
    match at {
        [.., block, element] => {
            step_map::element_of(element).is_some() && step_map::is_constraint(block)
        }
        _ => false,
    }
}

/// Whether placing a binding of the node at `at` reads its instance's
/// problem: a cell's `instance`, and a forall block's constraint's
/// `element`.
fn needs_problem(at: &[Step], node: Node) -> bool {
    match node {
        Node::Cell | Node::MadeParameter => true,
        Node::Verdict => is_element_constraint(at),
    }
}

/// Where the binding `name` of the node at `at` is, whose instance is
/// `instance`, with the problem `problem`. A cell handed an argument down
/// by path reads it at the instance its line's braces are written on, `up`
/// writers above its instance, and `self` at the one above that: through
/// its own instance and writer bindings where the argument is unguarded,
/// through bindings of their own where it is guarded, whose own default
/// reads its own instance (`problem.read_handed`).
fn base(at: &[Step], node: Node, instance: &[Step], problem: Option<&Problem>, name: &str) -> Base {
    let handed = match node {
        Node::Cell | Node::MadeParameter => problem.and_then(|problem| handed_read(problem, at)),
        Node::Verdict => None,
    };
    match name {
        declarations::INSTANCE => match (node, problem, handed) {
            (Node::Verdict, _, _) => Base::Below(instance.to_vec()),
            (Node::Cell | Node::MadeParameter, None, _) => Base::Unplaced,
            (_, Some(_), Some(read)) if !read.guarded => writers_up(instance, read.up),
            (Node::Cell | Node::MadeParameter, Some(problem), _) => {
                if reads_at_writer(problem, at) {
                    writer(instance)
                } else {
                    Base::Below(instance.to_vec())
                }
            }
        },
        declarations::WRITER => match handed {
            Some(read) if !read.guarded => writers_up(instance, read.up + 1),
            _ => writer(instance),
        },
        declarations::ARGUMENT_INSTANCE => match handed {
            Some(read) => writers_up(instance, read.up),
            None => Base::Unplaced,
        },
        declarations::ARGUMENT_WRITER => match handed {
            Some(read) => writers_up(instance, read.up + 1),
            None => Base::Unplaced,
        },
        declarations::ELEMENT => element(at, instance, problem),
        declarations::PLACE => Base::Below(at.to_vec()),
        declarations::DECLARER => match at.split_last() {
            Some((_, declarer)) => Base::Below(declarer.to_vec()),
            None => Base::Unplaced,
        },
        _ => Base::Unplaced,
    }
}

/// How the cell at `at` is handed an argument down by path, where
/// `problem` lists it as one.
fn handed_read<'p>(problem: &'p Problem, at: &[Step]) -> Option<&'p HandedRead> {
    let name = at.last().and_then(step_map::member_name)?;
    problem
        .read_handed
        .iter()
        .find(|read| read.parameter == name)
}

/// The instance `up` writers above the instance at `instance`, each the
/// writer of the one below it ([`writer`]).
fn writers_up(instance: &[Step], up: u32) -> Base {
    (0..up)
        .try_fold(Base::Below(instance.to_vec()), |at, _| match at {
            Base::Below(at) => Ok(writer(&at)),
            Base::Outside | Base::Unplaced => Err(at),
        })
        .unwrap_or_else(|stopped| stopped)
}

/// Whether the cell at `at` is a parameter `problem` lists as given a
/// call-form argument, whose unit's names are read at the writer.
fn reads_at_writer(problem: &Problem, at: &[Step]) -> bool {
    at.last()
        .and_then(step_map::member_name)
        .is_some_and(|name| problem.read_at_writer.contains(&name))
}

/// The writer of the instance at `instance`, where it is below the owner:
/// its declarer, a collection's element's the collection's declarer; none
/// for the owner or a made or an opened instance. The face of [`writer`]
/// the flat problem places a braces `auto`'s passed-on unknown by, so the
/// two cannot disagree on who wrote an instance.
pub(crate) fn writer_below(instance: &[Step]) -> Option<Vec<Step>> {
    match writer(instance) {
        Base::Below(writer) => Some(writer),
        Base::Outside | Base::Unplaced => None,
    }
}

/// The writer of the instance at `instance`: its declarer, a collection's
/// element's the collection's declarer; outside the owner for the owner;
/// none for a made or an opened instance.
fn writer(instance: &[Step]) -> Base {
    let Some((last, declarer)) = instance.split_last() else {
        return Base::Outside;
    };
    if step_map::is_made_or_opened(last) {
        return Base::Unplaced;
    }
    if step_map::element_of(last).is_none() {
        return Base::Below(declarer.to_vec());
    }
    match declarer.split_last() {
        Some((_, collection_declarer)) => Base::Below(collection_declarer.to_vec()),
        None => Base::Unplaced,
    }
}

/// The element the forall block's constraint at `at` is about: its step
/// below the collection the block ranges over, as `problem`, of the block's
/// instance `instance`, records it.
fn element(at: &[Step], instance: &[Step], problem: Option<&Problem>) -> Base {
    let (Some([block, element]), Some(problem)) = (at.get(instance.len()..), problem) else {
        return Base::Unplaced;
    };
    let over = problem
        .constraints
        .iter()
        .find(|constraint| constraint.at == *block)
        .and_then(|constraint| match &constraint.shape {
            ConstraintShape::OverCollection(over) => over.as_ref(),
            ConstraintShape::Verdict | ConstraintShape::OverValues => None,
        });
    let collection = match over {
        Some(CollectionAt::Instance(steps)) => joined(instance, steps),
        Some(CollectionAt::Writer(steps)) => match writer(instance) {
            Base::Below(writer) => joined(&writer, steps),
            Base::Outside | Base::Unplaced => return Base::Unplaced,
        },
        None => return Base::Unplaced,
    };
    Base::Below(joined(&collection, [element]))
}

/// The fields of a structure value that have no value, each a parameter
/// its instance was made with; none for any other value.
fn undefined_fields(value: &Value) -> Vec<PathName> {
    let Value::StructureInstance(data) = value else {
        return Vec::new();
    };
    data.fields
        .iter()
        .filter(|(_, field)| field.is_undef())
        .filter_map(|(name, _)| PathName::new(name).ok())
        .collect()
}

fn joined<'a>(at: &'a [Step], then: impl IntoIterator<Item = &'a Step>) -> Vec<Step> {
    at.iter().chain(then).cloned().collect()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod failure_following_tests;

#[cfg(test)]
mod structure_read_tests;

#[cfg(test)]
mod drive_tests;
