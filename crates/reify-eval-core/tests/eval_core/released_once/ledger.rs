//! The bookkeeping walk's own ledger of where its session stands (design
//! section 7, after section 5's model of the kernel's queue): the sections
//! the gated kernel has started, in order, each with the run that started
//! it, which of its two it is and the gate points it has passed; which
//! were delivered; each of the three requests; and the last request each
//! live run of `Stamped` made. A value advanced by a pure function of each
//! move and of what the move was seen to do. The moves it offers are those
//! that cannot block for ever on a correct core: it never infers a section
//! at the gate from `Turn::SectionsRunning`, which counts sections already
//! let through.
//!
//! The kernel is `toy::gated_after_progress`: a first section waits at the
//! gate's entry, then after the kernel's note, as `make_box` makes it; a
//! second waits at the entry once. The kernel runs one section at a time,
//! in the order started, so the one at a gate point is the earliest
//! started not yet let through all its points, and a wait delivers the
//! earliest started not yet delivered once it is let through.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::Kind;

use crate::logged::{Ordinal, RunLife};

use super::stamped::{Asked, Noted, Stamped, Which};

/// One of the three requests the walk may open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// For the node of `Stamped`.
    Stamped,
    /// A second request for the node of `Stamped`.
    StampedAgain,
    /// For the node of `ReadsBoth`, which reads it and a cell in one
    /// reading.
    Both,
}

impl Asking {
    pub const ALL: [Asking; 3] = [Asking::Stamped, Asking::StampedAgain, Asking::Both];

    pub fn index(self) -> usize {
        match self {
            Asking::Stamped => 0,
            Asking::StampedAgain => 1,
            Asking::Both => 2,
        }
    }
}

impl fmt::Display for Asking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Asking::Stamped => write!(f, "the request for Stamped"),
            Asking::StampedAgain => write!(f, "the second request for Stamped"),
            Asking::Both => write!(f, "the request for ReadsBoth"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Open(Asking),
    End(Asking),
    /// Replaces the request's demand with nothing.
    Away(Asking),
    /// Puts the request's demand back.
    Back(Asking),
    /// Lets the section at a gate point on to its next point, or through.
    LetOn,
    Turn,
    Wait,
    Drain,
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Move::Open(asking) => write!(f, "open {asking}"),
            Move::End(asking) => write!(f, "end {asking}"),
            Move::Away(asking) => write!(f, "replace the demand of {asking} with nothing"),
            Move::Back(asking) => write!(f, "put the demand of {asking} back"),
            Move::LetOn => write!(f, "let the section at a gate point on"),
            Move::Turn => write!(f, "turn"),
            Move::Wait => write!(f, "wait"),
            Move::Drain => write!(f, "drain"),
        }
    }
}

/// Where a section waits on the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    Entry,
    /// After the kernel's note, which only a first section sends.
    AfterTheNote,
}

/// The gate points a run's section `which` passes, in order.
fn points(which: Which) -> &'static [Point] {
    match which {
        Which::First => &[Point::Entry, Point::AfterTheNote],
        Which::Second => &[Point::Entry],
    }
}

/// A section the kernel started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Started {
    pub run: Ordinal,
    pub which: Which,
    /// How many of its gate points it has passed.
    pub passed: usize,
    pub delivered: bool,
}

impl Started {
    /// The point it waits at, or none once let through them all.
    pub fn waits_at(&self) -> Option<Point> {
        points(self.which).get(self.passed).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    NotYet,
    Live { wants: bool },
    Ended,
}

/// What a move was seen to do: what the runs noted in their diary, and
/// the run log of the session.
pub struct Seen<'a> {
    pub notes: &'a [Noted],
    pub lives: &'a [RunLife],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ledger {
    started: Vec<Started>,
    requests: [Request; 3],
    /// A demand opened or put back since the last turn, which a drain
    /// could start a run for.
    fresh_demand: bool,
    moved_since_a_turn: bool,
    /// The last request of each run of `Stamped` not yet ended.
    live_stamped: BTreeMap<Ordinal, Asked>,
    /// Whether a run that completes is re-run, which starts sections.
    reruns: bool,
}

impl Ledger {
    pub fn start(reruns: bool) -> Self {
        Self {
            started: Vec::new(),
            requests: [Request::NotYet; 3],
            fresh_demand: false,
            moved_since_a_turn: false,
            live_stamped: BTreeMap::new(),
            reruns,
        }
    }

