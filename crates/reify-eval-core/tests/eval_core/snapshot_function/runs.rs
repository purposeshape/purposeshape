//! The run checks over one session whose runs are logged: rules R0 to R7
//! of `family::Rule`, that no work is done that a fresh evaluation would
//! not do, and none twice. Each is asserted on the families that say so
//! and counted on the others. What they are and why:
//! .claude/skills/eval-core-no-extra-work/SKILL.md.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{Kind, KindId, Turn};

use super::driver::{Counts, Driver, HeldDemand, Index, Played, Told, kinds_counted};
use super::family::{Asks, EditId, Family, Rule, SnapshotNo};
use super::fresh::{Answered, Fresh, HeldPair, held_by, on_store, pair_of};
use super::judge::{Fault, QuietWork};
use super::meaning::Meaning;
use super::moves::{Move, On, RequestNo, Step, in_words};
use super::reached::{Count, Reached};
use crate::sequences::design::ModelPath;
use crate::toy::{self, Cell, Shape, Solve};

/// What a walk keeps across its sessions for the run checks: what fresh
/// cores file, and the held demands R0 has judged.
#[derive(Default)]
pub struct Oracle {
    fresh: Fresh,
    calibrated: BTreeSet<HeldPair>,
}

/// One kind's bodies, at a moment of a logged session.
#[derive(Debug, Clone, Copy)]
struct KindRuns {
    started: u64,
    completed: u64,
    alive: u64,
    dropped: u64,
}

impl KindRuns {
    fn of(counts: &Counts, kind: KindId) -> Self {
        let runs = counts.runs.as_ref().expect("a judged session is logged");
        let (started, logged) = (counts.work.runs_of(kind), runs.of(kind));
        // Dropped is started less completed less alive, which counts a
        // body dropped before its first poll too; the log's own does not.
        let dropped = started - logged.completed - logged.alive();
        Self {
            started,
            completed: logged.completed,
            alive: logged.alive(),
            dropped,
        }
    }
}

/// One session's run checks, given each step as it is played and called
/// at the rest that opens the closing probe.
pub struct RunsCheck {
    /// Whether a step so far took demand away: an `End`, a `Replace`, a
    /// `Forget`, or a request the core ended for its budget.
    caused: bool,
    /// Whether the core was quiet after the last step (R5).
    quiet: bool,
    /// Whether the host knew the core idle after the last step.
    known_idle: bool,
    /// Whether, after the last step, the core was known idle and each live
    /// request had been told all it demands.
    settled: bool,
    /// Each snapshot whose index inherited and has since reached an idle
    /// rest while a request was live on it.
    confirmed: BTreeSet<SnapshotNo>,
    /// The paths told on each snapshot.
    told_on: BTreeMap<SnapshotNo, BTreeSet<ModelPath>>,
    /// An `Open` R7 judges at the run that follows it at once.
    solve_asked: Option<SolveAsked>,
    /// An `Open` from idle that made an index that did not inherit, until
    /// the next step.
    uninherited: Option<Uninherited>,
    need: Need,
    /// Pairs of requests, each with a path untold, live after a step that
    /// left sections running.
    two_demands: BTreeSet<[HeldDemand; 2]>,
    /// `Open`s that inherited from a source that itself inherited.
    ticks_from_an_inheriting_source: u64,
}

impl Default for RunsCheck {
    fn default() -> Self {
        Self {
            caused: false,
            quiet: true,
            known_idle: true,
            settled: true,
            confirmed: BTreeSet::new(),
            told_on: BTreeMap::new(),
            solve_asked: None,
            uninherited: None,
            need: Need::default(),
            two_demands: BTreeSet::new(),
            ticks_from_an_inheriting_source: 0,
        }
    }
}

/// An `Open` from settled that asked a solve's path again on a snapshot
/// an edit made: the solve bodies the family says start, and the body runs
/// before it.
struct SolveAsked {
    edit: EditId,
    said: u64,
    before: toy::Work,
}

/// An `Open` from idle on an index that did not inherit: its request, and
/// the body runs before it.
struct Uninherited {
    request: RequestNo,
    before: toy::Work,
}

/// The stretches of need of each box (R6), by volume.
#[derive(Default)]
struct Need {
    /// Each live request's demand as it was held at the session's most
    /// recent turn, wait or run, unless replaced since.
    held_at_turn: BTreeMap<RequestNo, Asks>,
    open: BTreeSet<i64>,
    opened: BTreeMap<i64, u64>,
}

