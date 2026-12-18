//! The rules of T10, what is held is released once, where it must be, and
//! never used after (`released_once::rules`), judged on the record of the
//! session's world after every host event, and at the end. Until check 2
//! builds its core in that world, the session's core is the only one with
//! a kernel there, so the resources the record names then are the session
//! core's.

use std::fmt;
use std::thread::{self, ThreadId};

use super::mismatch::Mismatch;
use crate::held_record::Reading;
use crate::released_once::rules::{self, Breach};

/// Which rules a reading was judged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judged {
    /// Q1, Q2, Q3 and Q5.
    AfterTheEvent,
    /// Those, and Q4.
    AfterADrain,
    /// Those, and Q6.
    InTheEnd,
}

/// The rules a reading of the record breaks after host event `event`, and
/// the reading.
#[derive(Debug, Clone, PartialEq)]
pub struct Breached {
    event: usize,
    judged: Judged,
    breaches: Vec<Breach>,
    record: Reading,
}

impl fmt::Display for Breached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "after event {}", self.event)?;
        f.write_str(match self.judged {
            Judged::AfterTheEvent => "",
            Judged::AfterADrain => " and a drain",
            Judged::InTheEnd => ", every snapshot let go, trimmed and drained",
        })?;
        writeln!(f, ", the toy kernel's record breaks:")?;
        for breach in &self.breaches {
            writeln!(f, "{breach}")?;
        }
        write!(f, "the record:\n{}", self.record)
    }
}

/// The threads of the resources `record` names: the session core's kernel,
/// while it is alone in its world.
pub fn kernel(record: &Reading) -> Vec<ThreadId> {
    let resources = record.resources().into_iter();
    resources.map(|resource| resource.home).collect()
}

/// Judges `record`, read after host event `event` and, if `drained`, a
/// drain of the session's core, the only one in its world.
pub fn after_the_event(event: usize, record: Reading, drained: bool) -> Result<(), Mismatch> {
    let (judged, breaches) = if drained {
        let host = thread::current().id();
        let breaches = rules::after_a_drain(&record, &kernel(&record), host);
        (Judged::AfterADrain, breaches)
    } else {
        (Judged::AfterTheEvent, rules::after_any_step(&record))
    };
    broken(event, judged, breaches, record)
}

/// Judges `record`, read once the host has let go of every snapshot and
/// request, trimmed and drained, the session core's kernel being on
/// `kernel`.
pub fn in_the_end(event: usize, record: Reading, kernel: &[ThreadId]) -> Result<(), Mismatch> {
    let breaches = [
        rules::after_a_drain(&record, kernel, thread::current().id()),
        rules::in_the_end(&record, kernel),
    ];
    broken(event, Judged::InTheEnd, breaches.concat(), record)
}

fn broken(
    event: usize,
    judged: Judged,
    breaches: Vec<Breach>,
    record: Reading,
) -> Result<(), Mismatch> {
    if breaches.is_empty() {
        return Ok(());
    }
    Err(Mismatch::Released(Box::new(Breached {
        event,
        judged,
        breaches,
        record,
    })))
}
