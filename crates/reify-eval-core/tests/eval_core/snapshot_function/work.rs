//! The work checks over one session of a family whose design is plain
//! (`family::Design`; contract 4.4, 11 G1):
//!
//! - P7, no box for a reader that left, at every depth below it: at the
//!   rest that opens the closing probe, before the
//!   probe asks anything, every box the kernel made has the side of a box
//!   the reference makes for a demand some request of the session held on
//!   its snapshot during a turn, a wait or a run.
//! - P8, work follows the change, for a finished parent: an `Open` that
//!   inherits from a source while the core is known idle and every live
//!   request has been told all it demands, followed at once by a run,
//!   resolves no more paths than `meaning::Rework::bound`, and those the
//!   rule's stated exception may resolve as the reference bounds them
//!   (`meaning::Excusable::paths`: the cheap part of each kept node that
//!   read something changed, or its second resolution once a demanded
//!   reader comes for it, with what it reads outside what is kept; none
//!   for a node the new demand does not keep, which `kept::take_over`
//!   lets go before the walk starts). A path the
//!   source's request was told pending at is not kept there, and a step
//!   that met a transient fault is not judged: the run that met it, and
//!   each reader waiting on it, run again where asked (contract 9).
//! - Nothing read changed, nothing done: on such a step, where the source's
//!   live demands keep each path the new demand names and nothing it
//!   reaches read anything that changed, no path is resolved, no body runs
//!   and the store is not probed.
//! - The index entries touched and store lookups of each such step are
//!   measured beside its bound, and asserted on nowhere.
//!
//! The bound does not hold where a node reads a shape or a measure and then
//! another node: an entry the walk deferred and passed over while such a
//! reader waits on a section across the walk's end is removed, and the
//! reader resolves it afresh, as the contract allows. No family whose walks
//! are judged has such a node.

use std::collections::BTreeSet;

use super::account::{Names, RequestName, SnapshotName, Spent};
use super::driver::{Driver, HeldDemand, Played};
use super::family::{Asks, Design, SnapshotNo, shown};
use super::judge::Fault;
use super::meaning::{Excusable, Meaning};
use super::moves::{Move, RequestNo, Step, in_words};
use super::reached::{Count, Measure, Reached};
use crate::sequences::design::ModelPath;
use crate::sequences::seen::Seen;
use crate::toy;

/// One session's work checks, given each step as it is played.
#[derive(Default)]
pub struct WorkCheck {
    /// Each `Open` of the session that inherited.
    inherited: Vec<Inherited>,
    /// Whether, after the last step, the core was known idle and each live
    /// request had been told all it demands.
    settled: bool,
    /// An `Open` that inherited from a settled core, until the next step.
    opened_settled: Option<Inherited>,
}

/// An `Open` that inherited: its request and what it asked, the snapshot
/// it is on and the one it inherited from, what the live requests there
/// demanded and were not told pending, and the core's work and the faults
/// spent before it.
#[derive(Clone)]
struct Inherited {
    request: RequestNo,
    asks: Asks,
    on: SnapshotNo,
    from: SnapshotNo,
    kept_by: BTreeSet<ModelPath>,
    before: toy::Work,
    faults_spent: u64,
}

impl WorkCheck {
    /// Takes in `played`, the last of `steps`, made on `driver`: judges
    /// P8 and nothing done at a run that follows at once an `Open` that
    /// inherited from a settled core.
    pub fn step(
        &mut self,
        played: &Played,
        driver: &Driver,
        meaning: &mut Meaning,
        reached: &mut Reached,
        steps: &[Step],
    ) -> Result<(), Fault> {
        if !driver.family().design.is_plain() {
            return Ok(());
        }
        let judged = match (self.opened_settled.take(), played.step) {
            (Some(opened), Step::Move(Move::Run)) if driver.family().design == Design::Plain => {
                let mut judging = Judging {
                    driver,
                    meaning,
                    reached,
                };
                judging.reworked(&opened, played, steps)
            }
            _ => Ok(()),
        };
        if let Some(inherited) = inherited_in(played, driver) {
            if self.settled {
                self.opened_settled = Some(inherited.clone());
            }
            self.inherited.push(inherited);
        }
        self.settled = driver.settled();
        judged
    }

