//! One session of a walk: its core, driven by a host's moves, with the
//! checks that judge each step, and the closing probe.

use reify_eval_core::{Builder, Fingerprint};

use super::account::Account;
use super::driver::{Driver, Played};
use super::family::Family;
use super::judge::{
    Fault, Mismatch, judged, last_finals_judged, readers_judged, store_size_judged,
};
use super::meaning::Meaning;
use super::moves::{Move, Step};
use super::reached::{Census, Count, Reached};
use super::released;
use super::runs::{Oracle, RunsCheck};
use super::work::WorkCheck;

/// The state a session is in: its core's fingerprint and its account's
/// digest.
pub type State = (Fingerprint, u128);

/// The kinds each session's core registers beside the probe.
#[derive(Clone, Copy)]
pub enum Kinds {
    /// Every toy kind, each and the probe logged.
    Logged,
    /// Those the builder registers, and the probe, none logged.
    Given(fn() -> Builder),
}

/// One session's core and what it has played.
pub struct Session<'f> {
    pub driver: Driver<'f>,
    census: Census,
    pub work: WorkCheck,
    pub runs: RunsCheck,
    steps: Vec<Step>,
    /// How many of the steps are the session's moves; those after are the
    /// closing probe's.
    moves: usize,
}

impl<'f> Session<'f> {
    pub fn new(family: &'f Family, kinds: Kinds, moves: usize) -> Self {
        let driver = match kinds {
            Kinds::Logged => Driver::logged(family),
            Kinds::Given(kinds) => Driver::new(family, kinds()),
        };
        Self {
            driver,
            census: Census::default(),
            work: WorkCheck::default(),
            runs: RunsCheck::default(),
            steps: Vec::new(),
            moves,
        }
    }

    /// Makes `step`, judged by P1 to P5, P10 and P11, the work checks, the
    /// run checks and T10's rules after a step, and counted.
    pub fn play(
        &mut self,
        step: Step,
        meaning: &mut Meaning,
        reached: &mut Reached,
    ) -> Result<Played, Box<Mismatch>> {
        let played = self.driver.play(step);
        self.steps.push(step);
        judged(&played, &self.driver, meaning).map_err(|fault| self.mismatch(fault))?;
        let observed = last_finals_and_store_size(&played, &self.driver, meaning, reached);
        observed.map_err(|fault| self.mismatch(fault))?;
        self.census.count(&played, &self.driver, meaning, reached);
        let worked = self
            .work
            .step(&played, &self.driver, meaning, reached, &self.steps);
        worked.map_err(|fault| self.mismatch(fault))?;
        let ran = self
            .runs
            .step(&played, &self.driver, meaning, reached, &self.steps);
        ran.map_err(|fault| self.mismatch(fault))?;
        released::after(step, &self.driver).map_err(|fault| self.mismatch(fault))?;
        Ok(played)
    }

    /// The state the session is in, as a walk merges it: the fingerprint
    /// of the core's state and the digest of the account; none where
    /// either is missing.
    pub fn state(&self) -> Option<State> {
        let account = Account::of(&self.driver, &self.work, &self.runs)?;
        Some((self.driver.state_fingerprint()?, account.digest()))
    }

    pub fn mismatch(&self, fault: Fault) -> Box<Mismatch> {
        let family = self.driver.family();
        Box::new(Mismatch::new(family, &self.steps, self.moves, fault))
    }

    /// The closing probe (P6): the core run to rest, where the work checks
    /// judge the boxes made and the run checks what ran and was filed; on
    /// each snapshot the host still holds, in the order made, a request for
    /// every compared path, run to rest; every request ended; the core
    /// drained; then the session's end (`ended`), which lets go of the core.
    pub fn close(
        self,
        meaning: &mut Meaning,
        oracle: &mut Oracle,
        reached: &mut Reached,
    ) -> Result<(), Box<Mismatch>> {
        self.close_observed(meaning, oracle, reached, |_, _| {})
    }

    /// As `close`, giving `observe` what each of its steps showed, with
    /// the host after it.
    pub fn close_observed(
        mut self,
        meaning: &mut Meaning,
        oracle: &mut Oracle,
        reached: &mut Reached,
        mut observe: impl FnMut(&Played, &Driver),
    ) -> Result<(), Box<Mismatch>> {
        let played = self.play(Step::Move(Move::Run), meaning, reached)?;
        observe(&played, &self.driver);
        let boxes = self
            .work
            .at_rest_before_the_probe(&self.driver, meaning, reached);
        boxes.map_err(|fault| self.mismatch(fault))?;
        let ran =
            self.runs
                .at_rest_before_the_probe(&self.driver, meaning, oracle, reached, &self.steps);
        ran.map_err(|fault| self.mismatch(fault))?;
        let probes = self.driver.held().into_iter();
        let probes = probes.flat_map(|snapshot| [Step::Probe(snapshot), Step::Move(Move::Run)]);
        for step in probes {
            let played = self.play(step, meaning, reached)?;
            observe(&played, &self.driver);
        }
        let ends = self.driver.unended().into_iter();
        let ends = ends.map(|request| Step::Move(Move::End { request }));
        for step in ends.chain([Step::Drain]) {
            let played = self.play(step, meaning, reached)?;
            observe(&played, &self.driver);
        }
        self.ended(reached)
    }

    /// The session's end, after the closing drain: P9's readers judged on
    /// each snapshot the host holds, and P10's recount of the store's size;
    /// then T10's end, which lets go of the core.
    fn ended(self, reached: &mut Reached) -> Result<(), Box<Mismatch>> {
        let checked = readers_judged(&self.driver).map_err(|fault| self.mismatch(fault))?;
        reached.add(Count::ReadersChecked, checked);
        store_size_judged(&self.driver).map_err(|fault| self.mismatch(fault))?;
        let Session {
            driver,
            census: _,
            work: _,
            runs: _,
            steps,
            moves,
        } = self;
        let family = driver.family();
        let ended = released::in_the_end(driver);
        ended.map_err(|fault| Box::new(Mismatch::new(family, &steps, moves, fault)))
    }
}

/// P11 beside each answer `played` told, and P10 after a `Trim`, on
/// `driver`, counted into `reached`.
fn last_finals_and_store_size(
    played: &Played,
    driver: &Driver,
    meaning: &mut Meaning,
    reached: &mut Reached,
) -> Result<(), Fault> {
    let last = last_finals_judged(played, driver, meaning)?;
    reached.add(Count::LastFinalGiven, last.given);
    reached.add(
        Count::LastFinalBesideAnIntermediate,
        last.beside_an_intermediate,
    );
    reached.add(Count::LastFinalBesideAPending, last.beside_a_pending);
    if played.step == Step::Move(Move::Trim) {
        let held = store_size_judged(driver)?;
        let trimmed = played.after.trimmed > played.before.trimmed;
        reached.add_if(Count::StoreSizeRecounted, trimmed && held);
    }
    Ok(())
}