impl RunsCheck {
    /// Takes in `played`, made on `driver`: R3, R5 and R7, and the
    /// account the rest's rules read.
    pub fn step(
        &mut self,
        played: &Played,
        driver: &Driver,
        meaning: &mut Meaning,
        reached: &mut Reached,
        steps: &[Step],
    ) -> Result<(), Fault> {
        if !driver.logs_runs() {
            return Ok(());
        }
        let mut judging = Judging::new(driver, meaning, reached, steps);
        self.told_on_each(played, driver);
        let cause = is_cause(played);
        self.caused |= cause;
        judging.dropped_for(cause, played);
        judging.lost(played, self.caused)?;
        self.confirmations(played, driver);
        let entered_quiet = self.quiet;
        self.quiet = self.is_quiet(driver);
        judging.quiet(played, entered_quiet, self.quiet)?;
        self.need.follow(played, &mut judging);
        self.two_demands(played, driver);
        let solve_asked = self.solve_asked.take();
        judging.solve_asked_again(solve_asked, played)?;
        self.found_again(played, &mut judging);
        self.opened(played, &mut judging);
        self.known_idle = driver.known_idle();
        self.settled = driver.settled();
        Ok(())
    }

    /// At the rest that opens the closing probe, on `driver`: R0 for each
    /// held demand the walk has not judged, R1, R2, R4 and R6.
    pub fn at_rest_before_the_probe(
        &self,
        driver: &Driver,
        meaning: &mut Meaning,
        oracle: &mut Oracle,
        reached: &mut Reached,
        steps: &[Step],
    ) -> Result<(), Fault> {
        if !driver.logs_runs() {
            return Ok(());
        }
        let mut judging = Judging::new(driver, meaning, reached, steps);
        let held = driver.held_demands();
        let pairs = held_by(driver);
        for (held, pair) in held.iter().zip(&pairs) {
            if oracle.calibrated.insert(pair.clone()) {
                let cold = oracle.fresh.cold(std::slice::from_ref(pair)).clone();
                judging.calibrated(*held, pair, &cold)?;
            }
        }
        let at_rest = Rest {
            counts: driver.counts(),
            filed: driver.filed(),
            fresh: oracle.fresh.cold(&pairs).clone(),
        };
        judging.each_completion_files(&at_rest)?;
        judging.nothing_past_fresh(&at_rest, &pairs, self.caused)?;
        if !self.caused {
            judging.exactly_the_bodies_needed(&at_rest)?;
            self.exact_session(&at_rest, &mut judging, oracle);
        }
        judging.ran_together(&at_rest);
        self.need.judged(&mut judging)
    }

    /// Notes each path `played` told, on the snapshot of its request.
    fn told_on_each(&mut self, played: &Played, driver: &Driver) {
        for told in &played.told {
            let Told::Answered { request, path, .. } = told else {
                continue;
            };
            let Some(live) = played.live(*request) else {
                continue;
            };
            if let Some(model) = driver.family().demanded(live.asks, path) {
                let told = self.told_on.entry(live.on).or_default();
                told.insert(model.clone());
            }
        }
    }

    /// Follows which inherited indexes have reached an idle rest with a
    /// request live on them, where their confirmation has ended.
    fn confirmations(&mut self, played: &Played, driver: &Driver) {
        if let Some(opened) = played.opened
            && opened.index != Index::Open
        {
            self.confirmed.remove(&opened.on);
        }
        if played.leaves_idle() {
            self.confirmed.extend(driver.live().map(|live| live.on));
        }
    }

    /// Whether the core is quiet (R5): every live request told all it
    /// demands, each on a snapshot whose index did not inherit or has
    /// since reached an idle rest with a request live on it.
    fn is_quiet(&self, driver: &Driver) -> bool {
        let mut live = driver.live();
        live.all(|live| {
            let confirmed =
                driver.inherited(live.on).is_none() || self.confirmed.contains(&live.on);
            driver.answered_in_full(live.request) && confirmed
        })
    }

    /// Notes each pair of requests, each with a path untold, live after a
    /// step that left sections running, while no cause has occurred.
    fn two_demands(&mut self, played: &Played, driver: &Driver) {
        let running = matches!(played.turned, Some(Turn::SectionsRunning(_)));
        if self.caused || !running {
            return;
        }
        let untold = driver
            .live()
            .filter(|live| !driver.answered_in_full(live.request));
        let held: Vec<HeldDemand> = untold
            .map(|live| HeldDemand {
                on: live.on,
                asks: live.asks,
            })
            .collect();
        for (at, first) in held.iter().enumerate() {
            for second in &held[at + 1..] {
                self.two_demands.insert([*first, *second]);
            }
        }
    }

