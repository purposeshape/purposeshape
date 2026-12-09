//! The walk: every combination an extent names over one family as one
//! kind of family (design 5.5). Each case is a design of the family, an
//! opener and a route: the route is played on a core under test, the log
//! the opener told is judged against the truth of the design, and what
//! the case reached is counted. The first mismatch of each check is kept
//! and the walk goes on, so that a failure shows every check it fails.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::Core;

use crate::sequences::design::{ModelPath, Part, to_core};

use super::judge::{Check, Fault, Mismatch, Shown, judge, log_of};
use super::oracle::Oracles;
use super::problem::{Candidate, Problems, domain, on_trial};
use super::reached::{Count, Reached};
use super::reading::{Opener, Reading};
use super::route::{Route, play};
use super::template::{Designed, Family, Filling, KindOfFamily, OnTrial};

/// One line of an extent: with every set of slots on trial, each of
/// `problems` read in each of `readings` by `opener`, on each of `routes`.
pub struct Line {
    pub opener: Opener,
    pub problems: Vec<Problems>,
    pub readings: Vec<Reading>,
    pub routes: Vec<Route>,
}

/// Which fillings of a family a walk plays.
pub enum Fillings {
    Every,
    /// The first ones of the family's order, as many as given.
    TheFirst(usize),
}

/// What a walk plays: each of `lines` over each of `fillings`.
pub struct Extent {
    pub fillings: Fillings,
    pub lines: Vec<Line>,
}

/// The first mismatch a walk met of each check it failed.
#[derive(Debug)]
pub struct Failures(BTreeMap<Check, Mismatch>);

impl Failures {
    pub fn checks(&self) -> Vec<Check> {
        self.0.keys().copied().collect()
    }
}

impl fmt::Display for Failures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mismatches: Vec<_> = self.0.values().map(Mismatch::to_string).collect();
        write!(f, "{}", mismatches.join("\n\n"))
    }
}

/// One case of a walk.
struct Case<'a> {
    family: &'a Family,
    kind: KindOfFamily,
    filling: &'a Filling,
    on_trial: &'a OnTrial,
    problems: Problems,
    candidates: &'a [Candidate],
    reading: Reading,
    opener: Opener,
    route: Route,
}

impl Case<'_> {
    fn reads(&self) -> Vec<ModelPath> {
        self.reading.of(&self.family.reads)
    }

    fn designed<'b>(&'b self, reads: &'b [ModelPath]) -> Designed<'b> {
        Designed {
            filling: self.filling,
            on_trial: self.on_trial,
            candidates: self.candidates,
            reads,
        }
    }
}

impl fmt::Display for Case<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let family = self.family;
        writeln!(
            f,
            "design family: {}, as {}",
            family.name,
            self.kind.in_words()
        )?;
        writeln!(f, "filling: {}", family.template.described(self.filling))?;
        writeln!(f, "the design: the root scope r over \"r.m\", holding")?;
        let reads = self.reads();
        for member in family.members(self.kind, &self.designed(&reads)) {
            writeln!(f, "  {} = {}", member.name, member.words)?;
        }
        let on_trial: Vec<_> = self
            .on_trial
            .iter()
            .map(|at| family.slots[*at].name)
            .collect();
        writeln!(
            f,
            "on trial: {}; the problem, {}:",
            on_trial.join(", "),
            self.problems.in_words()
        )?;
        for (at, candidate) in self.candidates.iter().enumerate() {
            let parts = on_trial.iter().zip(candidate).map(|(slot, part)| {
                let value = match part {
                    Part::Int(value) => value.to_string(),
                    Part::Flag(value) => value.to_string(),
                };
                format!("{slot} = {value}")
            });
            writeln!(f, "  trial {at}: {}", parts.collect::<Vec<_>>().join(", "))?;
        }
        writeln!(
            f,
            "the opener: {}, reading {}",
            self.opener.in_words(),
            self.reading.in_words(&family.reads)
        )?;
        write!(f, "the route, {}:", self.route.in_words())?;
        for (at, call) in self.route.script(&self.kind.opener()).iter().enumerate() {
            write!(f, "\n  {}. {}", at + 1, call.in_words())?;
        }
        Ok(())
    }
}

/// Prints its case where the core panics while the case runs.
struct PrintedIfPanicking<'a>(&'a Case<'a>);

impl Drop for PrintedIfPanicking<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("panicked in a case of the trial-truth walk:\n{}", self.0);
        }
    }
}

