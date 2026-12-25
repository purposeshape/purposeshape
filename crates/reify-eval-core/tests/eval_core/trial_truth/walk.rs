//! The walk: every combination an extent names over one family as one
//! kind of family. Each case is a design of the family, an opener, the
//! reads that decide, a problem, an order of reads, a walk of them through
//! the views, and a route: the route is played on a core under test, each
//! answer the opener told is judged against the truth of the snapshot it
//! was told on, and what the case reached is counted. Which combinations
//! are played is data of the extent and of the family. The first mismatch
//! of each check is kept and the walk goes on, so that a failure shows
//! every check it fails.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::{Core, Erased, Outcome};

use crate::sequences::design::{Bind, Inputs, ModelPath, Part};

use super::judge::{judge, lined_up, not_lined_up, traced};
use super::mismatch::{Check, Failures, Fault, Mismatch, Shown};
use super::openers::Opener;
use super::oracle::{Asked, Oracles};
use super::problem::{Candidate, Problems, SetsOnTrial, domain};
use super::reached::{Count, Reached};
use super::reading::{Reading, Views};
use super::route::{AskTold, Asks, HostCall, Route, Start, Told, play, route_in_words};
use super::solve_judge::{self, Solve};
use super::template::{
    Designed, Family, Filling, Fillings, KindOfFamily, OnTrial, OpenerDeclared, Outcomes,
};

/// One way a line plays a domain: its problems, each read in one order,
/// walked through the views one way, on one route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Play {
    pub problems: Problems,
    pub reading: Reading,
    pub views: Views,
    pub route: Route,
}

impl Play {
    /// Each of `problems` read in each of `readings`, one view at a time,
    /// on the cold route.
    pub fn cold(problems: &[Problems], readings: &[Reading]) -> Vec<Play> {
        Play::each(problems, readings, Views::OneAtATime, &[Route::Cold])
    }

    /// Each of `problems` read in each of `readings`, with views held
    /// together, on the cold route.
    pub fn views_held(problems: &[Problems], readings: &[Reading]) -> Vec<Play> {
        Play::each(problems, readings, Views::HeldTogether, &[Route::Cold])
    }