    /// Counts a run straight after an `Open` from idle that made an index
    /// that did not inherit, in which its request was told a path while no
    /// body of that path's kind started.
    fn found_again(&mut self, played: &Played, judging: &mut Judging) {
        let Some(opened) = self.uninherited.take() else {
            return;
        };
        if played.step != Step::Move(Move::Run) {
            return;
        }
        let (driver, family) = (judging.driver, judging.family);
        let live = driver.request(opened.request);
        let demand = family.paths(live.asks);
        let nodes = judging
            .meaning
            .nodes_answered(driver.inputs(live.on), demand);
        let found = played.told.iter().any(|told| match told {
            Told::Answered { request, path, .. } if *request == opened.request => {
                let model = family.demanded(live.asks, path);
                let kind = model.and_then(|model| nodes.get(model));
                kind.is_some_and(|kind| {
                    played.after.work.runs_of(*kind) == opened.before.runs_of(*kind)
                })
            }
            _ => false,
        });
        judging
            .reached
            .add_if(Count::FoundAgainWithoutInheriting, found);
    }

    /// Notes what an `Open` in `played` starts: R7's judgment at the next
    /// run, a store found again, a tick from an inheriting source.
    fn opened(&mut self, played: &Played, judging: &mut Judging) {
        let (Step::Move(Move::Open { on, .. }), Some(opened)) = (played.step, played.opened) else {
            return;
        };
        let driver = judging.driver;
        if let Some(from) = opened.inherited_from
            && driver.inherited(from).is_some()
        {
            self.ticks_from_an_inheriting_source += 1;
        }
        if opened.inherited_from.is_none() && opened.index != Index::Open && self.known_idle {
            self.uninherited = Some(Uninherited {
                request: opened.request,
                before: played.before.work.clone(),
            });
        }
        let On::Edited { from, edit } = on else {
            return;
        };
        let Some(said) = judging.family.solve_runs(edit) else {
            return;
        };
        let demand = judging.family.paths(driver.request(opened.request).asks);
        let nodes = judging
            .meaning
            .nodes_answered(driver.inputs(opened.on), demand);
        let told_there = self.told_on.get(&from);
        let asks_the_solve_again = demand.iter().any(|path| {
            let told = told_there.is_some_and(|told| told.contains(path));
            nodes.get(path) == Some(&Solve::ID) && told
        });
        if self.settled && asks_the_solve_again {
            self.solve_asked = Some(SolveAsked {
                edit,
                said,
                before: played.before.work.clone(),
            });
        }
    }

    /// Counts what an exact session R4 judged reached.
    fn exact_session(&self, at_rest: &Rest, judging: &mut Judging, oracle: &mut Oracle) {
        let held = judging.driver.held_demands();
        let filed_any = judging.kinds.iter().any(|kind| at_rest.filed.of(*kind) > 0);
        let snapshots: BTreeSet<SnapshotNo> = held.iter().map(|held| held.on).collect();
        let reached = &mut *judging.reached;
        reached.add_if(Count::ExactSession, filed_any);
        reached.add_if(
            Count::ExactSessionOverTwoSnapshots,
            filed_any && snapshots.len() >= 2,
        );
        reached.add(
            Count::TickFromAnInheritingSource,
            self.ticks_from_an_inheriting_source,
        );
        let (mut one_run, mut on_two) = (false, false);
        for pair in &self.two_demands {
            let alone = pair.map(|held| {
                let alone = pair_of(judging.driver, held);
                oracle.fresh.cold(&[alone]).filed.of(Shape::ID)
            });
            if alone.iter().sum::<u64>() > at_rest.filed.of(Shape::ID) {
                one_run = true;
                on_two |= pair[0].on != pair[1].on;
            }
        }
        let reached = &mut *judging.reached;
        reached.add_if(Count::OneRunForTwoDemands, one_run);
        reached.add_if(Count::OneRunForTwoDemandsOnTwoSnapshots, on_two);
    }
}

