//! The run checks over one session whose runs are logged: rules R0 to R7
//! of `family::Rule`, that no work is done that a fresh evaluation would
//! not do, and none twice. Each is asserted on the families that say so
//! and counted on the others. What they are and why:
//! .claude/skills/eval-core-no-extra-work/SKILL.md.
//!
//! Under the rule that a costly step waits for a demanded path (contract
//! 4.4; docs/prds/evaluation-core-one-cheap-look.md, section 8) the
//! checks excuse its stated exception and nothing more: a body started and
//! dropped for want of a demanded path, which the core counts at the
//! instant (`Counters::bodies_dropped_for_want_of_a_demanded_path`); a
//! result a cheap part files for a kept node nobody came for; and the
//! second start of a node that waited and was then wanted. Each is bounded
//! from the reference (`meaning::Excusable`), never by the core's count
//! alone, so a body dropped while a demanded path waited and run again is
//! still caught once it passes what the kept nodes that read something
//! changed account for. No section is excused: R6 and P7 are as they were.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::{DisplayRuns, Kind, KindId, Turn};

use super::account::{Names, RequestName, SnapshotName, Spent};
use super::driver::{Counts, Driver, HeldDemand, Index, Played, Told, kinds_counted};
use super::family::{Asks, EditId, Family, Rule, SnapshotNo, Sort};
use super::fresh::{Answered, Fresh, HeldPair, held_by, pair_of};
use super::judge::{Fault, QuietWork};
use super::meaning::{Excusable, Meaning};
use super::moves::{Move, On, RequestNo, Step, in_words};
use super::reached::{Count, Reached};
use super::work::{InheritingOpen, excusable, inheriting_open};
use crate::logged::RunCounts;
use crate::sequences::design::ModelPath;
use crate::toy::{self, Cell, Shape, Solve};

/// What a walk keeps across its sessions for the run checks: what fresh
/// cores file, and the held demands R0 has judged.
pub struct Oracle {
    fresh: Fresh,
    calibrated: BTreeSet<HeldPair>,
}

impl Oracle {
    /// For the walks of `family`.
    pub fn of(family: &Family) -> Self {
        Self {
            fresh: Fresh::of(family),
            calibrated: BTreeSet::new(),
        }
    }
}

/// One kind's bodies, at a moment of a logged session.
#[derive(Debug, Clone, Copy)]
struct KindRuns {
    kind: KindId,
    started: u64,
    completed: u64,
    /// Of the bodies completed, those that failed outside the inputs.
    failed_outside: u64,
    alive: u64,
    dropped: u64,
    /// Of the bodies started, those the core counts dropped for want of a
    /// demanded path.
    set_aside: u64,
}

impl KindRuns {
    /// As `logged`, from `counts`, with the bodies of the kind the core
    /// counts dropped for want of a demanded path.
    fn of(counts: &Counts, kind: KindId) -> Result<Self, Fault> {
        let runs = counts.runs.as_ref().expect("a judged session is logged");
        let displays = counts.displays.get(&kind).copied().unwrap_or_default();
        let logged = Self::logged(kind, counts.work.runs_of(kind), runs.of(kind), displays)?;
        Ok(Self {
            set_aside: counts.work.set_aside_of(kind),
            ..logged
        })
    }

    /// The body runs of `kind`, `started` of them, from what the log
    /// noted, `logged`, which a display run passes through too (as Leo
    /// ruled choice 6, esc-10574-4: "A display run has its own counter and
    /// is never a body run"): `displays`, the display runs the core
    /// counted, are taken out of it. A display run that ran to its end is
    /// a completion in the log, and is taken out of its completions; one
    /// that gave up is a body the log saw dropped after its first poll, so
    /// neither is alive. A log with fewer completions than the display runs
    /// counted run to their end and the bodies that failed outside the
    /// inputs cannot give the body completions, or those that file: R2's
    /// named fault, `CompletionsPastTheLog`.
    fn logged(
        kind: KindId,
        started: u64,
        logged: RunCounts,
        displays: DisplayRuns,
    ) -> Result<Self, Fault> {
        let failed_outside = logged.failed_outside;
        let completed = logged.completed.checked_sub(displays.ran_to_end);
        let completed = completed.filter(|completed| *completed >= failed_outside);
        let completed = completed.ok_or(Fault::CompletionsPastTheLog {
            kind,
            logged: logged.completed,
            ran_to_end: displays.ran_to_end,
            failed_outside,
        })?;
        let alive = logged.alive();
        // Dropped is started less completed less alive, which counts a
        // body dropped before its first poll too; the log's own does not.
        // A log with more completions than bodies started (a display
        // completion the core did not report) is R2's comparison of
        // completions with results filed, not an overflow here.
        let dropped = started.saturating_sub(completed + alive);
        Ok(Self {
            kind,
            started,
            completed,
            failed_outside,
            alive,
            dropped,
            set_aside: 0,
        })
    }

    /// The bodies completed that file a result: all but those that failed
    /// outside the inputs, which file nothing (contract 9). The run log
    /// counts those where the body returned, so a fault spent by a section
    /// whose body was dropped first takes nothing away. `logged` checked
    /// that they are among the completions; checked again here, so that a
    /// value built otherwise panics, in release too, rather than wraps.
    fn completed_with_an_outcome(&self) -> u64 {
        let completed = self.completed.checked_sub(self.failed_outside);
        completed.unwrap_or_else(|| {
            panic!(
                "of {} {} completions, {} failed outside the inputs: those \
                 that failed outside are among the completions (`KindRuns::logged`)",
                self.completed, self.kind.0, self.failed_outside
            )
        })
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
    /// The session's `Open`s that inherited, over which the reference
    /// bounds what the rule's stated exception may excuse (`allowance`).
    opens: Vec<InheritingOpen>,
    /// R2's fault at the first step after which a kind's log could not
    /// give its body counts (`KindRuns::logged`), reported at the rest: a
    /// later completion can lift the log's completions back over what it
    /// must hold, and leave the rest's own count understated.
    past_the_log: Option<Fault>,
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
            opens: Vec::new(),
            past_the_log: None,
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

impl SolveAsked {
    /// The `Open` as an account holds it, its work before it as the work
    /// done since.
    fn account(&self, driver: &Driver) -> SolveAskedAccount {
        let SolveAsked { edit, said, before } = self;
        SolveAskedAccount {
            edit: *edit,
            said: *said,
            spent: Spent::since(driver, before),
        }
    }
}

/// What a later rule reads of the run checks: `RunsCheck::account`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunsAccount {
    caused: bool,
    quiet: bool,
    known_idle: bool,
    settled: bool,
    confirmed: BTreeSet<SnapshotName>,
    told_on: BTreeMap<SnapshotName, BTreeSet<ModelPath>>,
    solve_asked: Option<SolveAskedAccount>,
    need: Option<NeedAccount>,
    /// Each kind counted's, in the order `kinds_counted` gives them.
    tallies: Vec<TallyAccount>,
    /// Whether the core has trimmed a result, which R1 reads.
    trimmed: bool,
    /// The `Open`s that inherited, named, over which the reference bounds
    /// what the stated exception may excuse, which R1, R3 and R4 read.
    opens: Vec<(SnapshotName, SnapshotName, Asks, BTreeSet<ModelPath>)>,
    /// Whether R2's fault past the log was found: R2 reports it at the
    /// rest whatever follows, and only its printing reads its numbers.
    past_the_log: bool,
}

/// The `Open` R7 judges at the next run, as an account holds it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SolveAskedAccount {
    edit: EditId,
    said: u64,
    spent: Spent,
}