    /// What a later verdict reads of the work checks, named by `names`:
    /// on a design whose work is judged (`Design::Plain`), whether the core
    /// was settled, the inheriting `Open` P8 judges at the next run, with
    /// the work done since just before it, and the volume of each box the
    /// kernel made, which P7 reads. The inheriting `Open`s of the session
    /// are left out: only a count reads them.
    pub fn account(&self, driver: &Driver, names: &Names) -> WorkAccount {
        if driver.family().design != Design::Plain {
            return WorkAccount::default();
        }
        let opened_settled = self.opened_settled.as_ref();
        let sides = driver.watch().sides_in_order().into_iter();
        WorkAccount {
            settled: self.settled,
            opened_settled: opened_settled.map(|opened| opened.account(driver, names)),
            volumes_made: sides.map(|side| side.pow(3)).collect(),
        }
    }

    /// At the rest that opens the closing probe, on `driver`: P7 where the
    /// family's design is plain.
    pub fn at_rest_before_the_probe(
        &self,
        driver: &Driver,
        meaning: &mut Meaning,
        reached: &mut Reached,
    ) -> Result<(), Fault> {
        let family = driver.family();
        if !family.design.is_plain() {
            return Ok(());
        }
        let mut judging = Judging {
            driver,
            meaning,
            reached,
        };
        let needed = judging.volumes_needed(driver.held_demands());
        for inherited in &self.inherited {
            let careless = judging.careless_box_possible(inherited, &needed);
            judging.reached.add_if(Count::CarelessBoxPossible, careless);
        }
        let sides = driver.watch().sides_in_order().into_iter();
        let unneeded: Vec<i64> = sides
            .filter(|side| !needed.contains(&side.pow(3)))
            .collect();
        match unneeded.first() {
            Some(side) => Err(Fault::UnneededBox {
                side: *side,
                needed_volumes: needed.into_iter().collect(),
            }),
            None => Ok(()),
        }
    }
}

impl Inherited {
    /// The `Open` as an account holds it, its work before it as the work
    /// done since, and the faults spent before it as whether one was spent
    /// since, which is all P8 reads of them.
    fn account(&self, driver: &Driver, names: &Names) -> InheritedAccount {
        let Inherited {
            request,
            asks,
            on,
            from,
            kept_by,
            before,
            faults_spent,
        } = self;
        InheritedAccount {
            request: names.request(*request),
            asks: *asks,
            on: names.snapshot(*on),
            from: names.snapshot(*from),
            kept_by: kept_by.clone(),
            spent: Spent::since(driver, before),
            fault_spent_since: driver.counts().faults_spent > *faults_spent,
        }
    }
}

/// What a later verdict reads of the work checks: `WorkCheck::account`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct WorkAccount {
    settled: bool,
    opened_settled: Option<InheritedAccount>,
    volumes_made: BTreeSet<i64>,
}

/// An inheriting `Open` as an account holds it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct InheritedAccount {
    request: RequestName,
    asks: Asks,
    on: SnapshotName,
    from: SnapshotName,
    kept_by: BTreeSet<ModelPath>,
    spent: Spent,
    fault_spent_since: bool,
}

/// An `Open` that inherited, as the reference reads it: the snapshot it
/// is on, the one it was edited from, what it asked, and what the live
/// requests there demanded and were not told pending.
#[derive(Debug, Clone)]
pub struct InheritingOpen {
    pub on: SnapshotNo,
    pub from: SnapshotNo,
    pub asks: Asks,
    pub kept_by: BTreeSet<ModelPath>,
}

/// The `Open` `played` made, if it inherited, as the reference reads it.
pub fn inheriting_open(played: &Played, driver: &Driver) -> Option<InheritingOpen> {
    let Step::Move(Move::Open { .. }) = played.step else {
        return None;
    };
    let opened = played.opened?;
    let from = opened.inherited_from?;
    let family = driver.family();
    let on_source = played.live.iter().filter(|live| live.on == from);
    let kept_by = on_source.flat_map(|live| {
        let demanded = family.paths(live.asks).iter();
        demanded.filter(|path| !live.pending.contains(*path))
    });
    Some(InheritingOpen {
        on: opened.on,
        from,
        asks: driver.request(opened.request).asks,
        kept_by: kept_by.cloned().collect(),
    })
}

