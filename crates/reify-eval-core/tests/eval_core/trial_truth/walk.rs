//! The walk: every combination an extent names over one family as one
//! kind of family. Each case is a design of the family, an opener, the
//! reads that decide, a problem, an order of reads and a route: the route
//! is played on a core under test, what the opener told is judged against
//! the truth of the design, and what the case reached is counted. Which
//! combinations are played is data of the extent and of the family. The
//! first mismatch of each check is kept and the walk goes on, so that a
//! failure shows every check it fails.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::Core;

use crate::sequences::design::{Inputs, ModelPath, Part, to_core};

use super::judge::{judge, lined_up, not_lined_up};
use super::mismatch::{Check, Fault, Mismatch, Shown};
use super::openers::Opener;
use super::oracle::{Asked, Oracles};
use super::problem::{Candidate, Problems, SetsOnTrial, domain};
use super::reached::{Count, Reached};
use super::reading::Reading;
use super::route::{Route, play};
use super::solve_judge::{self, Solve};
use super::template::{Designed, Family, Filling, Fillings, KindOfFamily, OnTrial, OpenerDeclared};

/// One way a line plays a domain: its problems, each read in one order,
/// on one route.
#[derive(Debug, Clone, Copy)]
pub struct Play {
    pub problems: Problems,
    pub reading: Reading,
    pub route: Route,
}

impl Play {
    /// Each of `problems` read in each of `readings`, on the cold route.
    pub fn cold(problems: &[Problems], readings: &[Reading]) -> Vec<Play> {
        let each = problems.iter().flat_map(|problems| {
            readings.iter().map(|reading| Play {
                problems: *problems,
                reading: *reading,
                route: Route::Cold,
            })
        });
        each.collect()
    }
}

/// Which of a family's deciding lists a line plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deciding {
    /// None: the opener decides nothing.
    Nothing,
    TheFirst,
    AllButTheFirst,
    Every,
}

impl Deciding {
    /// The lists of `family` this plays; one empty list for `Nothing`.
    fn lists(self, family: &Family) -> Vec<&[ModelPath]> {
        let lists = family.deciding.iter().map(Vec::as_slice);
        match self {
            Deciding::Nothing => vec![&[]],
            Deciding::TheFirst => lists.take(1).collect(),
            Deciding::AllButTheFirst => lists.skip(1).collect(),
            Deciding::Every => lists.collect(),
        }
    }
}

/// One line of an extent: with each set of slots on trial `sets` names,
/// for each deciding list `deciding` names, each of `plays` by `opener`.
pub struct Line {
    pub opener: Opener,
    pub sets: SetsOnTrial,
    pub deciding: Deciding,
    pub plays: Vec<Play>,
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
    /// The first mismatch of each check failed, in the order of checks.
    pub fn mismatches(&self) -> impl Iterator<Item = &Mismatch> {
        self.0.values()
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
    deciding: &'a [ModelPath],
    problems: Problems,
    candidates: &'a [Candidate],
    reading: Reading,
    opener: Opener,
    route: Route,
}

impl Case<'_> {
    /// The opener's reads, in the order it makes them.
    fn reads(&self) -> Vec<ModelPath> {
        let reads = self.opener.reads(&self.family.reads, self.deciding);
        self.reading.of(reads)
    }

    /// The design of the case, its opener declared as `declared` says.
    fn design(&self, declared: OpenerDeclared) -> Inputs {
        let reads = self.reads();
        self.family
            .design(self.kind, &self.designed(&reads, declared))
    }

    fn designed<'b>(&'b self, reads: &'b [ModelPath], declared: OpenerDeclared) -> Designed<'b> {
        Designed {
            filling: self.filling,
            on_trial: self.on_trial,
            candidates: self.candidates,
            reads,
            deciding: self.deciding,
            declared,
        }
    }