/// One kind's runs (`KindRuns`) against the results of it ever filed, as
/// an account holds them: of a kind not exempt, completed less filed ever
/// and those of the completed that failed outside the inputs, which R2 and
/// R4 read; and, until demand is taken away, started less completed and
/// less those dropped for want of a demanded path, which R3 and R4 read,
/// and those so dropped, which R3 and R4 bound by what the reference
/// allows. The bodies alive are the core's, and so are the results its
/// store holds; those trimmed away are the driver's account's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TallyAccount {
    completed_less_filed: Option<(i64, u64)>,
    started_less_completed: Option<i64>,
    set_aside: Option<u64>,
}

/// The stretches of need as an account holds them (R6): each live
/// request's demand as held at the last turn, the volumes whose stretch is
/// open, and, for each volume, the boxes of it made less the stretches
/// opened for it, where those differ.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NeedAccount {
    held_at_turn: BTreeMap<RequestName, Asks>,
    open: BTreeSet<i64>,
    past: BTreeMap<i64, i64>,
}

/// `count` less `less_by`.
fn less(count: u64, less_by: u64) -> i64 {
    let signed = |count| i64::try_from(count).expect("a count fits i64");
    signed(count) - signed(less_by)
}

/// An `Open` from idle on an index that did not inherit: its request, the
/// body runs before it, and, where the family has a joining group of
/// solves, the solve results filed before it.
struct Uninherited {
    request: RequestNo,
    before: toy::Work,
    solves_filed: Option<u64>,
}

