//! The rules of T10, what is held is released once, where it must be, and
//! never used after (`released_once::rules`), judged on the record of each
//! session's toy kernel: Q1, Q2, Q3 and Q5 after every step, Q4 too after
//! a step that drains; and, once the walk's own checks have read what they
//! read, Q6 once the host has let go of everything and the core is trimmed
//! and drained, and Q11 once the core's drop has returned.

use std::fmt;
use std::thread;

use super::driver::Driver;
use super::judge::Fault;
use super::moves::{Move, Step};
use crate::held_record::Reading;
use crate::released_once::rules::{self, Breach};

/// When the record was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    AfterTheStep,
    LetGoAndDrained,
    Dropped,
}

/// The rules a reading of the record breaks, and the reading.
#[derive(Debug, Clone, PartialEq)]
pub struct Breached {
    when: When,
    breaches: Vec<Breach>,
    record: Reading,
}

impl fmt::Display for Breached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.when {
            When::AfterTheStep => "after it",
            When::LetGoAndDrained => {
                "then, every snapshot value let go, the store trimmed and the core drained"
            }
            When::Dropped => "then, the core dropped",
        })?;
        writeln!(f, ", the toy kernel's record breaks:")?;
        for breach in &self.breaches {
            writeln!(f, "{breach}")?;
        }
        write!(f, "the record:\n{}", self.record)
    }
}

/// Q1, Q2, Q3 and Q5 after `step`, and Q4 if it drained.
pub fn after(step: Step, driver: &Driver) -> Result<(), Fault> {
    let record = driver.record();
    let core = driver.watch().home();
    let breaches = match step {
        Step::Move(Move::Drain) | Step::Drain => {
            rules::after_a_drain(&record, core.as_slice(), thread::current().id())
        }
        _ => rules::after_any_step(&record),
    };
    judged(When::AfterTheStep, breaches, record)
}

/// Lets go of everything the host holds, trims and drains, then drops the
/// core: Q4 and Q6 after the drain, and Q11 once the drop has returned.
pub fn in_the_end(driver: Driver) -> Result<(), Fault> {
    let watch = driver.watch().clone();
    let (drained, dropped) = driver.let_go_and_drop();
    let core = watch.home();
    let host = thread::current().id();
    let after_the_drain = [
        rules::after_a_drain(&drained, core.as_slice(), host),
        rules::in_the_end(&drained, core.as_slice()),
    ];
    judged(When::LetGoAndDrained, after_the_drain.concat(), drained)?;
    let after_the_drop = [
        rules::after_any_step(&dropped),
        rules::when_the_drop_returned(&dropped, core.as_slice()),
    ];
    judged(When::Dropped, after_the_drop.concat(), dropped)
}

fn judged(when: When, breaches: Vec<Breach>, record: Reading) -> Result<(), Fault> {
    if breaches.is_empty() {
        return Ok(());
    }
    Err(Fault::NotReleasedOnce(Box::new(Breached {
        when,
        breaches,
        record,
    })))
}