/// What the rule's stated exception may excuse after a demand that asks
/// `asks` on `on`, edited from `from`, where the live requests on `from`
/// demand `kept_by` (`Meaning::excusable`): `from` and each snapshot it was
/// edited from, in turn, are its sources.
pub fn excusable(driver: &Driver, meaning: &mut Meaning, open: &InheritingOpen) -> Excusable {
    let mut sources = vec![driver.inputs(open.from)];
    let mut at = open.from;
    while let Some(earlier) = driver.inherited(at) {
        sources.push(driver.inputs(earlier));
        at = earlier;
    }
    let demand = driver.family().paths(open.asks);
    meaning.excusable(&sources, &open.kept_by, driver.inputs(open.on), demand)
}

/// The `Open` `played` made, if it inherited.
fn inherited_in(played: &Played, driver: &Driver) -> Option<Inherited> {
    let open = inheriting_open(played, driver)?;
    let opened = played.opened?;
    Some(Inherited {
        request: opened.request,
        asks: open.asks,
        on: open.on,
        from: open.from,
        kept_by: open.kept_by,
        before: played.before.work.clone(),
        faults_spent: played.before.faults_spent,
    })
}

/// A session's steps judged on the snapshots of a driver, counted into a
/// walk's counts.
struct Judging<'a, 'f> {
    driver: &'a Driver<'f>,
    meaning: &'a mut Meaning,
    reached: &'a mut Reached,
}

impl Judging<'_, '_> {
    /// P8 and nothing done over the run `run`, the last of `steps`, which
    /// followed at once `opened`, unless a transient fault was spent from
    /// the open to the rest. The skip is conservative, losing a judgment
    /// where the section that spent it failed no run: P8 also judges
    /// sessions whose runs are not logged, so it cannot read the run log's
    /// failures outside the inputs.
    fn reworked(&mut self, opened: &Inherited, run: &Played, steps: &[Step]) -> Result<(), Fault> {
        if run.after.faults_spent > opened.faults_spent {
            return Ok(());
        }
        let family = self.driver.family();
        let (source, edited) = (
            self.driver.inputs(opened.from),
            self.driver.inputs(opened.on),
        );
        let demand = family.paths(opened.asks);
        let rework = self.meaning.rework(source, &opened.kept_by, edited, demand);
        let bound = rework.bound();
        let downstream = u64::try_from(rework.downstream.len()).expect("a count fits u64");
        self.reached
            .add_if(Count::BoundBelowDownstream, bound < downstream);
        self.reached.add_if(Count::BoundOfNothing, bound == 0);
        let spent = run.after.work.since(&opened.before);
        let measures = [
            (Measure::IndexEntriesTouched, spent.touched),
            (Measure::StoreLookups, spent.lookups),
        ];
        for (measure, measured) in measures {
            let session = || in_words(family, steps).steps;
            self.reached.measured(measure, measured, bound, session);
        }
        let request = opened.request;
        // The stated exception is worked out only past the bound: it can
        // only lift a fault (`RunsCheck`'s allowance is judged alike).
        let excused = match spent.resolved > bound {
            false => 0,
            true => {
                let open = InheritingOpen {
                    on: opened.on,
                    from: opened.from,
                    asks: opened.asks,
                    kept_by: opened.kept_by.clone(),
                };
                excusable(self.driver, self.meaning, &open).paths()
            }
        };
        if spent.resolved > bound + excused {
            return Err(Fault::PastTheBound {
                request,
                resolved: spent.resolved,
                unreached: rework.unreached.iter().map(shown).collect(),
                changed: rework.changed.iter().map(shown).collect(),
                excused,
            });
        }
        let nothing_done = spent.resolved == 0 && spent.runs() == 0 && spent.lookups == 0;
        if rework.nothing_changed() && !nothing_done {
            return Err(Fault::WorkWhereNothingChanged { request, spent });
        }
        Ok(())
    }

    /// The volume of each box the reference makes for a demand of `held`
    /// on its snapshot.
    fn volumes_needed(&mut self, held: &[HeldDemand]) -> BTreeSet<i64> {
        let mut needed = BTreeSet::new();
        for HeldDemand { on, asks } in held {
            let demand = self.driver.family().paths(*asks);
            let boxes = self.meaning.boxes_for(self.driver.inputs(*on), demand);
            needed.extend(boxes.values().copied());
        }
        needed
    }