/// The stretches of need of each box (R6), by volume.
#[derive(Default)]
struct Need {
    /// Each live request's demand as it was held at the session's most
    /// recent turn, wait or run, unless replaced since.
    held_at_turn: BTreeMap<RequestNo, Asks>,
    open: BTreeSet<i64>,
    opened: BTreeMap<i64, u64>,
    /// The volumes of the boxes each demand needs on each snapshot, as
    /// `Judging::volumes_needed` gives them, once asked.
    needs: BTreeMap<(SnapshotNo, Asks), BTreeSet<i64>>,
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
        if let Some(open) = inheriting_open(played, driver) {
            self.opens.push(open);
        }
        let mut judging = Judging::new(driver, meaning, reached, steps);
        self.note_the_log(|| past_the_log(&judging.kinds, &played.after));
        self.told_on_each(played, driver);
        let cause = is_cause(played);
        self.caused |= cause;
        judging.dropped_for(cause, played);
        judging.lost(played, self.caused, &self.opens)?;
        self.confirmations(played, driver);
        let walks_ended = self.walks_ended(driver);
        judging.books_close(played, self.caused, walks_ended)?;
        let entered_quiet = self.quiet;
        self.quiet = self.is_quiet(driver);
        judging.quiet(played, entered_quiet, self.quiet)?;
        self.need.follow(played, &mut judging);
        self.two_demands(played, driver);
        let solve_asked = self.solve_asked.take();
        judging.solve_asked_again(solve_asked, played)?;
        self.ran_after_an_uninherited_open(played, &mut judging);
        self.opened(played, &mut judging);
        self.known_idle = driver.known_idle();
        self.settled = driver.settled();
        Ok(())
    }

    /// What a later rule reads of the run checks of a session whose runs
    /// are logged, named by `names`; none where a kind's log cannot give its
    /// body counts (`KindRuns::logged`), whose numbers a later rule would
    /// read. Each part is kept only while a rule can still read it: an
    /// inherited index confirmed while it is open; the paths told on each
    /// snapshot where the family says how many solve bodies an edit starts
    /// (R7); the stretches of need on a plain design (R6); started less
    /// completed, which only R3 and R4 read, until demand is taken away.
    /// What only counts read is left out: the `Open` from idle on an index
    /// that did not inherit, the pairs of demands held together and the
    /// ticks from an inheriting source.
    pub fn account(&self, driver: &Driver, names: &Names) -> Option<RunsAccount> {
        let RunsCheck {
            caused,
            quiet,
            known_idle,
            settled,
            confirmed,
            told_on,
            solve_asked,
            uninherited: _,
            need,
            two_demands: _,
            ticks_from_an_inheriting_source: _,
            opens,
            past_the_log,
        } = self;
        let family = driver.family();
        let confirmed = confirmed.iter().filter(|snapshot| {
            driver.index(**snapshot) == Index::Open && driver.inherited(**snapshot).is_some()
        });
        let told_on = told_on.iter().filter(|_| !family.solve_runs.is_empty());
        let (counts, filed) = (driver.counts(), driver.filed_ever());
        let tallies = kinds_counted().into_iter().map(|kind| {
            let runs = KindRuns::of(&counts, kind).ok()?;
            let completed_less_filed = (less(runs.completed, filed.of(kind)), runs.failed_outside);
            Some(TallyAccount {
                completed_less_filed: (!family.exempts(kind)).then_some(completed_less_filed),
                started_less_completed: (!caused)
                    .then(|| less(runs.started, runs.completed + runs.set_aside)),
                set_aside: (!caused).then_some(runs.set_aside),
            })
        });
        let tallies: Option<Vec<TallyAccount>> = tallies.collect();
        Some(RunsAccount {
            caused: *caused,
            quiet: *quiet,
            known_idle: *known_idle,
            settled: *settled,
            confirmed: confirmed
                .map(|snapshot| names.snapshot(*snapshot))
                .collect(),
            told_on: told_on
                .map(|(snapshot, told)| (names.snapshot(*snapshot), told.clone()))
                .collect(),
            solve_asked: solve_asked.as_ref().map(|asked| asked.account(driver)),
            need: family
                .design
                .is_plain()
                .then(|| need.account(driver, names)),
            tallies: tallies?,
            trimmed: counts.trimmed > 0,
            opens: opens
                .iter()
                .map(|open| {
                    let (on, from) = (names.snapshot(open.on), names.snapshot(open.from));
                    (on, from, open.asks, open.kept_by.clone())
                })
                .collect(),
            past_the_log: past_the_log.is_some(),
        })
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
            filed: driver.filed_ever(),
            fresh: oracle.fresh.cold(&pairs).clone(),
        };
        judging.each_completion_files(&at_rest, self.past_the_log.as_ref())?;
        let opens = &self.opens;
        judging.nothing_past_fresh(&at_rest, &oracle.fresh, &pairs, self.caused, opens)?;
        if !self.caused {
            judging.exactly_the_bodies_needed(&at_rest, opens)?;
            self.exact_session(&at_rest, &mut judging, oracle);
        }
        judging.ran_together(&at_rest);
        self.need.judged(&mut judging)
    }

    /// Notes R2's fault `past` finds after a step, where a kind's log
    /// cannot give its body counts, unless one was noted after a step
    /// before: the first stands, whatever later logs give.
    fn note_the_log(&mut self, past: impl FnOnce() -> Option<Fault>) {
        if self.past_the_log.is_none() {
            self.past_the_log = past();
        }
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

    /// Whether every walk has ended: each open index that inherited has
    /// reached an idle rest with a request live on it since it was made.
    /// A walk paused, its snapshot's requests all ended, has not.
    fn walks_ended(&self, driver: &Driver) -> bool {
        let mut indexed = driver.indexed();
        indexed.all(|snapshot| {
            driver.index(snapshot) != Index::Open
                || driver.inherited(snapshot).is_none()
                || self.confirmed.contains(&snapshot)
        })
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

    /// Counts what a run straight after an `Open` from idle that made an
    /// index that did not inherit reached.
    fn ran_after_an_uninherited_open(&mut self, played: &Played, judging: &mut Judging) {
        let Some(opened) = self.uninherited.take() else {
            return;
        };
        if played.step != Step::Move(Move::Run) {
            return;
        }
        found_again(&opened, played, judging);
        joined_at_records(&opened, played, judging);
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
            let solves_joining = judging
                .family
                .one_computation()
                .iter()
                .any(|group| group.sort == Sort::Joining && group.kind == Solve::ID);
            self.uninherited = Some(Uninherited {
                request: opened.request,
                before: played.before.work.clone(),
                solves_filed: solves_joining.then(|| driver.filed().of(Solve::ID)),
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
        let (mut one_run, mut on_two, mut under_a_trial) = (false, false, false);
        for pair in &self.two_demands {
            let alone = pair.map(|held| {
                let alone = pair_of(judging.driver, held);
                let answered = oracle.fresh.cold(&[alone]);
                (
                    answered.filed.of(Shape::ID),
                    answered.started.runs_of(Solve::ID) > 0,
                )
            });
            let boxes: u64 = alone.iter().map(|(boxes, _)| boxes).sum();
            if boxes > at_rest.filed.of(Shape::ID) {
                one_run = true;
                on_two |= pair[0].on != pair[1].on;
                under_a_trial |= alone[0].1 != alone[1].1;
            }
        }
        let reached = &mut *judging.reached;
        reached.add_if(Count::OneRunForTwoDemands, one_run);
        reached.add_if(Count::OneRunForTwoDemandsOnTwoSnapshots, on_two);
        reached.add_if(Count::OneRunForTwoDemandsOneUnderATrial, under_a_trial);
    }
}

/// Counts a run, straight after an `Open` from idle that made an index
/// that did not inherit, in which its request was told a path while no
/// body of that path's kind started.
fn found_again(opened: &Uninherited, played: &Played, judging: &mut Judging) {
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

/// Counts a run, straight after such an `Open` made with a solve's result
/// filed, whose request reached two nodes of one joining group of solves,
/// and over which one solve body started: the second lookup found no
/// record that applied, and joined the first's run.
fn joined_at_records(opened: &Uninherited, played: &Played, judging: &mut Judging) {
    let Some(filed_before) = opened.solves_filed else {
        return;
    };
    let (driver, family) = (judging.driver, judging.family);
    let live = driver.request(opened.request);
    let demand = family.paths(live.asks);
    let nodes = judging
        .meaning
        .nodes_answered(driver.inputs(live.on), demand);
    let two_reached = family.one_computation().iter().any(|group| {
        let reached = group.paths.iter().filter(|path| nodes.contains_key(*path));
        group.sort == Sort::Joining && group.kind == Solve::ID && reached.count() >= 2
    });
    let started = played.after.work.runs_of(Solve::ID) - opened.before.runs_of(Solve::ID);
    judging.reached.add_if(
        Count::SolveJoinedAtFailedRecords,
        filed_before > 0 && two_reached && started == 1,
    );
}

/// Whether `played` took demand away, or, by a trim, results a later
/// body may need again.
fn is_cause(played: &Played) -> bool {
    let ended = played
        .told
        .iter()
        .any(|told| matches!(told, Told::Ended { .. }));
    moved_work_away(played.step) || ended
}

/// Whether the host's `step` took demand or stored results away, or armed
/// a transient fault: the run that meets it fails outside the inputs and
/// files nothing, every run waiting on it is dropped, and each runs again
/// where it is asked for again (contract 9), or, for a re-check of an
/// inherited entry, at once (`Confirming::dropped`). The move, not the
/// fault's spending, is the cause: a slow section spends the fault on the
/// kernel's thread, at a moment no host call fixes.
fn moved_work_away(step: Step) -> bool {
    matches!(
        step,
        Step::Move(
            Move::End { .. }
                | Move::Replace { .. }
                | Move::Forget { .. }
                | Move::Trim
                | Move::Fault
        )
    )
}

/// What a session shows at the rest: its counts, the results it ever
/// filed (its store, and what trims took from it), and what fresh
/// evaluations of its held demands file.
struct Rest {
    counts: Counts,
    filed: toy::Filed,
    fresh: Answered,
}

impl Rest {
    /// One kind at the rest; R2's fault where its log cannot give its body
    /// counts (`KindRuns::logged`).
    fn of(&self, kind: KindId) -> Result<KindAtRest, Fault> {
        Ok(KindAtRest {
            runs: KindRuns::of(&self.counts, kind)?,
            filed: self.filed.of(kind),
            fresh: self.fresh.filed.of(kind),
        })
    }
}

/// One kind at the rest: its bodies, the results of it the session's
/// store holds, and those fresh evaluations of the held demands file.
#[derive(Debug, Clone, Copy)]
struct KindAtRest {
    runs: KindRuns,
    filed: u64,
    fresh: u64,
}

/// One kind, as a cold core answering one held demand did it, beside the
/// nodes of it the reference works out, one per computation (R0).
#[derive(Debug, Clone, Copy)]
struct ColdKind {
    kind: KindId,
    started: u64,
    filed: u64,
    worked_out: u64,
}

/// One rule over each of `kinds`, `judged`: the first fault it finds.
/// Where it finds none and a kind's log could not give its body counts
/// (`judged` returning `KindRuns::logged`'s fault), that fault: that kind
/// was not judged, so the rule was not, and the log is R2's fault.
fn each_kind(
    kinds: &[KindId],
    mut judged: impl FnMut(KindId) -> Result<Option<Fault>, Fault>,
) -> Result<Option<Fault>, Fault> {
    let mut past_the_log = None;
    for kind in kinds {
        match judged(*kind) {
            Ok(None) => {}
            Ok(Some(fault)) => return Ok(Some(fault)),
            Err(fault) => {
                past_the_log.get_or_insert(fault);
            }
        }
    }
    past_the_log.map_or(Ok(None), Err)
}

/// R2's fault where, in `counts`, the log of one of `kinds` cannot give
/// its body counts (`KindRuns::logged`).
fn past_the_log(kinds: &[KindId], counts: &Counts) -> Option<Fault> {
    let logged = each_kind(kinds, |kind| KindRuns::of(counts, kind).map(|_| None));
    logged.err()
}

/// R0: a cold core asked `asked` on `on` filed one result per node the
/// reference works out, and, where the kind is not exempt, started one
/// body per result.
fn unlike_the_reference(
    on: SnapshotNo,
    asked: &'static str,
    cold: ColdKind,
    exempt: bool,
) -> Option<Fault> {
    let ColdKind {
        kind,
        started,
        filed,
        worked_out,
    } = cold;
    let starts_differ = !exempt && started != filed;
    (filed != worked_out || starts_differ).then_some(Fault::FreshUnlikeTheReference {
        on,
        asked,
        kind,
        started,
        filed,
        worked_out,
    })
}

/// R1: fresh evaluations of the held demands file as many results of
/// `kind` on the session's store as on an empty one, but for the
/// `excusable` results cheap parts may have filed for nobody, as the
/// reference bounds them; shapes are left out. Where the session `trimmed`
/// its store, only more is a fault: trimming only removes results, and a
/// fresh evaluation may need fewer of them again (a solve found by its
/// record does not refile the trials' results that record vouches for).
fn filed_past_fresh(
    kind: KindId,
    on_the_session_s_store: u64,
    on_an_empty_store: u64,
    trimmed: bool,
    excusable: u64,
) -> Option<Fault> {
    let most = on_an_empty_store + excusable;
    let past = match trimmed {
        true => on_the_session_s_store > most,
        false => on_the_session_s_store < on_an_empty_store || on_the_session_s_store > most,
    };
    let excess = kind != Shape::ID && past;
    excess.then_some(Fault::FiledPastFresh {
        kind,
        on_the_session_s_store,
        on_an_empty_store,
        excusable,
    })
}

/// R2: a kind not exempt has as many results filed as bodies completed
/// that file one (`KindRuns::completed_with_an_outcome`).
fn completed_without_filing(at_rest: KindAtRest, exempt: bool) -> Option<Fault> {
    let KindAtRest { runs, filed, .. } = at_rest;
    let completed = runs.completed_with_an_outcome();
    let differs = !exempt && completed != filed;
    differs.then_some(Fault::CompletedWithoutFiling {
        kind: runs.kind,
        completed,
        filed,
    })
}

/// R3's books, from `work` once every walk has ended with no demand taken
/// away (PRD docs/prds/evaluation-core-one-cheap-look.md, section 8, the
/// row of R3): each body the core counts dropped for want of a demanded
/// path, the instant count, is a cheap part run twice or one nobody came
/// for, and no cheap part runs twice that was not so dropped. In the wide
/// reading Leo chose (Q7) the cheap parts nobody came for hold too each
/// body that ran to its end for nobody, which the counters do not tell
/// apart from the bodies cut short: so the bodies set aside are at least
/// those run twice, and at most those run twice and those nobody came for.
/// Known gap: a body a request started and then dropped under Leo's Q2 is
/// in the instant count and in neither counter (scenario 15 reads set
/// aside 2, run twice 1, nobody came for 0), so a walk that reaches such a
/// drop would fault here on a correct session. No gate walk reaches one
/// yet; #13043 adds the Q2 term Leo ruled: a test-instrument count of such
/// drops on the right-hand side.
fn books_open(work: &toy::Work) -> Option<Fault> {
    let (set_aside, run_twice, nobody_came_for) =
        (work.set_aside(), work.run_twice, work.nobody_came_for);
    let open = run_twice > set_aside || set_aside > run_twice + nobody_came_for;
    open.then_some(Fault::BooksOpen {
        set_aside,
        run_twice,
        nobody_came_for,
    })
}

/// R3: no body of the kind was dropped but those the core counts dropped
/// for want of a demanded path, and of those no more than the reference
/// allows, `excusable` (`meaning::Excusable::bodies_of`).
fn run_lost(runs: KindRuns, excusable: u64) -> Option<Fault> {
    let lost = runs.dropped != runs.set_aside || runs.set_aside > excusable;
    lost.then_some(Fault::RunLost {
        kind: runs.kind,
        started: runs.started,
        completed: runs.completed,
        alive: runs.alive,
        dropped: runs.dropped,
        set_aside: runs.set_aside,
        excusable,
    })
}

/// R4: a kind not exempt started, completed and filed alike, the bodies
/// dropped for want of a demanded path left out of those started, and of
/// those no more than the reference allows, `bodies`
/// (`meaning::Excusable::bodies_of`); and every kind filed what fresh
/// evaluations of the held demands file, and at most the `excusable`
/// results more that cheap parts may file for nobody, as the reference
/// bounds them (`meaning::Excusable::filed_of`).
fn not_the_bodies_needed(
    at_rest: KindAtRest,
    exempt: bool,
    bodies: u64,
    excusable: u64,
) -> Option<Fault> {
    let KindAtRest { runs, filed, fresh } = at_rest;
    let started = runs.started.checked_sub(runs.set_aside);
    let each_once = exempt || (started == Some(runs.completed) && runs.completed == filed);
    let as_fresh = filed >= fresh && filed - fresh <= excusable;
    let within = runs.set_aside <= bodies;
    (!each_once || !as_fresh || !within).then_some(Fault::NotTheBodiesNeeded {
        kind: runs.kind,
        started: runs.started,
        completed: runs.completed,
        filed,
        fresh,
        set_aside: runs.set_aside,
        bodies,
        excusable,
    })
}

/// R5, clause (i): no body of the kind is alive.
fn alive_while_quiet(runs: KindRuns) -> Option<Fault> {
    (runs.alive > 0).then_some(Fault::WorkWhileQuiet(QuietWork::Alive {
        kind: runs.kind,
        alive: runs.alive,
    }))
}

/// R5, clause (ii): over a turn, a wait or a run entered quiet, `spent`
/// started no body, display run or section, resolved no path and probed
/// no store.
fn spent_while_quiet(spent: &Counts) -> Option<Fault> {
    let work = &spent.work;
    let displayed: u64 = spent.displays.values().map(|runs| runs.started).sum();
    let started = work.runs() > 0 || displayed > 0 || spent.sections > 0;
    let did = started || work.resolved > 0 || work.lookups > 0;
    did.then(|| {
        Fault::WorkWhileQuiet(QuietWork::Spent {
            started: work.runs(),
            displayed,
            sections: spent.sections,
            resolved: work.resolved,
            lookups: work.lookups,
        })
    })
}

/// R7: as many solve bodies started after the edit `edit` as its family
/// says, `said`, and as many more as the core counts dropped for want of a
/// demanded path, `set_aside`: an edited solve's body may start a second
/// time where its first was so dropped (contract 11, G1c), at most once
/// for each body the family says.
fn solve_runs_unlike_said(
    edit: &'static str,
    said: u64,
    started: u64,
    set_aside: u64,
) -> Option<Fault> {
    let unlike = started != said + set_aside || set_aside > said;
    unlike.then_some(Fault::SolveRunsUnlikeSaid {
        edit,
        said,
        started,
        set_aside,
    })
}

impl Need {
    /// The stretches of need as an account holds them, against the boxes
    /// `driver`'s kernel made; the demands of requests no longer live, and
    /// the volumes each demand needs, which follow from it, left out.
    fn account(&self, driver: &Driver, names: &Names) -> NeedAccount {
        let Need {
            held_at_turn,
            open,
            opened,
            needs: _,
        } = self;
        let live: BTreeSet<RequestNo> = driver.live().map(|live| live.request).collect();
        let held_at_turn = held_at_turn
            .iter()
            .filter(|(request, _)| live.contains(request));
        let mut past: BTreeMap<i64, i64> = BTreeMap::new();
        for side in driver.watch().sides_in_order() {
            *past.entry(side.pow(3)).or_default() += 1;
        }
        for (volume, stretches) in opened {
            *past.entry(*volume).or_default() -= less(*stretches, 0);
        }
        past.retain(|_, past| *past != 0);
        NeedAccount {
            held_at_turn: held_at_turn
                .map(|(request, asks)| (names.request(*request), *asks))
                .collect(),
            open: open.clone(),
            past,
        }
    }

    /// Follows the stretches of need through `played`: each opens at a
    /// turn, wait or run during which a live request needs a box of its
    /// volume, and closes after the first step after which no live request
    /// carries it.
    fn follow(&mut self, played: &Played, judging: &mut Judging) {
        if let Step::Move(Move::Replace { request, .. }) = played.step {
            self.held_at_turn.remove(&request);
        }
        if played.step.turns() {
            let each = played.live.iter().map(|live| (live.request, live.asks));
            self.held_at_turn = each.collect();
            for live in &played.live {
                for volume in self.needs(judging, live.on, live.asks).clone() {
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
        let mut carried: BTreeSet<i64> = BTreeSet::new();
        for (on, asks) in carriers {
            carried.extend(self.needs(judging, on, asks));
        }
        self.open.retain(|volume| carried.contains(volume));
    }

    /// The volumes of the boxes `asks` needs on `on`.
    fn needs(&mut self, judging: &mut Judging, on: SnapshotNo, asks: Asks) -> &BTreeSet<i64> {
        let needs = self.needs.entry((on, asks));
        needs.or_insert_with(|| judging.volumes_needed(on, asks))
    }

    /// R6, on a plain design: the boxes of each side made against the
    /// stretches of need opened for it. As for P7, the reference's boxes
    /// for a demand leave out those a trial makes, so a design with a view
    /// is not judged.
    fn judged(&self, judging: &mut Judging) -> Result<(), Fault> {
        if !judging.family.design.is_plain() {
            return Ok(());
        }
        let sides = judging.driver.watch().sides_in_order();
        let Some(most) = most_past_need(&sides, &self.opened) else {
            return Ok(());
        };
        let (family, steps) = (judging.family, judging.steps);
        let session = || in_words(family, steps).steps;
        judging.reached.boxes_past_need(most.past, session);
        let fault = box_made_again(most);
        judging
            .reached
            .add_if(Count::BoxMadeTwiceInOneNeed, fault.is_some());
        judging.verdict(Rule::R6, fault)
    }
}

/// The boxes of one side made against the stretches of need opened for
/// its volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PastNeed {
    /// Boxes made less stretches opened.
    past: i64,
    side: i64,
    made: u64,
    intervals: u64,
}

/// Of the boxes made with `sides`, in order, the side made most often
/// past the stretches of need `opened` for its volume; none where no box
/// was made and no stretch opened.
fn most_past_need(sides: &[i64], opened: &BTreeMap<i64, u64>) -> Option<PastNeed> {
    let mut made: BTreeMap<i64, (i64, u64)> = BTreeMap::new();
    for side in sides {
        made.entry(side.pow(3)).or_insert((*side, 0)).1 += 1;
    }
    let volumes: BTreeSet<i64> = made.keys().chain(opened.keys()).copied().collect();
    let past = volumes.iter().map(|volume| {
        let (side, made) = made.get(volume).copied().unwrap_or((0, 0));
        let intervals = opened.get(volume).copied().unwrap_or(0);
        let past = i64::try_from(made).expect("a count fits i64")
            - i64::try_from(intervals).expect("a count fits i64");
        PastNeed {
            past,
            side,
            made,
            intervals,
        }
    });
    past.max()
}

/// R6: no side's boxes outnumber the stretches of need opened for it.
fn box_made_again(most: PastNeed) -> Option<Fault> {
    let PastNeed {
        past,
        side,
        made,
        intervals,
    } = most;
    (past > 0).then_some(Fault::BoxMadeAgainInOneNeed {
        side,
        made,
        intervals,
    })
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

    /// What `judge` finds with what the rule's stated exception may excuse
    /// over `opens`, as the reference bounds it (`Meaning::excusable`).
    /// Each check that reads it is monotone in it: more excused only lifts
    /// a fault. So `judge` is asked first with nothing excused, and the
    /// reference is worked out only where that finds a fault (`faults`):
    /// on a walk where nothing needs excusing it costs nothing.
    fn with_allowance<T>(
        &mut self,
        opens: &[InheritingOpen],
        judge: impl Fn(&Excusable) -> T,
        faults: impl Fn(&T) -> bool,
    ) -> T {
        let judged = judge(&Excusable::default());
        if opens.is_empty() || !faults(&judged) {
            return judged;
        }
        let mut allowed = Excusable::default();
        for open in opens {
            allowed.add(&excusable(self.driver, self.meaning, open));
        }
        judge(&allowed)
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
        let asked = family.asked(held.asks);
        let fault = self.first_fault(|kind| {
            let cold = ColdKind {
                kind: *kind,
                started: cold.started.runs_of(*kind),
                filed: cold.filed.of(*kind),
                worked_out: worked_out.get(kind).copied().unwrap_or(0),
            };
            unlike_the_reference(held.on, asked, cold, family.exempts(*kind))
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
        fresh: &Fresh,
        pairs: &[HeldPair],
        caused: bool,
        opens: &[InheritingOpen],
    ) -> Result<(), Fault> {
        let differs = |kind: &KindId| at_rest.filed.of(*kind) != at_rest.fresh.filed.of(*kind);
        let trimmed = at_rest.counts.trimmed > 0;
        let fault = match caused || self.kinds.iter().any(differs) {
            false => None,
            true => {
                let on_the_store = fresh.on_store(self.driver.store_without_shapes(), pairs);
                let kinds = self.kinds.clone();
                let judge = |excusable: &Excusable| {
                    kinds.iter().find_map(|kind| {
                        let on_the_session_s_store = on_the_store.filed.of(*kind);
                        let on_an_empty_store = at_rest.fresh.filed.of(*kind);
                        let excusable = excusable.filed_of(*kind);
                        filed_past_fresh(
                            *kind,
                            on_the_session_s_store,
                            on_an_empty_store,
                            trimmed,
                            excusable,
                        )
                    })
                };
                self.with_allowance(opens, judge, Option::is_some)
            }
        };
        self.reached.add_if(Count::ExcessCounted, fault.is_some());
        self.verdict(Rule::R1, fault)
    }

    /// R2: each kind not exempt has as many results filed as bodies
    /// completed, but for bodies that failed outside the inputs, which
    /// file nothing (contract 9); and the log of each kind gave its body
    /// counts after every step, `past_the_log` naming the first that did
    /// not, and gives them at the rest.
    fn each_completion_files(
        &mut self,
        at_rest: &Rest,
        past_the_log: Option<&Fault>,
    ) -> Result<(), Fault> {
        let family = self.family;
        let fault = past_the_log.cloned().or_else(|| {
            self.first_fault(|kind| {
                let filing =
                    |kind_at_rest| completed_without_filing(kind_at_rest, family.exempts(*kind));
                at_rest.of(*kind).map_or_else(Some, filing)
            })
        });
        self.verdict(Rule::R2, fault)
    }

    /// R4, in a session with no cause: each kind not exempt started,
    /// completed and filed alike, and every kind filed what fresh
    /// evaluations of the held demands file. A kind whose log cannot give
    /// its body counts is R2's to judge; where no other kind fails, R4 is
    /// not counted judged.
    fn exactly_the_bodies_needed(
        &mut self,
        at_rest: &Rest,
        opens: &[InheritingOpen],
    ) -> Result<(), Fault> {
        let family = self.family;
        let kinds = self.kinds.clone();
        let judge = |excusable: &Excusable| {
            each_kind(&kinds, |kind| {
                let kind_at_rest = at_rest.of(kind)?;
                let (bodies, filed) = (excusable.bodies_of(kind), excusable.filed_of(kind));
                Ok(not_the_bodies_needed(
                    kind_at_rest,
                    family.exempts(kind),
                    bodies,
                    filed,
                ))
            })
        };
        let judged = self.with_allowance(opens, judge, |judged| matches!(judged, Ok(Some(_))));
        let Ok(fault) = judged else {
            return Ok(());
        };
        self.verdict(Rule::R4, fault)
    }

    /// Counts a session in which a kind that may run together completed
    /// more bodies than it filed results.
    fn ran_together(&mut self, at_rest: &Rest) {
        let family = self.family;
        let mut exempt = self.kinds.iter().filter(|kind| family.exempts(**kind));
        let ran_together = exempt.any(|kind| {
            let runs = KindRuns::of(&at_rest.counts, *kind);
            runs.is_ok_and(|runs| runs.completed > at_rest.filed.of(*kind))
        });
        self.reached.add_if(Count::RanTogether, ran_together);
    }

    /// Counts a step with a cause after which a body had been dropped.
    fn dropped_for(&mut self, cause: bool, played: &Played) {
        if !cause {
            return;
        }
        let dropped = |counts: &Counts, kind: &KindId| {
            KindRuns::of(counts, *kind).ok().map(|runs| runs.dropped)
        };
        let mut kinds = self.kinds.iter();
        let rose = kinds.any(|kind| {
            let both = dropped(&played.after, kind).zip(dropped(&played.before, kind));
            both.is_some_and(|(after, before)| after > before)
        });
        let mut kinds = self.kinds.iter();
        let kept =
            kinds.any(|kind| KindRuns::of(&played.after, *kind).is_ok_and(|runs| runs.alive > 0));
        self.reached.add_if(Count::DroppedForACause, rose);
        self.reached
            .add_if(Count::DroppedForACauseOthersKept, rose && kept);
    }

    /// R3, while no cause has occurred: no body was dropped. A kind whose
    /// log cannot give its body counts is R2's to judge at the rest; where
    /// no other kind fails, the step is not counted judged.
    fn lost(
        &mut self,
        played: &Played,
        caused: bool,
        opens: &[InheritingOpen],
    ) -> Result<(), Fault> {
        if caused {
            return Ok(());
        }
        let kinds = self.kinds.clone();
        let judge = |excusable: &Excusable| {
            each_kind(&kinds, |kind| {
                let runs = KindRuns::of(&played.after, kind)?;
                Ok(run_lost(runs, excusable.bodies_of(kind)))
            })
        };
        let judged = self.with_allowance(opens, judge, |judged| matches!(judged, Ok(Some(_))));
        let Ok(fault) = judged else {
            return Ok(());
        };
        self.verdict(Rule::R3, fault)
    }

    /// R3's books (`books_open`), after a step that leaves the core idle
    /// with every walk ended (`walks_ended`), while no cause has occurred:
    /// the cheap-part counters settle what each walk recorded only as it
    /// ends, so they are read only once none goes on or waits paused.
    fn books_close(
        &mut self,
        played: &Played,
        caused: bool,
        walks_ended: bool,
    ) -> Result<(), Fault> {
        if caused || !walks_ended || !played.leaves_idle() {
            return Ok(());
        }
        self.verdict(Rule::R3, books_open(&played.after.work))
    }

    /// R5: a turn, wait or run entered quiet does nothing, and a step that
    /// leaves the core quiet leaves no body alive. A kind whose log cannot
    /// give its body counts is R2's to judge at the rest; where no other
    /// kind has a body alive, that clause is not counted judged.
    fn quiet(&mut self, played: &Played, entered: bool, left: bool) -> Result<(), Fault> {
        if entered && played.step.turns() {
            let running = matches!(played.turned, Some(Turn::SectionsRunning(_)));
            self.reached.add(Count::QuietTurn, 1);
            self.reached
                .add_if(Count::QuietTurnWithSectionsRunning, running);
            let fault = spent_while_quiet(&played.after.since(&played.before));
            self.verdict(Rule::R5, fault)?;
        }
        if !left {
            return Ok(());
        }
        let judged = each_kind(&self.kinds, |kind| {
            Ok(alive_while_quiet(KindRuns::of(&played.after, kind)?))
        });
        let Ok(fault) = judged else {
            return Ok(());
        };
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
        let set_aside = spent.set_aside_of(Solve::ID);
        let cells = spent.runs_of(Cell::ID);
        self.reached
            .add_if(Count::SolveNotRunAgain, asked.said == 0 && cells > 0);
        let edit = self.family.edit(asked.edit).label;
        let fault = solve_runs_unlike_said(edit, asked.said, started, set_aside);
        self.verdict(Rule::R7, fault)
    }
}

mod tests {
    use std::collections::BTreeMap;

    use reify_eval_core::{DisplayRuns, Kind, KindId};

    use super::{
        ColdKind, KindAtRest, KindRuns, PastNeed, RunsCheck, alive_while_quiet, books_open,
        box_made_again, completed_without_filing, each_kind, filed_past_fresh, most_past_need,
        moved_work_away, not_the_bodies_needed, run_lost, solve_runs_unlike_said,
        spent_while_quiet, unlike_the_reference,
    };
    use crate::logged::RunCounts;
    use crate::slow::Slow;
    use crate::snapshot_function::driver::Counts;
    use crate::snapshot_function::family::{Rule, SnapshotNo};
    use crate::snapshot_function::judge::{Check, Fault, QuietWork};
    use crate::snapshot_function::moves::{Move, Step};
    use crate::toy::{Cell, Shape};

    /// Asserts that `found` is `expected`, a fault of `rule`.
    fn assert_breaks(rule: Rule, found: Option<Fault>, expected: Fault) {
        assert_eq!(expected.check(), Check::Runs(rule), "{expected}");
        assert_eq!(found, Some(expected));
    }

    fn runs(kind: KindId, started: u64, completed: u64, alive: u64) -> KindRuns {
        KindRuns {
            kind,
            started,
            completed,
            failed_outside: 0,
            alive,
            dropped: started - completed - alive,
            set_aside: 0,
        }
    }

    #[test]
    fn a_cold_core_starting_more_cell_bodies_than_it_files_breaks_r0_unless_cell_is_exempt() {
        let cold = ColdKind {
            kind: Cell::ID,
            started: 3,
            filed: 2,
            worked_out: 2,
        };
        let on = SnapshotNo(1);
        let expected = Fault::FreshUnlikeTheReference {
            on,
            asked: "[y]",
            kind: Cell::ID,
            started: 3,
            filed: 2,
            worked_out: 2,
        };
        assert_breaks(
            Rule::R0,
            unlike_the_reference(on, "[y]", cold, false),
            expected,
        );
        assert_eq!(unlike_the_reference(on, "[y]", cold, true), None);
        let filed_past = ColdKind { filed: 3, ..cold };
        let exempt = unlike_the_reference(on, "[y]", filed_past, true);
        assert!(
            matches!(
                exempt,
                Some(Fault::FreshUnlikeTheReference { filed: 3, .. })
            ),
            "an exempt kind still files one result per node worked out: {exempt:?}"
        );
    }

    #[test]
    fn a_cell_filed_on_the_session_s_store_past_what_an_empty_one_files_breaks_r1() {
        let expected = Fault::FiledPastFresh {
            kind: Cell::ID,
            on_the_session_s_store: 3,
            on_an_empty_store: 2,
            excusable: 0,
        };
        assert_breaks(
            Rule::R1,
            filed_past_fresh(Cell::ID, 3, 2, false, 0),
            expected,
        );
        assert_eq!(
            filed_past_fresh(Shape::ID, 3, 2, false, 0),
            None,
            "shapes are left out"
        );
    }

    #[test]
    fn after_a_trim_r1_faults_a_cell_filed_past_fresh_but_not_one_trimmed_away() {
        let expected = Fault::FiledPastFresh {
            kind: Cell::ID,
            on_the_session_s_store: 3,
            on_an_empty_store: 2,
            excusable: 0,
        };
        assert_breaks(
            Rule::R1,
            filed_past_fresh(Cell::ID, 3, 2, true, 0),
            expected,
        );
        assert_eq!(filed_past_fresh(Cell::ID, 1, 3, true, 0), None);
        let untrimmed = filed_past_fresh(Cell::ID, 1, 3, false, 0);
        assert!(untrimmed.is_some(), "with no trim, fewer is still a fault");
    }

    #[test]
    fn three_cell_bodies_completed_against_two_results_break_r2_unless_cell_is_exempt() {
        let at_rest = KindAtRest {
            runs: runs(Cell::ID, 3, 3, 0),
            filed: 2,
            fresh: 2,
        };
        let expected = Fault::CompletedWithoutFiling {
            kind: Cell::ID,
            completed: 3,
            filed: 2,
        };
        assert_breaks(Rule::R2, completed_without_filing(at_rest, false), expected);
        assert_eq!(completed_without_filing(at_rest, true), None);
    }

    /// A trim and an armed fault are causes: a session with one is not
    /// judged by R3 or R4, since a body a later step needed again may run
    /// legitimately.
    #[test]
    fn a_trim_and_a_fault_are_causes_and_a_turn_is_not() {
        assert!(moved_work_away(Step::Move(Move::Trim)));
        assert!(moved_work_away(Step::Move(Move::Fault)));
        assert!(!moved_work_away(Step::Move(Move::Turn)));
    }

    #[test]
    fn a_shape_body_started_and_neither_completed_nor_alive_breaks_r3() {
        let expected = Fault::RunLost {
            kind: Shape::ID,
            started: 2,
            completed: 1,
            alive: 0,
            dropped: 1,
            set_aside: 0,
            excusable: 0,
        };
        assert_breaks(Rule::R3, run_lost(runs(Shape::ID, 2, 1, 0), 0), expected);
        assert_eq!(run_lost(runs(Shape::ID, 2, 1, 1), 0), None);
    }

    #[test]
    fn a_shape_filed_past_what_fresh_evaluations_file_breaks_r4_even_where_exempt() {
        let at_rest = KindAtRest {
            runs: runs(Shape::ID, 2, 2, 0),
            filed: 2,
            fresh: 1,
        };
        let expected = Fault::NotTheBodiesNeeded {
            kind: Shape::ID,
            started: 2,
            completed: 2,
            filed: 2,
            fresh: 1,
            set_aside: 0,
            bodies: 0,
            excusable: 0,
        };
        assert_breaks(
            Rule::R4,
            not_the_bodies_needed(at_rest, false, 0, 0),
            expected.clone(),
        );
        assert_breaks(
            Rule::R4,
            not_the_bodies_needed(at_rest, true, 0, 0),
            expected,
        );
        let exact = KindAtRest {
            fresh: 2,
            ..at_rest
        };
        assert_eq!(not_the_bodies_needed(exact, false, 0, 0), None);
    }

    #[test]
    fn a_shape_body_alive_after_a_step_that_leaves_the_core_quiet_breaks_r5_i() {
        let expected = Fault::WorkWhileQuiet(QuietWork::Alive {
            kind: Shape::ID,
            alive: 1,
        });
        assert_breaks(
            Rule::R5,
            alive_while_quiet(runs(Shape::ID, 1, 0, 1)),
            expected,
        );
        assert_eq!(alive_while_quiet(runs(Shape::ID, 1, 1, 0)), None);
    }

    #[test]
    fn a_section_started_over_a_turn_entered_quiet_breaks_r5_ii() {
        let mut spent = Counts {
            sections: 1,
            ..Counts::default()
        };
        spent.work.lookups = 2;
        let expected = Fault::WorkWhileQuiet(QuietWork::Spent {
            started: 0,
            displayed: 0,
            sections: 1,
            resolved: 0,
            lookups: 2,
        });
        assert_breaks(Rule::R5, spent_while_quiet(&spent), expected);
        let mut touched = Counts::default();
        touched.work.touched = 4;
        assert_eq!(spent_while_quiet(&touched), None, "entries touched pass");
    }

    /// Two cell bodies started, each completed and filed; the log also saw
    /// two display runs of cell pass, one run to its end and one that gave
    /// up: with the core's display counter taken out, the log is clean for
    /// R2, R3 and R4. The same numbers with the display run that ran to its
    /// end not reported read as a completion that filed nothing, and break
    /// R2.
    #[test]
    fn display_runs_taken_out_of_the_log_leave_it_clean_and_one_not_reported_breaks_r2() {
        let logged = RunCounts {
            polled: 4,
            completed: 3,
            failed_outside: 0,
            dropped: 1,
        };
        let displays = DisplayRuns {
            started: 2,
            ran_to_end: 1,
        };
        let at_rest = |runs| KindAtRest {
            runs,
            filed: 2,
            fresh: 2,
        };
        let clean = KindRuns::logged(Cell::ID, 2, logged, displays).expect("the log is clean");
        assert_eq!(completed_without_filing(at_rest(clean), false), None);
        assert_eq!(run_lost(clean, 0), None);
        assert_eq!(not_the_bodies_needed(at_rest(clean), false, 0, 0), None);
        assert_eq!(alive_while_quiet(clean), None);

        let unreported = KindRuns::logged(Cell::ID, 2, logged, DisplayRuns::default())
            .expect("no display run is counted past the log");
        let expected = Fault::CompletedWithoutFiling {
            kind: Cell::ID,
            completed: 3,
            filed: 2,
        };
        assert_breaks(
            Rule::R2,
            completed_without_filing(at_rest(unreported), false),
            expected,
        );
    }

    /// One cell completion in the log, against two display runs of cell
    /// the core counted run to their end: the log cannot give the body
    /// completions, and R2 names both numbers.
    #[test]
    fn display_runs_counted_past_the_log_s_completions_break_r2_naming_both_numbers() {
        let logged = RunCounts {
            polled: 1,
            completed: 1,
            failed_outside: 0,
            dropped: 0,
        };
        let displays = DisplayRuns {
            started: 2,
            ran_to_end: 2,
        };
        let expected = Fault::CompletionsPastTheLog {
            kind: Cell::ID,
            logged: 1,
            ran_to_end: 2,
            failed_outside: 0,
        };
        let found = KindRuns::logged(Cell::ID, 2, logged, displays);
        assert_breaks(Rule::R2, found.err(), expected);
    }

    /// One slow completion in the log, which failed outside the inputs,
    /// against one display run of slow the core counted run to its end:
    /// the completion is counted twice, so the log cannot give the
    /// completions that file, and R2 names all three numbers.
    #[test]
    fn a_failure_outside_counted_past_the_completions_left_by_display_runs_breaks_r2() {
        let logged = RunCounts {
            polled: 1,
            completed: 1,
            failed_outside: 1,
            dropped: 0,
        };
        let displays = DisplayRuns {
            started: 1,
            ran_to_end: 1,
        };
        let expected = Fault::CompletionsPastTheLog {
            kind: Slow::ID,
            logged: 1,
            ran_to_end: 1,
            failed_outside: 1,
        };
        let found = KindRuns::logged(Slow::ID, 0, logged, displays);
        assert_breaks(Rule::R2, found.err(), expected);
    }

    /// A slow body that met a transient fault completed outside the inputs
    /// and filed nothing (contract 9); a slow run whose section spent the
    /// fault but whose body was dropped first is no completion, so it takes
    /// none away from the one that filed; and a completion beside the one
    /// that failed outside that files nothing still breaks R2.
    #[test]
    fn a_slow_body_that_failed_outside_the_inputs_files_nothing_and_a_dropped_one_takes_no_completion_away()
     {
        let slow = |started, logged| {
            KindRuns::logged(Slow::ID, started, logged, DisplayRuns::default())
                .expect("no display run is counted")
        };
        let at_rest = |runs, filed| KindAtRest {
            runs,
            filed,
            fresh: filed,
        };
        let failed = RunCounts {
            polled: 1,
            completed: 1,
            failed_outside: 1,
            dropped: 0,
        };
        let failed = completed_without_filing(at_rest(slow(1, failed), 0), false);
        assert_eq!(failed, None, "a body that failed outside files nothing");

        let abandoned = RunCounts {
            polled: 2,
            completed: 1,
            failed_outside: 0,
            dropped: 1,
        };
        let abandoned = completed_without_filing(at_rest(slow(2, abandoned), 1), false);
        assert_eq!(abandoned, None, "the dropped run takes nothing away");

        let unfiled = RunCounts {
            polled: 2,
            completed: 2,
            failed_outside: 1,
            dropped: 0,
        };
        let expected = Fault::CompletedWithoutFiling {
            kind: Slow::ID,
            completed: 1,
            filed: 0,
        };
        let unfiled = completed_without_filing(at_rest(slow(2, unfiled), 0), false);
        assert_breaks(Rule::R2, unfiled, expected);
    }

    /// A value whose failures outside the inputs outnumber its completions,
    /// which `KindRuns::logged` refuses, panics naming both numbers rather
    /// than wrapping.
    #[test]
    #[should_panic(expected = "of 1 toy.slow completions, 2 failed outside the inputs")]
    fn more_failures_outside_than_completions_panic_naming_both_numbers() {
        let runs = KindRuns {
            failed_outside: 2,
            ..runs(Slow::ID, 1, 1, 0)
        };
        runs.completed_with_an_outcome();
    }

    /// A rule over each kind judges every kind whose log gives its body
    /// counts: a fault of another kind is found past a kind whose log
    /// cannot, and where none is, the rule gives that log's R2 fault in
    /// place of a verdict, since one kind was not judged.
    #[test]
    fn a_rule_over_each_kind_is_not_judged_where_a_log_cannot_give_its_counts_and_no_other_kind_fails()
     {
        let past = DisplayRuns {
            started: 1,
            ran_to_end: 1,
        };
        let logged = |kind, started, displays| {
            KindRuns::logged(kind, started, RunCounts::default(), displays)
        };
        let shape_dropped = |shape_started| {
            move |kind: KindId| -> Result<Option<Fault>, Fault> {
                let runs = match kind {
                    kind if kind == Cell::ID => logged(kind, 0, past)?,
                    kind => logged(kind, shape_started, DisplayRuns::default())?,
                };
                Ok(run_lost(runs, 0))
            }
        };
        let kinds = [Cell::ID, Shape::ID];
        let expected = Fault::CompletionsPastTheLog {
            kind: Cell::ID,
            logged: 0,
            ran_to_end: 1,
            failed_outside: 0,
        };
        assert_eq!(each_kind(&kinds, shape_dropped(0)), Err(expected));

        let lost = Fault::RunLost {
            kind: Shape::ID,
            started: 1,
            completed: 0,
            alive: 0,
            dropped: 1,
            set_aside: 0,
            excusable: 0,
        };
        assert_eq!(each_kind(&kinds, shape_dropped(1)), Ok(Some(lost)));

        let clean = |kind: KindId| -> Result<Option<Fault>, Fault> {
            Ok(run_lost(logged(kind, 0, DisplayRuns::default())?, 0))
        };
        assert_eq!(each_kind(&kinds, clean), Ok(None));
    }

    /// The first step after which a kind's log could not give its body
    /// counts stands for R2 at the rest, whatever later steps' logs give.
    #[test]
    fn the_first_log_that_cannot_give_its_counts_stands_whatever_later_logs_give() {
        let past = |ran_to_end| Fault::CompletionsPastTheLog {
            kind: Cell::ID,
            logged: 0,
            ran_to_end,
            failed_outside: 0,
        };
        let mut check = RunsCheck::default();
        check.note_the_log(|| None);
        assert_eq!(check.past_the_log, None);
        check.note_the_log(|| Some(past(1)));
        check.note_the_log(|| None);
        check.note_the_log(|| Some(past(2)));
        assert_eq!(check.past_the_log, Some(past(1)));
    }

    #[test]
    fn two_boxes_of_one_side_in_one_stretch_of_need_break_r6_and_one_in_none_does_too() {
        let one_stretch = BTreeMap::from([(8, 1)]);
        let twice = most_past_need(&[2, 2], &one_stretch);
        let past = PastNeed {
            past: 1,
            side: 2,
            made: 2,
            intervals: 1,
        };
        assert_eq!(twice, Some(past));
        let expected = Fault::BoxMadeAgainInOneNeed {
            side: 2,
            made: 2,
            intervals: 1,
        };
        assert_breaks(Rule::R6, box_made_again(past), expected);
        let unneeded = most_past_need(&[2, 3], &one_stretch).expect("boxes were made");
        let expected = Fault::BoxMadeAgainInOneNeed {
            side: 3,
            made: 1,
            intervals: 0,
        };
        assert_breaks(Rule::R6, box_made_again(unneeded), expected);
        let once = most_past_need(&[2], &one_stretch).expect("a box was made");
        assert_eq!(box_made_again(once), None);
    }

    #[test]
    fn a_solve_body_started_where_the_family_says_none_breaks_r7() {
        let expected = Fault::SolveRunsUnlikeSaid {
            edit: "a := 2",
            said: 0,
            started: 1,
            set_aside: 0,
        };
        assert_breaks(
            Rule::R7,
            solve_runs_unlike_said("a := 2", 0, 1, 0),
            expected,
        );
        assert_eq!(solve_runs_unlike_said("k := -2", 1, 1, 0), None);
    }

    /// A body the core counts dropped for want of a demanded path is
    /// excused only up to what the reference allows (PRD
    /// docs/prds/evaluation-core-one-cheap-look.md, section 8, item 3): one
    /// past it, or a drop the count does not account for, breaks R3.
    #[test]
    fn a_shape_body_dropped_for_want_of_a_demanded_path_is_excused_only_within_the_reference() {
        let set_aside = KindRuns {
            set_aside: 1,
            ..runs(Shape::ID, 2, 1, 0)
        };
        assert_eq!(run_lost(set_aside, 1), None);
        let past = Fault::RunLost {
            kind: Shape::ID,
            started: 2,
            completed: 1,
            alive: 0,
            dropped: 1,
            set_aside: 1,
            excusable: 0,
        };
        assert_breaks(Rule::R3, run_lost(set_aside, 0), past);
        let unaccounted = KindRuns {
            set_aside: 1,
            ..runs(Shape::ID, 3, 1, 0)
        };
        assert!(
            run_lost(unaccounted, 2).is_some(),
            "a drop the count does not name"
        );
        let overcounted = KindRuns {
            set_aside: 1,
            ..runs(Shape::ID, 1, 1, 0)
        };
        assert!(
            run_lost(overcounted, 1).is_some(),
            "a count no drop accounts for"
        );
    }

    /// R3's books: a body set aside that is neither run twice nor one
    /// nobody came for leaves them open, and so does a cheap part run twice
    /// that no body set aside accounts for; a body run to its end for
    /// nobody, counted only among those nobody came for, does not.
    #[test]
    fn a_body_set_aside_that_the_cheap_part_counters_do_not_account_for_breaks_r3() {
        let work = |set_aside: u64, run_twice: u64, nobody_came_for: u64| {
            let mut work = crate::toy::Work::set_aside_alone(Shape::ID, set_aside);
            (work.run_twice, work.nobody_came_for) = (run_twice, nobody_came_for);
            work
        };
        assert_eq!(books_open(&work(0, 0, 0)), None);
        assert_eq!(
            books_open(&work(2, 1, 1)),
            None,
            "one twice, one for nobody"
        );
        assert_eq!(books_open(&work(1, 0, 2)), None, "and one run to its end");
        let unaccounted = Fault::BooksOpen {
            set_aside: 2,
            run_twice: 1,
            nobody_came_for: 0,
        };
        assert_breaks(Rule::R3, books_open(&work(2, 1, 0)), unaccounted);
        let twice = Fault::BooksOpen {
            set_aside: 0,
            run_twice: 1,
            nobody_came_for: 0,
        };
        assert_breaks(Rule::R3, books_open(&work(0, 1, 0)), twice);
    }

    /// R4 leaves the bodies dropped for want of a demanded path out of
    /// those started, and allows a result filed by a cheap part for nobody
    /// only up to what the reference allows.
    #[test]
    fn r4_excuses_the_bodies_set_aside_and_the_results_cheap_parts_file_within_the_reference() {
        let at_rest = KindAtRest {
            runs: KindRuns {
                set_aside: 1,
                ..runs(Cell::ID, 3, 2, 0)
            },
            filed: 2,
            fresh: 1,
        };
        assert_eq!(not_the_bodies_needed(at_rest, false, 1, 1), None);
        assert!(
            not_the_bodies_needed(at_rest, false, 1, 0).is_some(),
            "a result filed past what the reference allows"
        );
        assert!(
            not_the_bodies_needed(at_rest, false, 0, 1).is_some(),
            "a body set aside past what the reference allows"
        );
        let fewer = KindAtRest {
            fresh: 3,
            ..at_rest
        };
        assert!(
            not_the_bodies_needed(fewer, false, 1, 1).is_some(),
            "fewer results than fresh evaluations file are never excused"
        );
    }

    #[test]
    fn r1_excuses_the_results_cheap_parts_file_within_the_reference() {
        assert_eq!(filed_past_fresh(Cell::ID, 3, 2, false, 1), None);
        assert!(filed_past_fresh(Cell::ID, 4, 2, false, 1).is_some());
        assert!(filed_past_fresh(Cell::ID, 1, 2, false, 1).is_some());
        assert_eq!(filed_past_fresh(Cell::ID, 3, 2, true, 1), None);
    }

    /// An edited solve's body may start a second time where its first was
    /// dropped for want of a demanded path (G1c), once for each body the
    /// family says, and no more.
    #[test]
    fn an_edited_solve_s_body_may_start_again_only_where_its_first_was_set_aside() {
        assert_eq!(solve_runs_unlike_said("k := -2", 1, 2, 1), None);
        assert!(solve_runs_unlike_said("k := -2", 1, 2, 0).is_some());
        assert!(solve_runs_unlike_said("k := -2", 1, 3, 2).is_some());
        assert!(solve_runs_unlike_said("k := -2", 0, 1, 1).is_some());
    }
}
