//! The moves a host makes on a core, the closing
//! probe's own steps beside them, a session in words, and the alphabet
//! that narrows which moves a host is offered.

use std::fmt;

use super::family::{Asks, DemandId, EditId, Family, Made, SnapshotNo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Move {
    /// `core.evaluate`; a budget of none is unlimited.
    Open {
        on: On,
        demand: DemandId,
        budget: Option<u64>,
    },
    /// `core.turn`.
    Turn,
    /// `core.wait`: one section delivered, then a turn.
    Wait,
    /// `core.run`: to rest.
    Run,
    /// `core.drain`: to rest, every section delivered and every release
    /// taken in.
    Drain,
    /// `core.end`.
    End { request: RequestNo },
    /// `core.replace_demand`.
    Replace {
        request: RequestNo,
        demand: DemandId,
    },
    /// The host drops its value of a snapshot.
    Forget { snapshot: SnapshotNo },
    /// `core.trim`.
    Trim,
    /// `Snapshot::edit` alone: the host holds the snapshot an edit of a
    /// held one makes, and opens no request on it in the same move.
    Edit { from: SnapshotNo, edit: EditId },
    /// The toy kernel's switch of transient faults armed for one fault:
    /// the next slow section to ask for one fails outside the inputs
    /// (contract 9, "a section that ran out of memory"). No host call: what
    /// a kernel's failure does to a session (leaf σ).
    Fault,
}

impl Move {
    /// The move with each request it names numbered by `request` and each
    /// held snapshot by `snapshot`.
    pub fn renumbered(
        self,
        request: impl Fn(RequestNo) -> RequestNo,
        snapshot: impl Fn(SnapshotNo) -> SnapshotNo,
    ) -> Move {
        match self {
            Move::Open { on, demand, budget } => {
                let on = match on {
                    On::Held(held) => On::Held(snapshot(held)),
                    On::Edited { from, edit } => On::Edited {
                        from: snapshot(from),
                        edit,
                    },
                };
                Move::Open { on, demand, budget }
            }
            Move::End { request: ended } => Move::End {
                request: request(ended),
            },
            Move::Replace {
                request: replaced,
                demand,
            } => Move::Replace {
                request: request(replaced),
                demand,
            },
            Move::Forget { snapshot: held } => Move::Forget {
                snapshot: snapshot(held),
            },
            Move::Edit { from, edit } => Move::Edit {
                from: snapshot(from),
                edit,
            },
            Move::Turn | Move::Wait | Move::Run | Move::Drain | Move::Trim | Move::Fault => self,
        }
    }
}

/// The snapshot an `Open` is on: one the host holds, or the one an edit of
/// a held snapshot makes in the same move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum On {
    Held(SnapshotNo),
    Edited { from: SnapshotNo, edit: EditId },
}

/// A request, by its place in the order the session opened them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RequestNo(pub usize);

impl fmt::Display for RequestNo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "request {}", self.0 + 1)
    }
}

/// One step a session takes: a host's move, or one the closing probe adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Move(Move),
    /// A request for every compared path on a held snapshot.
    Probe(SnapshotNo),
    /// `core.drain`.
    Drain,
}

/// What a step gives the core time to do. A host's `Drain` and the closing
/// probe's `Drain` make the same call, and differ only in what is live: the
/// closing drain follows the end of every request, so it is entered quiet
/// and takes in what those ends released. It rests and delivers as any
/// drain does, but it is no turn.
impl Step {
    /// A turn, wait, run or drain with the session's requests live over it:
    /// every one but the closing drain.
    pub fn turns(self) -> bool {
        matches!(
            self,
            Step::Move(Move::Turn | Move::Wait | Move::Run | Move::Drain)
        )
    }

    /// One that `turns`, and turns before it delivers any section: all but
    /// a wait, which delivers one first.
    pub fn turns_before_delivering(self) -> bool {
        self.turns() && self != Step::Move(Move::Wait)
    }

    /// A wait, or one that `rests`: the steps that deliver sections.
    pub fn delivers_sections(self) -> bool {
        self == Step::Move(Move::Wait) || self.rests()
    }

    /// A run or a drain, the closing drain among them: the steps that leave
    /// the core at rest.
    pub fn rests(self) -> bool {
        matches!(self, Step::Move(Move::Run | Move::Drain) | Step::Drain)
    }
}