/// Whether `played` took demand away.
fn is_cause(played: &Played) -> bool {
    let moved = matches!(
        played.step,
        Step::Move(Move::End { .. } | Move::Replace { .. } | Move::Forget { .. })
    );
    let ended = played
        .told
        .iter()
        .any(|told| matches!(told, Told::Ended { .. }));
    moved || ended
}

/// What a session shows at the rest: its counts, its store, and what fresh
/// evaluations of its held demands file.
struct Rest {
    counts: Counts,
    filed: toy::Filed,
    fresh: Answered,
}

impl Need {
    /// Follows the stretches of need through `played`: each opens at a
    /// turn, wait or run during which a live request needs a box of its
    /// volume, and closes after the first step after which no live request
    /// carries it.
    fn follow(&mut self, played: &Played, judging: &mut Judging) {
        if let Step::Move(Move::Replace { request, .. }) = played.step {
            self.held_at_turn.remove(&request);
        }
        let turning = matches!(played.step, Step::Move(Move::Turn | Move::Wait | Move::Run));
        if turning {
            let each = played.live.iter().map(|live| (live.request, live.asks));
            self.held_at_turn = each.collect();
            for live in &played.live {
                for volume in judging.volumes_needed(live.on, live.asks) {
                    if self.open.insert(volume) {
                        *self.opened.entry(volume).or_default() += 1;
                    }
                }
            }
        }
        let driver = judging.driver;
        let carriers = driver.live().filter(|live| {
            let held = self.held_at_turn.get(&live.request);
            held == Some(&live.asks)
        });
        let carriers: Vec<_> = carriers.map(|live| (live.on, live.asks)).collect();
        let mut carried = BTreeSet::new();
        for (on, asks) in carriers {
            carried.extend(judging.volumes_needed(on, asks));
        }
        self.open.retain(|volume| carried.contains(volume));
    }

    /// R6, counted: the boxes of each side made against the stretches of
    /// need opened for it.
    fn judged(&self, judging: &mut Judging) -> Result<(), Fault> {
        let sides = judging.driver.watch().sides_in_order();
        let mut made: BTreeMap<i64, (i64, u64)> = BTreeMap::new();
        for side in sides {
            made.entry(side.pow(3)).or_insert((side, 0)).1 += 1;
        }
        let volumes: BTreeSet<i64> = made.keys().chain(self.opened.keys()).copied().collect();
        let past = volumes.iter().map(|volume| {
            let (side, made) = made.get(volume).copied().unwrap_or((0, 0));
            let intervals = self.opened.get(volume).copied().unwrap_or(0);
            let past = i64::try_from(made).expect("a count fits i64")
                - i64::try_from(intervals).expect("a count fits i64");
            (past, side, made, intervals)
        });
        let Some((most, side, made, intervals)) = past.max() else {
            return Ok(());
        };
        let (family, steps) = (judging.family, judging.steps);
        let session = || in_words(family, steps).steps;
        judging.reached.boxes_past_need(most, session);
        judging
            .reached
            .add_if(Count::BoxMadeTwiceInOneNeed, most > 0);
        let fault = (most > 0).then_some(Fault::BoxMadeAgainInOneNeed {
            side,
            made,
            intervals,
        });
        judging.verdict(Rule::R6, fault)
    }
}

/// One session's steps judged on a driver, counted into a walk's counts.
struct Judging<'a, 'f> {
    family: &'f Family,
    driver: &'a Driver<'f>,
    meaning: &'a mut Meaning,
    reached: &'a mut Reached,
    /// The session's steps so far.
    steps: &'a [Step],
    /// The kinds whose bodies the session counts.
    kinds: Vec<KindId>,
}

impl<'a, 'f> Judging<'a, 'f> {
    fn new(
        driver: &'a Driver<'f>,
        meaning: &'a mut Meaning,
        reached: &'a mut Reached,
        steps: &'a [Step],
    ) -> Self {
        Self {
            family: driver.family(),
            driver,
            meaning,
            reached,
            steps,
            kinds: kinds_counted(),
        }
    }

    /// Counts `rule` judged, and fails with `fault` where the family
    /// asserts the rule.
    fn verdict(&mut self, rule: Rule, fault: Option<Fault>) -> Result<(), Fault> {
        self.reached.judged(rule, fault.is_some());
        let Some(fault) = fault else {
            return Ok(());
        };
        if self.family.asserts(rule) {
            return Err(fault);
        }
        let (family, steps) = (self.family, self.steps);
        let session = || in_words(family, steps).steps;
        self.reached
            .counted_fault(rule, || fault.to_string(), session);
        Ok(())
    }