    /// Each of `problems` read in each of `readings`, `views`, on each of
    /// `routes`.
    pub fn each(
        problems: &[Problems],
        readings: &[Reading],
        views: Views,
        routes: &[Route],
    ) -> Vec<Play> {
        let each = problems.iter().flat_map(|problems| {
            readings.iter().flat_map(move |reading| {
                routes.iter().map(move |route| Play {
                    problems: *problems,
                    reading: *reading,
                    views,
                    route: *route,
                })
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

/// Which of the extent's fillings a line plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfTheFillings {
    Every,
    /// Those the family names its smallest (`Family::smallest`).
    TheSmallest,
    /// Those the family does not name its smallest.
    TheRest,
}

impl OfTheFillings {
    /// Whether a line over these plays a filling, the family's smallest
    /// where `smallest`.
    fn plays(self, smallest: bool) -> bool {
        match self {
            OfTheFillings::Every => true,
            OfTheFillings::TheSmallest => smallest,
            OfTheFillings::TheRest => !smallest,
        }
    }
}

/// One line of an extent: over the fillings `fillings` names, with each
/// set of slots on trial `sets` names, for each deciding list `deciding`
/// names, each of `plays` by `opener`.
pub struct Line {
    pub opener: Opener,
    pub fillings: OfTheFillings,
    pub sets: SetsOnTrial,
    pub deciding: Deciding,
    pub plays: Vec<Play>,
}

/// What a walk plays: each of `lines` over each of `fillings`, each slot
/// on trial supposed each of the outcomes `outcomes` names.
pub struct Extent {
    pub fillings: Fillings,
    pub outcomes: Outcomes,
    pub lines: Vec<Line>,
}

/// The domain of the slots `on_trial` of `family` as `kind`: the cross
/// product of the outcomes `outcomes` names of each.
fn domain_on_trial(
    family: &Family,
    kind: KindOfFamily,
    on_trial: &OnTrial,
    outcomes: Outcomes,
) -> Vec<Candidate> {
    let outcomes: Vec<Vec<Part>> = on_trial
        .iter()
        .map(|at| kind.outcomes(&family.slots[*at], outcomes))
        .collect();
    let outcomes: Vec<&[Part]> = outcomes.iter().map(Vec::as_slice).collect();
    domain(&outcomes)
}

/// One case of a walk.
struct Case<'a> {
    family: &'a Family,
    kind: KindOfFamily,
    filling: &'a Filling,
    on_trial: &'a OnTrial,
    deciding: &'a [ModelPath],
    candidates: &'a [Candidate],
    opener: Opener,
    play: Play,
}

impl Case<'_> {
    /// The opener's reads, in the order it makes them.
    fn reads(&self) -> Vec<ModelPath> {
        let reads = self.opener.reads(&self.family.reads, self.deciding);
        self.play.reading.of(reads)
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

    /// The host calls of the case's route.
    fn script(&self) -> Vec<HostCall> {
        let input = |input| self.family.int_input(input, self.on_trial);
        let asks = Asks {
            opener: &self.family.opener(self.kind),
            q: &self.family.reads,
            cold_asks_q: self.kind.cold_asks_q(),
            input: &input,
        };
        self.play.route.script(&asks)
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
        writeln!(f, "the design S: the root scope r over \"r.m\", holding")?;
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
            self.play.problems.in_words()
        )?;
        for (at, candidate) in self.candidates.iter().enumerate() {
            let parts = on_trial.iter().zip(candidate).map(|(slot, part)| {
                let value = match part {
                    Part::Int(value) => value.to_string(),
                    Part::Flag(value) => value.to_string(),
                    Part::Absent => String::from("absent"),
                    Part::Unassigned => String::from("the failure unassigned"),
                };
                format!("{slot} = {value}")
            });
            writeln!(f, "  trial {at}: {}", parts.collect::<Vec<_>>().join(", "))?;
        }
        let opener_reads = self.opener.reads(&family.reads, self.deciding);
        writeln!(
            f,
            "the opener: {}, reading {}; {}",
            self.opener.in_words(),
            self.play.reading.in_words(opener_reads),
            self.play.views.in_words()
        )?;
        if !self.deciding.is_empty() {
            let deciding: Vec<_> = self.deciding.iter().map(super::template::shown).collect();
            writeln!(f, "what decides: {}", deciding.join(", "))?;
        }
        write!(f, "{}", route_in_words(self.play.route, &self.script()))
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

/// One case's designs, and what its route told the host.
struct Played<'a> {
    case: &'a Case<'a>,
    design: Inputs,
    interpreted: Inputs,
    told: Told,
}

struct Walk<'a> {
    family: &'a Family,
    kind: KindOfFamily,
    core_under_test: &'a dyn Fn(Opener, Views) -> Core,
    reached: Reached,
    failures: Failures,
}

impl Walk<'_> {
    /// Keeps `fault` of `case`, where its check has failed nowhere before;
    /// `ask`, where given, is the ask whose answer was judged.
    fn failed(&mut self, fault: Fault, case: &Case, ask: Option<&AskTold>) {
        let kind = self.kind;
        self.failures.keep(fault, |fault| {
            let judged = ask.map_or_else(String::new, |ask| {
                format!(
                    "\njudged: what host call {} was told, on {}",
                    ask.call,
                    ask.on.in_words()
                )
            });
            Mismatch::new(fault, kind, format!("{case}{judged}"))
        });
    }

    /// Plays and judges `case`: how many bodies the core under test ran
    /// for it, none where the opener told something not to judge.
    fn case(&mut self, case: &Case, oracles: &mut Oracles) -> Option<u64> {
        let _printed = PrintedIfPanicking(case);
        let design = case.design(OpenerDeclared::AsItsKind);
        let interpreted = case.design(case.opener.declared_for_the_reference());
        let core = (self.core_under_test)(case.opener, case.play.views);
        self.reached.add(Count::RunsOfTheCoreUnderTest, 1);
        let told = match play(&case.script(), core, Start::of(&design), case.opener.kind()) {
            Ok(told) => told,
            Err(broken) => {
                let shown = Shown::Broken(broken);
                let check = Check::Always;
                self.failed(Fault { check, shown }, case, None);
                return None;
            }
        };
        let played = Played {
            case,
            design,
            interpreted,
            told,
        };
        let opener = self.family.opener(self.kind);
        let mut every_judged = true;
        for (ask, outcome) in played.told.of(&opener) {
            every_judged &= self.answer(&played, ask, outcome, oracles);
        }
        if !every_judged {
            return None;
        }
        self.reached.add(Count::Cases, 1);
        Some(played.told.body_runs)
    }

    /// Judges what `ask` was told at the opener, `outcome`, against the
    /// truth of the snapshot it was on: whether it was the opener's answer
    /// over the trials, to judge.
    fn answer(
        &mut self,
        played: &Played,
        ask: &AskTold,
        outcome: &Outcome<Erased>,
        oracles: &mut Oracles,
    ) -> bool {
        let case = played.case;
        let unknowns = self.family.unknowns(case.on_trial);
        let surrounding = case
            .opener
            .surrounding(unknowns.clone(), case.candidates, case.deciding);
        let opener = self.family.opener(self.kind);
        let truth = oracles.truth(Asked {
            design: &played.design,
            interpreted: &played.interpreted,
            on: &ask.on,
            opener: &opener,
            unknowns: &unknowns,
            candidates: case.candidates,
            surrounding,
        });
        let opened = match case.opener.told(outcome, case.candidates) {
            Ok(opened) => opened,
            Err(sight) => {
                self.failed(not_lined_up(format!("{sight:?}"), &truth), case, Some(ask));
                return false;
            }
        };
        let log = match opened.log.map(|log| lined_up(log, &truth)).transpose() {
            Ok(log) => log,
            Err(fault) => {
                self.failed(fault, case, Some(ask));
                return false;
            }
        };
        self.reached.held(ask);
        if let Some(log) = &log {
            let family = self.family;
            let bounds: Vec<_> = case
                .candidates
                .iter()
                .map(|candidate| (family.k1_bound)(case.filling, case.on_trial, candidate))
                .collect();
            for fault in judge(log, &truth, &bounds) {
                self.failed(fault, case, Some(ask));
            }
            let another_type: Vec<bool> = case
                .candidates
                .iter()
                .map(|candidate| family.supposes_another_type(self.kind, case.on_trial, candidate))
                .collect();
            let first_read = case.reads().first().map(|read| family.opener_names(read));
            let first_read_passed = matches!(first_read, Some(Bind::Passed(_)));
            self.reached
                .log(log, &truth, &another_type, first_read_passed);
        }
        let real = played.told.real_design(&ask.on, &self.family.reads);
        if let (KindOfFamily::Probe, Some(real)) = (self.kind, &real) {
            self.reached
                .add(Count::ComparedForNoTrace, real.len() as u64);
            if let Some(fault) = traced(real, &truth) {
                self.failed(fault, case, Some(ask));
            }
        }
        if let Some(decision) = &opened.decision {
            let solve = Solve {
                decision,
                deciding: case.deciding,
                candidates: case.candidates.len(),
                log: log.as_ref(),
            };
            let judged = solve_judge::judge(&solve, &truth, real.as_ref());
            self.reached.solve(decision, case.candidates.len(), &judged);
            for fault in judged.faults {
                self.failed(fault, case, Some(ask));
            }
        }
        true
    }

    /// Plays every line of `extent` over `filling`, one oracle per opener.
    fn filling(&mut self, filling: &Filling, extent: &Extent) {
        let family = self.family;
        let mut oracles: BTreeMap<Opener, Oracles> = BTreeMap::new();
        let smallest = (family.smallest)(filling);
        for line in &extent.lines {
            if !line.fillings.plays(smallest) {
                continue;
            }
            let opener = line.opener;
            let oracles = oracles
                .entry(opener)
                .or_insert_with(|| Oracles::new(opener.oracle_core(), &family.reads));
            self.line(filling, line, extent.outcomes, oracles);
        }
        let runs = oracles.values().map(Oracles::runs).sum();
        self.reached.add(Count::RunsOfAnOracleCore, runs);
    }

    fn line(&mut self, filling: &Filling, line: &Line, outcomes: Outcomes, oracles: &mut Oracles) {
        let family = self.family;
        for on_trial in line.sets.of(&family.slots_put_on_trial(self.kind)) {
            let domain = domain_on_trial(family, self.kind, &on_trial, outcomes);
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
                            candidates: &candidates,
                            opener: line.opener,
                            play: *play,
                        };
                        if let Some(runs) = self.case(&case, oracles) {
                            bodies.insert(*play, runs);
                        }
                    }
                }
                self.twice_against_once(&bodies);
            }
        }
    }

    /// Counts each play on which the problem with each candidate twice ran
    /// no more bodies than the problem in order.
    fn twice_against_once(&mut self, bodies: &BTreeMap<Play, u64>) {
        let once = bodies
            .iter()
            .filter(|(play, _)| play.problems == Problems::InOrder);
        for (play, once) in once {
            let doubled = Play {
                problems: Problems::Doubled,
                ..*play
            };
            if let Some(twice) = bodies.get(&doubled) {
                let no_more = u64::from(twice <= once);
                self.reached
                    .add(Count::TwiceRanNoMoreBodiesThanOnce, no_more);
            }
        }
    }
}