/// A session in words: each step, and each snapshot it made by the edits
/// that first made it.
pub struct Words {
    pub steps: Vec<String>,
    pub snapshots: Vec<String>,
}

/// `steps` in words, numbering the snapshots and requests as they were
/// made and opened.
pub fn in_words(family: &Family, steps: &[Step]) -> Words {
    let mut made = Made::new(family);
    let mut opened = 0;
    let steps = steps
        .iter()
        .map(|step| step_in_words(family, &mut made, &mut opened, *step))
        .collect();
    let snapshots = (0..made.count()).map(SnapshotNo).map(|snapshot| {
        let described = made.described(family, snapshot);
        format!("{snapshot} is {described}")
    });
    Words {
        steps,
        snapshots: snapshots.collect(),
    }
}

fn step_in_words(family: &Family, made: &mut Made, opened: &mut usize, step: Step) -> String {
    let mut open = || {
        *opened += 1;
        RequestNo(*opened - 1)
    };
    match step {
        Step::Move(Move::Open { on, demand, budget }) => {
            let on = match on {
                On::Held(snapshot) => snapshot.to_string(),
                On::Edited { from, edit } => {
                    let to = made.edited(family, from, edit);
                    format!("{to}, {from} edited by {}", family.edit(edit).label)
                }
            };
            let asked = family.asked(Asks::Demand(demand));
            let budget = match budget {
                None => String::from("no budget"),
                Some(paths) => format!("a budget of {paths} paths"),
            };
            format!("open {} for {asked} on {on}, with {budget}", open())
        }
        Step::Move(Move::Turn) => String::from("take a turn"),
        Step::Move(Move::Wait) => String::from("wait for a section, then take a turn"),
        Step::Move(Move::Run) => String::from("run to rest"),
        Step::Move(Move::Drain) => String::from("drain the core"),
        Step::Move(Move::End { request }) => format!("end {request}"),
        Step::Move(Move::Replace { request, demand }) => {
            let asked = family.asked(Asks::Demand(demand));
            format!("replace the demand of {request} with {asked}")
        }
        Step::Move(Move::Forget { snapshot }) => format!("drop the host's value of {snapshot}"),
        Step::Move(Move::Trim) => String::from("trim the store"),
        Step::Move(Move::Edit { from, edit }) => {
            let to = made.edited(family, from, edit);
            format!("make {to}, {from} edited by {}", family.edit(edit).label)
        }
        Step::Move(Move::Fault) => String::from("arm the kernel for one transient fault"),
        Step::Probe(snapshot) => {
            format!("open {} for every compared path on {snapshot}", open())
        }
        Step::Drain => String::from("drain the core"),
    }
}

/// What narrows the moves a host is offered, beyond the rules that turn on
/// what it sees (`Driver::offered`).
#[derive(Debug, Clone)]
pub struct Alphabet {
    pub name: &'static str,
    pub demands: Vec<DemandId>,
    pub edits: Vec<EditId>,
    pub budgets: Vec<Option<u64>>,
    /// Which held snapshots a request may be opened on.
    pub opened_on: Which,
    /// Which held snapshots an edit may start from.
    pub edited_from: Which,
    pub turn: bool,
    pub wait: bool,
    pub run: bool,
    pub drain: bool,
    pub ends: Ends,
    /// Whether the host may end a request the core's budget ended.
    pub ends_what_a_budget_ended: bool,
    pub replace: bool,
    pub forget: bool,
    /// Whether the host may trim the store (leaf ρ).
    pub trim: bool,
    /// Whether an edit is offered as a move of its own, as well as with
    /// the request opened on what it makes.
    pub edits_alone: bool,
    /// Whether the host may arm the kernel for one transient fault, once
    /// in a session, while no section may be running (leaf σ).
    pub fault: bool,
    /// The most requests live at once.
    pub most_live: usize,
    /// The most snapshots a session makes, the initial one among them.
    pub most_snapshots: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The snapshot the last edit made, or the initial one before any.
    Latest,
    Any,
}

/// Which requests the host may end, of those it has not ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ends {
    Never,
    Oldest,
    Newest,
    Any,
}