    /// The paths the host asks after the opener.
    fn afterwards(&self) -> Vec<ModelPath> {
        self.kind.asked_after_the_opener(&self.family.reads)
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
        let designed = self.designed(&reads, OpenerDeclared::AsItsKind);
        for member in family.members(self.kind, &designed) {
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
        let opener_reads = self.opener.reads(&family.reads, self.deciding);
        writeln!(
            f,
            "the opener: {}, reading {}",
            self.opener.in_words(),
            self.reading.in_words(opener_reads)
        )?;
        if !self.deciding.is_empty() {
            let deciding: Vec<_> = self.deciding.iter().map(super::template::shown).collect();
            writeln!(f, "what decides: {}", deciding.join(", "))?;
        }
        write!(f, "the route, {}:", self.route.in_words())?;
        let script = self.route.script(&self.kind.opener(), &self.afterwards());
        for (at, call) in script.iter().enumerate() {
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
    /// for it, none where the opener told nothing to judge.
    fn case(&mut self, case: &Case, oracles: &mut Oracles) -> Option<u64> {
        let _printed = PrintedIfPanicking(case);
        let design = case.design(OpenerDeclared::AsItsKind);
        let interpreted = case.design(case.opener.declared_for_the_reference());
        let opener = self.kind.opener();
        let core = (self.core_under_test)(case.opener);
        self.reached.add(Count::RunsOfTheCoreUnderTest, 1);
        let script = case.route.script(&opener, &case.afterwards());
        let told = match play(&script, core, to_core(&design)) {
            Ok(told) => told,
            Err(broken) => {
                let shown = Shown::Broken(broken);
                let check = Check::Always;
                self.failed(Fault { check, shown }, case);
                return None;
            }
        };
        let unknowns = self.family.unknowns(case.on_trial);
        let surrounding = case
            .opener
            .surrounding(unknowns.clone(), case.candidates, case.deciding);
        let truth = oracles.truth(Asked {
            design: &design,
            interpreted: &interpreted,
            opener: &opener,
            unknowns: &unknowns,
            candidates: case.candidates,
            surrounding,
        });
        let told_at_opener = told.first(&opener).expect("a route asks for the opener");
        let opened = match case.opener.told(told_at_opener, case.candidates) {
            Ok(opened) => opened,
            Err(sight) => {
                self.failed(not_lined_up(format!("{sight:?}"), &truth), case);
                return None;
            }
        };
        let log = match opened.log.map(|log| lined_up(log, &truth)).transpose() {
            Ok(log) => log,
            Err(fault) => {
                self.failed(fault, case);
                return None;
            }
        };
        self.reached.add(Count::Cases, 1);
        if let Some(log) = &log {
            let bound = (self.family.k1_bound)(case.filling, case.on_trial);
            for fault in judge(log, &truth, bound) {
                self.failed(fault, case);
            }
            self.reached.log(log, &truth, case.candidates);
        }
        if let Some(decision) = &opened.decision {
            let solve = Solve {
                decision,
                deciding: case.deciding,
                candidates: case.candidates.len(),
                log: log.as_ref(),
            };
            let judged = solve_judge::judge(&solve, &truth, &told);
            self.reached.solve(decision, case.candidates.len(), &judged);
            for fault in judged.faults {
                self.failed(fault, case);
            }
        }
        Some(told.body_runs)
    }

    /// Plays every line of `extent` over `filling`, one oracle per opener.
    fn filling(&mut self, filling: &Filling, extent: &Extent) {
        let family = self.family;
        let mut oracles: BTreeMap<Opener, Oracles> = BTreeMap::new();
        for line in &extent.lines {
            let opener = line.opener;
            let oracles = oracles
                .entry(opener)
                .or_insert_with(|| Oracles::new(opener.oracle_core(), &family.reads));
            self.line(filling, line, oracles);
        }
        let runs = oracles.values().map(Oracles::runs).sum();
        self.reached.add(Count::RunsOfAnOracleCore, runs);
    }

    fn line(&mut self, filling: &Filling, line: &Line, oracles: &mut Oracles) {
        let family = self.family;
        for on_trial in line.sets.of(family.slots.len()) {
            let outcomes: Vec<Vec<Part>> = on_trial
                .iter()
                .map(|at| self.kind.outcomes(&family.slots[*at]))
                .collect();
            let outcomes: Vec<&[Part]> = outcomes.iter().map(Vec::as_slice).collect();
            let domain = domain(&outcomes);
            for deciding in line.deciding.lists(family) {
                let mut bodies = BTreeMap::new();
                for play in &line.plays {
                    for candidates in play.problems.of(&domain) {
                        let case = Case {
                            family,
                            kind: self.kind,
                            filling,
                            on_trial: &on_trial,
                            deciding,
                            problems: play.problems,
                            candidates: &candidates,
                            reading: play.reading,
                            opener: line.opener,
                            route: play.route,
                        };
                        if let Some(runs) = self.case(&case, oracles) {
                            bodies.insert((play.reading, play.route, play.problems), runs);
                        }
                    }
                }
                self.twice_against_once(&bodies);
            }
        }
    }

    /// Counts each reading and route on which the problem with each
    /// candidate twice ran no more bodies than the problem in order.
    fn twice_against_once(&mut self, bodies: &BTreeMap<(Reading, Route, Problems), u64>) {
        let once = bodies
            .iter()
            .filter(|((_, _, problems), _)| *problems == Problems::InOrder);
        for ((reading, route, _), once) in once {
            if let Some(twice) = bodies.get(&(*reading, *route, Problems::Doubled)) {
                let no_more = u64::from(twice <= once);
                self.reached
                    .add(Count::TwiceRanNoMoreBodiesThanOnce, no_more);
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
    for filling in &family.fillings(extent.fillings) {
        walk.filling(filling, extent);
    }
    match walk.failures.is_empty() {
        true => Ok(walk.reached),
        false => Err(Failures(walk.failures)),
    }
}