/// Walks `family` as `kind` over every combination `extent` names, each
/// case on a core `core_under_test` builds for its opener and its walk of
/// reads: what the walk reached, or the first mismatch of each check it
/// failed.
pub fn walk(
    family: &Family,
    kind: KindOfFamily,
    extent: &Extent,
    core_under_test: &dyn Fn(Opener, Views) -> Core,
) -> Result<Reached, Failures> {
    let mut walk = Walk {
        family,
        kind,
        core_under_test,
        reached: Reached::default(),
        failures: Failures::default(),
    };
    for filling in &family.fillings(extent.fillings) {
        walk.filling(filling, extent);
    }
    walk.failures.or_reached(walk.reached)
}

/// How many cases `walk` plays of `family` as `kind` over `extent`,
/// counted without playing them.
pub fn cases(family: &Family, kind: KindOfFamily, extent: &Extent) -> usize {
    let slots = family.slots_put_on_trial(kind);
    let mut cases = 0;
    for filling in &family.fillings(extent.fillings) {
        let smallest = (family.smallest)(filling);
        for line in &extent.lines {
            if !line.fillings.plays(smallest) {
                continue;
            }
            let lists = line.deciding.lists(family).len();
            for on_trial in line.sets.of(&slots) {
                let domain = domain_on_trial(family, kind, &on_trial, extent.outcomes);
                let plays = line.plays.iter();
                let problems: usize = plays.map(|play| play.problems.of(&domain).len()).sum();
                cases += lists * problems;
            }
        }
    }
    cases
}

