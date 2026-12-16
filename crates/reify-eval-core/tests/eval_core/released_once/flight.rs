//! The in-flight walk's own model of where its session is (design section
//! 5): which sections the gated kernel has started, in order and by whom;
//! how many the walk has let through the gate and how many a wait or a
//! drain delivered; the two requests; the snapshot; and the phase of the
//! live run of `Carries`. A value advanced by a pure function of each move
//! and of what the move was seen to do. The moves it offers are those that
//! cannot block for ever on a correct core: one never infers a section at
//! the gate from `Turn::SectionsRunning`, which counts sections already let
//! through.

use std::fmt;

use super::carries::{Noted, Phase};

/// One of the two requests the walk may open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// For the node of `Carries`.
    Carries,
    /// For one of its shapes alone.
    Shape,
}

impl Asking {
    pub const BOTH: [Asking; 2] = [Asking::Carries, Asking::Shape];

    pub fn index(self) -> usize {
        match self {
            Asking::Carries => 0,
            Asking::Shape => 1,
        }
    }
}

impl fmt::Display for Asking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Asking::Carries => write!(f, "the node of Carries"),
            Asking::Shape => write!(f, "a shape alone"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Open(Asking),
    End(Asking),
    Turn,
    /// Lets the section at the gate through.
    LetThrough,
    Wait,
    Drain,
    Trim,
    DropSnapshot,
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Move::Open(asking) => write!(f, "open a request for {asking}"),
            Move::End(asking) => write!(f, "end the request for {asking}"),
            Move::Turn => write!(f, "turn"),
            Move::LetThrough => write!(f, "let the section at the gate through"),
            Move::Wait => write!(f, "wait"),
            Move::Drain => write!(f, "drain"),
            Move::Trim => write!(f, "trim"),
            Move::DropSnapshot => write!(f, "drop the snapshot's value"),
        }
    }
}

/// Who started a section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// A shape, whose section makes a box.
    Shape,
    /// `Carries`, whose section measures its two boxes.
    Carries,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    NotYet,
    Live,
    Ended,
}

/// What a move was seen to do: the core's count of sections started, and
/// what the runs of `Carries` noted.
pub struct Seen<'a> {
    pub sections: usize,
    pub notes: &'a [Noted],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flight {
    started: Vec<Owner>,
    let_through: usize,
    delivered: usize,
    asked: [Asked; 2],
    snapshot_held: bool,
    opened_since_a_turn: bool,
    carries: Option<Phase>,
    trimmed: bool,
}

impl Flight {
    pub fn start() -> Self {
        Self {
            started: Vec::new(),
            let_through: 0,
            delivered: 0,
            asked: [Asked::NotYet; 2],
            snapshot_held: true,
            opened_since_a_turn: false,
            carries: None,
            trimmed: false,
        }
    }

    /// The moves this session may make next. The first opens a request;
    /// each request is opened and ended once, the snapshot dropped once,
    /// and the store trimmed once; a turn follows an open. A section is let
    /// through only while one waits at the gate; `Wait` and `Drain` only
    /// while every section started is let through and one is not yet
    /// delivered, and `Drain` only while none will start in the drain: no
    /// request was opened since the last turn, and `Carries` is not waiting
    /// on its reading, which a delivery could answer, so that it starts its
    /// section. The session's close drains in any case.
    pub fn offered(&self) -> Vec<Move> {
        let opens = Asking::BOTH
            .into_iter()
            .filter(|asking| self.asked[asking.index()] == Asked::NotYet && self.snapshot_held)
            .map(Move::Open);
        if self.asked.iter().all(|asked| *asked == Asked::NotYet) {
            return opens.collect();
        }
        let ends = Asking::BOTH
            .into_iter()
            .filter(|asking| self.asked[asking.index()] == Asked::Live)
            .map(Move::End);
        let all_through = self.started.len() == self.let_through;
        let undelivered = all_through && self.delivered < self.started.len();
        let rest = [
            (self.opened_since_a_turn, Move::Turn),
            (!all_through, Move::LetThrough),
            (undelivered, Move::Wait),
            (
                undelivered && !self.drain_would_start_a_section(),
                Move::Drain,
            ),
            (!self.trimmed, Move::Trim),
            (self.snapshot_held, Move::DropSnapshot),
        ];
        opens
            .chain(ends)
            .chain(
                rest.into_iter()
                    .filter(|(offered, _)| *offered)
                    .map(|(_, step)| step),
            )
            .collect()
    }

    fn drain_would_start_a_section(&self) -> bool {
        self.opened_since_a_turn || self.carries == Some(Phase::Reading)
    }

    /// Where the session is after `step`, which was seen to do `seen`.
    pub fn after(&self, step: Move, seen: &Seen) -> Self {
        let mut next = self.clone();
        let before = self.started.len();
        match step {
            Move::Open(asking) => {
                next.asked[asking.index()] = Asked::Live;
                next.opened_since_a_turn = true;
            }
            Move::End(asking) => next.asked[asking.index()] = Asked::Ended,
            Move::Turn => next.opened_since_a_turn = false,
            Move::LetThrough => next.let_through += 1,
            Move::Wait => {
                next.opened_since_a_turn = false;
                next.delivered = (next.delivered + 1).min(before);
            }
            Move::Drain => {
                next.opened_since_a_turn = false;
                next.delivered = before;
            }
            Move::Trim => next.trimmed = true,
            Move::DropSnapshot => next.snapshot_held = false,
        }
        let carries_started = seen
            .notes
            .iter()
            .filter(|noted| **noted == Noted::Reached(Phase::AwaitingItsSection))
            .count();
        let shapes_started = seen.sections - before - carries_started;
        next.started.extend(vec![Owner::Shape; shapes_started]);
        next.started.extend(vec![Owner::Carries; carries_started]);
        for noted in seen.notes {
            next.carries = match noted {
                Noted::Reached(phase) => Some(*phase),
                Noted::Completed | Noted::Dropped(_) => None,
            };
        }
        next
    }

    /// Who started the section the gate holds now.
    pub fn at_the_gate(&self) -> Option<Owner> {
        self.started.get(self.let_through).copied()
    }

    /// How many sections of `owner` were let through.
    pub fn let_through_of(&self, owner: Owner) -> usize {
        let through = &self.started[..self.let_through];
        through.iter().filter(|started| **started == owner).count()
    }

    /// The places, among the sections started, of those delivered since
    /// `before`.
    pub fn delivered_since(&self, before: &Flight) -> std::ops::Range<usize> {
        before.delivered..self.delivered
    }

    /// Who started the section at `place`, and how many sections of that
    /// owner started before it.
    pub fn section(&self, place: usize) -> (Owner, usize) {
        let owner = self.started[place];
        let earlier = self.started[..place]
            .iter()
            .filter(|started| **started == owner)
            .count();
        (owner, earlier)
    }

    /// Whether a section of `Carries` waits at the gate or behind it.
    pub fn carries_queued(&self) -> bool {
        self.started[self.let_through..].contains(&Owner::Carries)
    }

    pub fn carries(&self) -> Option<Phase> {
        self.carries
    }

    /// Whether any request is live.
    pub fn any_live(&self) -> bool {
        self.asked.contains(&Asked::Live)
    }

    /// The requests still live.
    pub fn live(&self) -> Vec<Asking> {
        Asking::BOTH
            .into_iter()
            .filter(|asking| self.asked[asking.index()] == Asked::Live)
            .collect()
    }
}