    /// The first of the kinds counted for which `found` finds a fault.
    fn first_fault(&self, found: impl FnMut(&KindId) -> Option<Fault>) -> Option<Fault> {
        self.kinds.iter().find_map(found)
    }

    /// The volumes of the boxes a fresh reference makes answering `asks`
    /// on `on`.
    fn volumes_needed(&mut self, on: SnapshotNo, asks: Asks) -> BTreeSet<i64> {
        let demand = self.family.paths(asks);
        let boxes = self.meaning.boxes_for(self.driver.inputs(on), demand);
        boxes.values().copied().collect()
    }

    /// R0 over the held demand `held`, `pair`, which a cold core answered
    /// as `cold`.
    fn calibrated(
        &mut self,
        held: HeldDemand,
        pair: &HeldPair,
        cold: &Answered,
    ) -> Result<(), Fault> {
        let nodes = self.meaning.nodes_answered(&pair.inputs, &pair.demand);
        let mut worked_out: BTreeMap<KindId, u64> = BTreeMap::new();
        for kind in nodes.values() {
            *worked_out.entry(*kind).or_default() += 1;
        }
        for group in self.family.one_computation() {
            let answered = group.paths.iter().filter(|path| nodes.contains_key(*path));
            let further = answered.count().saturating_sub(1);
            *worked_out.entry(group.kind).or_default() -=
                u64::try_from(further).expect("a count fits u64");
        }
        let family = self.family;
        let fault = self.first_fault(|kind| {
            let (filed, started) = (cold.filed.of(*kind), cold.started.runs_of(*kind));
            let worked_out = worked_out.get(kind).copied().unwrap_or(0);
            let starts_differ = !family.exempts(*kind) && started != filed;
            (filed != worked_out || starts_differ).then_some(Fault::FreshUnlikeTheReference {
                on: held.on,
                asked: family.asked(held.asks),
                kind: *kind,
                started,
                filed,
                worked_out,
            })
        });
        self.verdict(Rule::R0, fault)
    }

    /// R1: on a copy of the session's store, fresh evaluations of the held
    /// demands `pairs` file what they file on an empty store, kind by kind
    /// but shapes. Where no cause occurred and the store holds what they
    /// file, it follows, and no second core is built.
    fn nothing_past_fresh(
        &mut self,
        at_rest: &Rest,
        pairs: &[HeldPair],
        caused: bool,
    ) -> Result<(), Fault> {
        let differs = |kind: &KindId| at_rest.filed.of(*kind) != at_rest.fresh.filed.of(*kind);
        let fault = match caused || self.kinds.iter().any(differs) {
            false => None,
            true => {
                let on_the_store = on_store(self.driver.store_without_shapes(), pairs);
                self.first_fault(|kind| {
                    let on_the_session_s_store = on_the_store.filed.of(*kind);
                    let on_an_empty_store = at_rest.fresh.filed.of(*kind);
                    let excess = *kind != Shape::ID && on_the_session_s_store != on_an_empty_store;
                    excess.then_some(Fault::FiledPastFresh {
                        kind: *kind,
                        on_the_session_s_store,
                        on_an_empty_store,
                    })
                })
            }
        };
        self.reached.add_if(Count::ExcessCounted, fault.is_some());
        self.verdict(Rule::R1, fault)
    }

    /// R2: each kind not exempt has as many results filed as bodies
    /// completed.
    fn each_completion_files(&mut self, at_rest: &Rest) -> Result<(), Fault> {
        let family = self.family;
        let fault = self.first_fault(|kind| {
            let runs = KindRuns::of(&at_rest.counts, *kind);
            let filed = at_rest.filed.of(*kind);
            let differs = !family.exempts(*kind) && runs.completed != filed;
            differs.then_some(Fault::CompletedWithoutFiling {
                kind: *kind,
                completed: runs.completed,
                filed,
            })
        });
        self.verdict(Rule::R2, fault)
    }

    /// R4, in a session with no cause: each kind not exempt started,
    /// completed and filed alike, and every kind filed what fresh
    /// evaluations of the held demands file.
    fn exactly_the_bodies_needed(&mut self, at_rest: &Rest) -> Result<(), Fault> {
        let family = self.family;
        let fault = self.first_fault(|kind| {
            let runs = KindRuns::of(&at_rest.counts, *kind);
            let (filed, fresh) = (at_rest.filed.of(*kind), at_rest.fresh.filed.of(*kind));
            let each_once = family.exempts(*kind)
                || (runs.started == runs.completed && runs.completed == filed);
            (!each_once || filed != fresh).then_some(Fault::NotTheBodiesNeeded {
                kind: *kind,
                started: runs.started,
                completed: runs.completed,
                filed,
                fresh,
            })
        });
        self.verdict(Rule::R4, fault)
    }