    /// The moves this session may make next. The first opens a request.
    /// Each request is opened once, the second for `Stamped` after the
    /// first, and ended once; the first for `Stamped`, while live, has its
    /// demand replaced with nothing, or put back. A turn follows any other move. A section is let on only
    /// while one waits at a gate point; `Wait` only while the earliest
    /// section not delivered is let through; `Drain` only while every
    /// section started is let through and none will start in the drain.
    pub fn offered(&self) -> Vec<Move> {
        let opens = Asking::ALL
            .into_iter()
            .filter(|asking| self.may_open(*asking))
            .map(Move::Open);
        if self
            .requests
            .iter()
            .all(|request| *request == Request::NotYet)
        {
            return opens.collect();
        }
        let demands = Asking::ALL.into_iter().flat_map(|asking| {
            let request = self.requests[asking.index()];
            let live = matches!(request, Request::Live { .. });
            let replaced = asking == Asking::Stamped;
            [
                (live, Move::End(asking)),
                (
                    replaced && request == Request::Live { wants: true },
                    Move::Away(asking),
                ),
                (
                    replaced && request == Request::Live { wants: false },
                    Move::Back(asking),
                ),
            ]
        });
        let rest = [
            (self.moved_since_a_turn, Move::Turn),
            (self.at_a_gate_point().is_some(), Move::LetOn),
            (self.wait_delivers(), Move::Wait),
            (self.drain_returns(), Move::Drain),
        ];
        opens
            .chain(
                demands
                    .chain(rest)
                    .filter(|(offered, _)| *offered)
                    .map(|(_, step)| step),
            )
            .collect()
    }

    fn may_open(&self, asking: Asking) -> bool {
        let not_yet = self.requests[asking.index()] == Request::NotYet;
        let first_opened = self.requests[Asking::Stamped.index()] != Request::NotYet;
        not_yet && (asking != Asking::StampedAgain || first_opened)
    }

    /// Whether a wait delivers the earliest section not delivered: it was
    /// let through every point, so it finishes.
    pub fn wait_delivers(&self) -> bool {
        self.undelivered()
            .next()
            .is_some_and(|section| section.waits_at().is_none())
    }

    /// Whether a drain returns: every section started is let through, one
    /// is not delivered, and no section will start in it. A delivery that
    /// gives a run of `Stamped` its first section's product starts its
    /// second; a demand opened since the last turn starts a run; and where
    /// claims are re-run, a run that completes starts its re-run's.
    fn drain_returns(&self) -> bool {
        let all_through = self
            .started
            .iter()
            .all(|section| section.waits_at().is_none());
        let undelivered = self.undelivered().next().is_some();
        let will_ask = self
            .live_stamped
            .values()
            .any(|asked| self.reruns || *asked != Asked::Section(Which::Second));
        all_through && undelivered && !self.fresh_demand && !will_ask
    }

    fn undelivered(&self) -> impl Iterator<Item = &Started> {
        self.started.iter().filter(|section| !section.delivered)
    }

    /// The section that waits at a gate point, and the point.
    pub fn at_a_gate_point(&self) -> Option<(Started, Point)> {
        self.started
            .iter()
            .find_map(|section| section.waits_at().map(|point| (*section, point)))
    }

    /// Where the session is after `step`, which was seen to do `seen`.
    pub fn after(&self, step: Move, seen: &Seen) -> Self {
        let mut next = self.clone();
        next.moved_since_a_turn = !matches!(step, Move::Turn | Move::Wait | Move::Drain);
        match step {
            Move::Open(asking) | Move::Back(asking) => {
                next.requests[asking.index()] = Request::Live { wants: true };
                next.fresh_demand = true;
            }
            Move::End(asking) => next.requests[asking.index()] = Request::Ended,
            Move::Away(asking) => next.requests[asking.index()] = Request::Live { wants: false },
            Move::LetOn => {
                let at = next.started.iter().position(|s| s.waits_at().is_some());
                next.started[at.expect("a section waits at a gate point")].passed += 1;
            }
            Move::Turn => next.fresh_demand = false,
            Move::Wait => {
                next.fresh_demand = false;
                let at = next.started.iter().position(|s| !s.delivered);
                next.started[at.expect("a wait delivers a section")].delivered = true;
            }
            Move::Drain => {
                next.fresh_demand = false;
                for section in &mut next.started {
                    section.delivered = true;
                }
            }
        }
        next.saw(seen);
        next
    }

    /// Takes in the sections the runs asked for, in order, and each run's
    /// last request and end.
    fn saw(&mut self, seen: &Seen) {
        let stamped = |run: Ordinal| {
            seen.lives
                .get(run.0 - 1)
                .is_some_and(|life| life.kind == Stamped::ID)
        };
        for noted in seen.notes {
            let Noted::Asked { run, asked } = *noted else {
                continue;
            };
            if let Asked::Section(which) = asked {
                self.started.push(Started {
                    run,
                    which,
                    passed: 0,
                    delivered: false,
                });
            }
            if stamped(run) {
                self.live_stamped.insert(run, asked);
            }
        }
        for life in seen.lives.iter().filter(|life| life.ended.is_some()) {
            self.live_stamped.remove(&life.ordinal);
        }
    }

    /// The sections started, in order.
    pub fn started(&self) -> &[Started] {
        &self.started
    }

    /// Whether `asking` is live.
    pub fn live(&self, asking: Asking) -> bool {
        matches!(self.requests[asking.index()], Request::Live { .. })
    }

    /// Whether `asking` is live and demands its node.
    pub fn wanting(&self, asking: Asking) -> bool {
        self.requests[asking.index()] == Request::Live { wants: true }
    }

    /// The requests still live.
    pub fn live_requests(&self) -> Vec<Asking> {
        Asking::ALL
            .into_iter()
            .filter(|asking| self.live(*asking))
            .collect()
    }
}