struct Walk<'a> {
    family: &'a Family,
    kind: KindOfFamily,
    core_under_test: &'a dyn Fn(Opener) -> Core,
    reached: Reached,
    failures: BTreeMap<Check, Mismatch>,
}

impl Walk<'_> {
    fn failed(&mut self, fault: Fault, case: &Case) {
        let kind = self.kind;
        self.failures
            .entry(fault.check)
            .or_insert_with(|| Mismatch::new(fault, kind, case.to_string()));
    }

    /// Plays and judges `case`: how many bodies the core under test ran
    /// for it, none where the opener told no log to judge.
    fn case(&mut self, case: &Case, oracles: &mut Oracles) -> Option<u64> {
        let _printed = PrintedIfPanicking(case);
        let reads = case.reads();
        let design = self.family.design(self.kind, &case.designed(&reads));
        let opener = self.kind.opener();
        let core = (self.core_under_test)(case.opener);
        self.reached.add(Count::RunsOfTheCoreUnderTest, 1);
        let told = match play(&case.route.script(&opener), core, to_core(&design)) {
            Ok(told) => told,
            Err(broken) => {
                let shown = Shown::Broken(broken);
                self.failed(
                    Fault {
                        check: Check::Always,
                        shown,
                    },
                    case,
                );
                return None;
            }
        };
        let unknowns = self.family.unknowns(case.on_trial);
        let truth = oracles.truth(&design, &opener, &unknowns, case.candidates);
        let told_at_opener = told.first(&opener).expect("a route asks for the opener");
        let log = match log_of(told_at_opener, &truth) {
            Ok(log) => log,
            Err(fault) => {
                self.failed(fault, case);
                return None;
            }
        };
        let bound = (self.family.k1_bound)(case.filling, case.on_trial);
        for fault in judge(&log, &truth, bound) {
            self.failed(fault, case);
        }
        self.reached.case(&log, &truth, case.candidates);
        Some(told.body_runs)
    }

    /// Plays every case of `extent` over `filling`.
    fn filling(&mut self, filling: &Filling, extent: &Extent) {
        let mut oracles = Oracles::new(self.kind.oracle_core(), &self.family.reads);
        for on_trial in on_trial(self.family.slots.len()) {
            let outcomes: Vec<&[Part]> = on_trial
                .iter()
                .map(|at| self.kind.outcomes(&self.family.slots[*at]))
                .collect();
            let domain = domain(&outcomes);
            for line in &extent.lines {
                self.line(filling, &on_trial, &domain, line, &mut oracles);
            }
        }
        self.reached.add(Count::RunsOfAnOracleCore, oracles.runs());
    }

    fn line(
        &mut self,
        filling: &Filling,
        on_trial: &OnTrial,
        domain: &[Candidate],
        line: &Line,
        oracles: &mut Oracles,
    ) {
        for reading in &line.readings {
            for route in &line.routes {
                let mut bodies = BTreeMap::new();
                for problems in &line.problems {
                    for candidates in problems.of(domain) {
                        let case = Case {
                            family: self.family,
                            kind: self.kind,
                            filling,
                            on_trial,
                            problems: *problems,
                            candidates: &candidates,
                            reading: *reading,
                            opener: line.opener,
                            route: *route,
                        };
                        if let Some(runs) = self.case(&case, oracles) {
                            bodies.insert(*problems, runs);
                        }
                    }
                }
                let (once, twice) = (Problems::InOrder, Problems::Doubled);
                if let (Some(once), Some(twice)) = (bodies.get(&once), bodies.get(&twice)) {
                    let no_more = u64::from(twice <= once);
                    self.reached
                        .add(Count::TwiceRanNoMoreBodiesThanOnce, no_more);
                }
            }
        }
    }
}

/// Walks `family` as `kind` over every combination `extent` names, each
/// case on a core `core_under_test` builds for its opener: what the walk
/// reached, or the first mismatch of each check it failed.
pub fn walk(
    family: &Family,
    kind: KindOfFamily,
    extent: &Extent,
    core_under_test: &dyn Fn(Opener) -> Core,
) -> Result<Reached, Failures> {
    let mut walk = Walk {
        family,
        kind,
        core_under_test,
        reached: Reached::default(),
        failures: BTreeMap::new(),
    };
    let fillings = family.template.fillings();
    let played = match extent.fillings {
        Fillings::Every => fillings.len(),
        Fillings::TheFirst(count) => count.min(fillings.len()),
    };
    for filling in &fillings[..played] {
        walk.filling(filling, extent);
    }
    match walk.failures.is_empty() {
        true => Ok(walk.reached),
        false => Err(Failures(walk.failures)),
    }
}