impl Alphabet {
    /// Requests on an edit of the latest snapshot and on the latest itself,
    /// each with every demand; runs, and turns and waits where the family
    /// has sections; the oldest live request ended. Several edits in a row,
    /// each request unfinished or not, the source ended or not.
    pub fn chain(family: &Family) -> Self {
        let sections = family.has_sections();
        Self {
            name: "chain",
            demands: family.demand_ids().collect(),
            edits: family.edit_ids().collect(),
            budgets: vec![None],
            opened_on: Which::Latest,
            edited_from: Which::Latest,
            turn: sections,
            wait: sections,
            run: true,
            drain: false,
            ends: Ends::Oldest,
            ends_what_a_budget_ended: false,
            replace: false,
            forget: false,
            trim: false,
            edits_alone: false,
            fault: false,
            most_live: 3,
            most_snapshots: 4,
        }
    }

    /// `chain`, with edits from any held snapshot, values dropped and any
    /// request ended: change and change back, an index dropped and made
    /// again, a confirmation paused and resumed.
    pub fn branches(family: &Family) -> Self {
        Self {
            name: "branches",
            edited_from: Which::Any,
            ends: Ends::Any,
            forget: true,
            ..Self::chain(family)
        }
    }

    /// `branches`, with each edit offered as a move of its own too: a
    /// snapshot first asked on after the index of the one it was edited
    /// from was dropped, or before that one had an index.
    pub fn edits_alone(family: &Family) -> Self {
        Self {
            name: "edits alone",
            edits_alone: true,
            ..Self::branches(family)
        }
    }

    /// Requests on the latest snapshot and on the family's first edit of
    /// it, each with every demand; runs, and turns and waits where the
    /// family has sections; any request ended, any demand replaced. Order
    /// and split of demands into requests; told once.
    pub fn requests(family: &Family) -> Self {
        Self {
            name: "requests",
            edits: family.edit_ids().take(1).collect(),
            ends: Ends::Any,
            replace: true,
            ..Self::chain(family)
        }
    }

    /// `requests`, with budgets of none and 0 to 3 paths, and a request its
    /// budget ended ended by the host too: one request's end or budget
    /// never disturbing another.
    pub fn budgets(family: &Family) -> Self {
        Self {
            name: "budgets",
            budgets: vec![None, Some(0), Some(1), Some(2), Some(3)],
            ends_what_a_budget_ended: true,
            ..Self::requests(family)
        }
    }
}

mod tests {
    use super::{Move, On, RequestNo, Step, in_words};
    use crate::snapshot_function::families::two_cells_one_reading_the_other;
    use crate::snapshot_function::family::{DemandId, EditId, SnapshotNo};

    #[test]
    fn the_closing_drain_rests_and_delivers_as_a_host_s_drain_does_but_is_no_turn() {
        let host_s = Step::Move(Move::Drain);
        let wait = Step::Move(Move::Wait);
        assert!(host_s.turns() && host_s.turns_before_delivering());
        assert!(host_s.rests() && host_s.delivers_sections());
        assert!(!Step::Drain.turns() && !Step::Drain.turns_before_delivering());
        assert!(Step::Drain.rests() && Step::Drain.delivers_sections());
        assert!(wait.turns() && wait.delivers_sections());
        assert!(!wait.turns_before_delivering() && !wait.rests());
    }

    #[test]
    fn a_session_in_words_numbers_its_requests_and_names_each_snapshot_by_its_edits() {
        let family = two_cells_one_reading_the_other();
        let (x, y) = (DemandId(0), DemandId(1));
        let steps = [
            Step::Move(Move::Open {
                on: On::Held(SnapshotNo(0)),
                demand: x,
                budget: None,
            }),
            Step::Move(Move::Open {
                on: On::Edited {
                    from: SnapshotNo(0),
                    edit: EditId(0),
                },
                demand: y,
                budget: Some(2),
            }),
            Step::Move(Move::End {
                request: RequestNo(0),
            }),
            Step::Probe(SnapshotNo(1)),
        ];
        let words = in_words(&family, &steps);
        assert_eq!(
            words.steps,
            [
                "open request 1 for [x] on snapshot 1, with no budget",
                "open request 2 for [y] on snapshot 2, snapshot 1 edited by a := 2, \
                 with a budget of 2 paths",
                "end request 1",
                "open request 3 for every compared path on snapshot 2",
            ]
        );
        assert_eq!(
            words.snapshots,
            [
                "snapshot 1 is the initial snapshot",
                "snapshot 2 is the initial snapshot edited by a := 2",
            ]
        );
    }
}