mod tests {
    use super::{Deciding, Extent, Line, OfTheFillings, Play, cases, walk};
    use crate::trial_truth::families::cells::cells_over_the_unknowns;
    use crate::trial_truth::openers::Opener;
    use crate::trial_truth::problem::{Problems, SetsOnTrial};
    use crate::trial_truth::reached::Count;
    use crate::trial_truth::reading::{Reading, Views};
    use crate::trial_truth::route::Route;
    use crate::trial_truth::template::{Family, Fillings, KindOfFamily, Outcomes};

    /// Over the first six fillings of `family`: each single slot on trial,
    /// each candidate alone, read in order, cold, by `first`, deciding by
    /// `first_deciding`; over the others than the smallest, the same with
    /// the problem reversed read twice; and over the smallest, every set on
    /// trial, the problem doubled, read in order and reversed, cold and
    /// after Q, by `smallest`, deciding by `smallest_deciding`.
    fn a_small_extent(
        (first, first_deciding): (Opener, Deciding),
        (smallest, smallest_deciding): (Opener, Deciding),
    ) -> Extent {
        let doubled = Play::each(
            &[Problems::Doubled],
            &[Reading::InOrder, Reading::Reversed],
            Views::OneAtATime,
            &[Route::Cold, Route::AfterTheRest],
        );
        Extent {
            fillings: Fillings::TheFirst(6),
            outcomes: Outcomes::TheGates,
            lines: vec![
                Line {
                    opener: first,
                    fillings: OfTheFillings::Every,
                    sets: SetsOnTrial::Singles,
                    deciding: first_deciding,
                    plays: Play::cold(&[Problems::Alone], &[Reading::InOrder]),
                },
                Line {
                    opener: first,
                    fillings: OfTheFillings::TheRest,
                    sets: SetsOnTrial::Singles,
                    deciding: first_deciding,
                    plays: Play::cold(&[Problems::Reversed], &[Reading::Twice]),
                },
                Line {
                    opener: smallest,
                    fillings: OfTheFillings::TheSmallest,
                    sets: SetsOnTrial::SinglesAndPairs,
                    deciding: smallest_deciding,
                    plays: doubled,
                },
            ],
        }
    }

    fn played(family: &Family, kind: KindOfFamily, extent: &Extent) -> u64 {
        let walked = walk(family, kind, extent, &Opener::core);
        let reached = walked.unwrap_or_else(|failures| panic!("{failures}"));
        reached.of(Count::Cases)
    }

    #[test]
    fn the_cases_an_extent_counts_are_the_cases_its_walk_plays() {
        let family = cells_over_the_unknowns();
        let fillings = family.fillings(Fillings::TheFirst(6));
        let smallest = fillings.iter().filter(|filling| (family.smallest)(filling));
        let smallest = smallest.count();
        assert!(
            smallest > 0 && smallest < fillings.len(),
            "the fillings mix the smallest and others: {smallest} of {} smallest",
            fillings.len()
        );
        let probe = a_small_extent(
            (Opener::Probe, Deciding::Nothing),
            (Opener::Probe, Deciding::Nothing),
        );
        let solve = a_small_extent(
            (Opener::ReadingSolve, Deciding::TheFirst),
            (Opener::ToySolve, Deciding::Every),
        );
        for (kind, extent) in [(KindOfFamily::Probe, probe), (KindOfFamily::Solve, solve)] {
            let counted = cases(&family, kind, &extent) as u64;
            let played = played(&family, kind, &extent);
            assert!(played > 0, "{}: the walk played no case", kind.in_words());
            assert_eq!(
                counted,
                played,
                "{}: counted against played",
                kind.in_words()
            );
        }
    }
}