    /// Whether `inherited` gave a box its source's live demands needed a
    /// volume its own demand needs no box of, and nor does any demand of
    /// the session (`needed`): one a careless core would make.
    fn careless_box_possible(&mut self, inherited: &Inherited, needed: &BTreeSet<i64>) -> bool {
        let family = self.driver.family();
        let source = self.driver.inputs(inherited.from);
        let edited = self.driver.inputs(inherited.on);
        let demand = family.paths(inherited.asks);
        let wanted: BTreeSet<i64> = self
            .meaning
            .boxes_for(edited, demand)
            .values()
            .copied()
            .collect();
        let left = self.meaning.boxes_for(source, &inherited.kept_by);
        let left: Vec<ModelPath> = left.keys().cloned().collect();
        left.iter().any(|path| {
            let before = self.meaning.answer(source, path);
            match self.meaning.answer(edited, path) {
                Seen::Shape { volume } if Seen::Shape { volume } != before => {
                    !wanted.contains(&volume) && !needed.contains(&volume)
                }
                _ => false,
            }
        })
    }
}

mod tests {
    use super::WorkCheck;
    use crate::snapshot_function::driver::{Driver, Played};
    use crate::snapshot_function::families::two_cells_one_reading_the_other;
    use crate::snapshot_function::family::SnapshotNo;
    use crate::snapshot_function::judge::Fault;
    use crate::snapshot_function::meaning::Meaning;
    use crate::snapshot_function::moves::{Allowed, LOWEST, Move, On, RequestNo, Step};
    use crate::snapshot_function::reached::Reached;
    use crate::toy;

    /// What the work checks find at a run to rest whose record shows the
    /// work `spend` adds, after a request for [x] run to rest and one for
    /// [x] on the edit of u, which nothing reads, played on a core; and
    /// that work.
    fn run_after_an_edit_nothing_reads(
        spend: fn(&mut toy::Work),
    ) -> (Result<(), Fault>, toy::Work) {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        let (mut meaning, mut reached) = (Meaning::default(), Reached::default());
        let mut work = WorkCheck::default();
        let x = family.demand_labelled("[x]");
        let on = |on| Move::Open {
            on,
            demand: x,
            priority: LOWEST,
            budget: Allowed::Unbounded,
        };
        let on_u = On::Edited {
            from: SnapshotNo(0),
            edit: family.edit_labelled("u := 1"),
        };
        let mut steps = Vec::new();
        let mut opened = None;
        for step in [on(On::Held(SnapshotNo(0))), Move::Run, on(on_u)].map(Step::Move) {
            let played = driver.play(step);
            steps.push(step);
            let worked = work.step(&played, &driver, &mut meaning, &mut reached, &steps);
            worked.expect("nothing is judged before the run");
            opened = Some(played);
        }
        let opened = opened.expect("three steps were played");
        let before = opened.after;
        let mut after = before.clone();
        spend(&mut after.work);
        let spent = after.work.since(&before.work);
        let run = Played {
            step: Step::Move(Move::Run),
            told: Vec::new(),
            disagreed: Vec::new(),
            turned: None,
            woken: None,
            before,
            after,
            live: opened.live.clone(),
            opened: None,
        };
        steps.push(run.step);
        let judged = work.step(&run, &driver, &mut meaning, &mut reached, &steps);
        (judged, spent)
    }

    #[test]
    fn no_work_where_nothing_read_changed_passes() {
        let (judged, _) = run_after_an_edit_nothing_reads(|work| work.touched += 3);
        assert_eq!(judged, Ok(()));
    }

    #[test]
    fn a_path_resolved_where_the_edit_changed_nothing_read_breaks_p7c() {
        let (judged, _) = run_after_an_edit_nothing_reads(|work| work.resolved += 1);
        let expected = Fault::PastTheBound {
            request: RequestNo(1),
            resolved: 1,
            unreached: Vec::new(),
            changed: Vec::new(),
            excused: 0,
        };
        assert_eq!(judged, Err(expected));
    }

    #[test]
    fn a_store_probe_where_nothing_read_changed_breaks_nothing_done() {
        let (judged, looked_up) = run_after_an_edit_nothing_reads(|work| work.lookups += 1);
        assert_eq!(looked_up.lookups, 1);
        let expected = Fault::WorkWhereNothingChanged {
            request: RequestNo(1),
            spent: looked_up,
        };
        assert_eq!(judged, Err(expected));
    }
}