    /// Counts a session in which a kind that may run together completed
    /// more bodies than it filed results.
    fn ran_together(&mut self, at_rest: &Rest) {
        let family = self.family;
        let mut exempt = self.kinds.iter().filter(|kind| family.exempts(**kind));
        let ran_together = exempt
            .any(|kind| KindRuns::of(&at_rest.counts, *kind).completed > at_rest.filed.of(*kind));
        self.reached.add_if(Count::RanTogether, ran_together);
    }

    /// Counts a step with a cause after which a body had been dropped.
    fn dropped_for(&mut self, cause: bool, played: &Played) {
        if !cause {
            return;
        }
        let dropped = |counts: &Counts, kind: &KindId| KindRuns::of(counts, *kind).dropped;
        let mut kinds = self.kinds.iter();
        let rose = kinds.any(|kind| dropped(&played.after, kind) > dropped(&played.before, kind));
        let mut kinds = self.kinds.iter();
        let kept = kinds.any(|kind| KindRuns::of(&played.after, *kind).alive > 0);
        self.reached.add_if(Count::DroppedForACause, rose);
        self.reached
            .add_if(Count::DroppedForACauseOthersKept, rose && kept);
    }

    /// R3, while no cause has occurred: no body was dropped.
    fn lost(&mut self, played: &Played, caused: bool) -> Result<(), Fault> {
        if caused {
            return Ok(());
        }
        let fault = self.first_fault(|kind| {
            let runs = KindRuns::of(&played.after, *kind);
            (runs.dropped > 0).then_some(Fault::RunLost {
                kind: *kind,
                started: runs.started,
                completed: runs.completed,
                alive: runs.alive,
                dropped: runs.dropped,
            })
        });
        self.verdict(Rule::R3, fault)
    }

    /// R5: a turn, wait or run entered quiet does nothing, and a step that
    /// leaves the core quiet leaves no body alive.
    fn quiet(&mut self, played: &Played, entered: bool, left: bool) -> Result<(), Fault> {
        let turning = matches!(played.step, Step::Move(Move::Turn | Move::Wait | Move::Run));
        if entered && turning {
            let spent = played.after.since(&played.before);
            let running = matches!(played.turned, Some(Turn::SectionsRunning(_)));
            self.reached.add(Count::QuietTurn, 1);
            self.reached
                .add_if(Count::QuietTurnWithSectionsRunning, running);
            let work = &spent.work;
            let did =
                work.runs() > 0 || spent.sections > 0 || work.resolved > 0 || work.lookups > 0;
            let fault = did.then(|| {
                Fault::WorkWhileQuiet(QuietWork::Spent {
                    started: work.runs(),
                    sections: spent.sections,
                    resolved: work.resolved,
                    lookups: work.lookups,
                })
            });
            self.verdict(Rule::R5, fault)?;
        }
        if !left {
            return Ok(());
        }
        let fault = self.first_fault(|kind| {
            let alive = KindRuns::of(&played.after, *kind).alive;
            (alive > 0).then_some(Fault::WorkWhileQuiet(QuietWork::Alive {
                kind: *kind,
                alive,
            }))
        });
        self.verdict(Rule::R5, fault)
    }

    /// R7 at the run `played`, where it follows at once the `Open` that
    /// asked the solve again.
    fn solve_asked_again(
        &mut self,
        asked: Option<SolveAsked>,
        played: &Played,
    ) -> Result<(), Fault> {
        let Some(asked) = asked.filter(|_| played.step == Step::Move(Move::Run)) else {
            return Ok(());
        };
        let spent = played.after.work.since(&asked.before);
        let started = spent.runs_of(Solve::ID);
        let cells = spent.runs_of(Cell::ID);
        self.reached
            .add_if(Count::SolveNotRunAgain, asked.said == 0 && cells > 0);
        let fault = (started != asked.said).then(|| Fault::SolveRunsUnlikeSaid {
            edit: self.family.edit(asked.edit).label,
            said: asked.said,
            started,
        });
        self.verdict(Rule::R7, fault)
    }
}
