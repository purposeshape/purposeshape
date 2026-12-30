//! The core as a host drives it: snapshots in, requests opened and ended,
//! events out. One thread drives it at a time, through `&mut self`.

use crate::budget::Budget;
use crate::counters::Counters;
use crate::demand::Demand;
use crate::engine::OutsideEngine;
use crate::event::Event;
use crate::executor::{Executor, Turn};
use crate::fingerprint::Fingerprint;
use crate::input::{Input, InputKey};
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::reach::ResourceReach;
use crate::read::Read;
use crate::requests::Request;
use crate::snapshot::Snapshot;
use crate::store::{Store, StoredResult};
use crate::wake::WakeHandle;

pub struct Core {
    executor: Executor,
}

impl Core {
    pub(crate) fn new(executor: Executor) -> Self {
        Self { executor }
    }

    /// A snapshot of `inputs`, made by this core (contract 2.4, 3.1). It
    /// was edited from nothing, so its first request inherits nothing
    /// (contract 4.4); `Snapshot::edit` makes one that may.
    pub fn snapshot(&mut self, inputs: impl IntoIterator<Item = (InputKey, Input)>) -> Snapshot {
        self.executor.snapshot(inputs)
    }

    /// Opens a request on `snapshot` for the answers at the paths `demand`
    /// names, which may spend `budget` (contract 7.6). A paths budget counts
    /// the paths the core starts to work out while the request waits for
    /// them, whether a body runs for the path or its result is in the
    /// store; each is charged to every live request then waiting for it. A
    /// path already answered in the snapshot costs nothing. So whether a
    /// budget ends a request depends on what the core already holds, and on
    /// what other requests have caused. The path that would be one more
    /// than the budget allows ends the request instead, told as one
    /// `Event::Ended` with `RequestError::PathsBudgetExhausted`, and the
    /// work no other live request waits on is dropped.
    ///
    /// A time budget (`Budget::with_time`) is a stopwatch on the clock the
    /// host gives with it. It runs only while the request is owed an
    /// answer: a request told every path it demands, final or pending,
    /// spends nothing, and replacing its demand does not start the time
    /// again. The time it waits for the confirmation of what its snapshot
    /// inherited (below) counts. Once that is more than its limit, the
    /// request is ended as a paths budget ends one, with
    /// `RequestError::TimeBudgetExhausted`. The core has no timer of its
    /// own: it reads the clock between the steps of its work, so a request
    /// can run over by the length of a section that cannot be interrupted,
    /// and a host blocked in `wait` learns of the end once a section is
    /// delivered or the wake handle is used.
    ///
    /// A store budget (`Budget::with_store_memory`) bounds the whole store
    /// while the request is live, whichever request filed what: when the
    /// request opens and after each result is filed, the store trims what
    /// nothing live holds (`trim`), results reached only from trials first
    /// (contract 5.5) and then, as the store chooses, those least recently
    /// reached, until it fits. Where trimming all it may would not be
    /// enough, the request is ended and nothing is trimmed for it, the
    /// tightest budget first, then in the order the requests were opened,
    /// told as one `Event::Ended` with
    /// `RequestError::StoreBudgetExhausted`, as a paths budget ends one.
    ///
    /// Each path is demanded at a priority (`Demand::at`). Among work ready
    /// at the same time, what a path of a higher priority needs starts
    /// first, whichever request demands it and whatever else waits on it;
    /// at one priority, work starts in the order it became ready. That is
    /// all a priority promises: it changes no answer, except through a
    /// result that is not deterministic (contract 11, G0), and it stops no
    /// work that runs already, so a section handed to its resource is
    /// served there in its turn. It starts no work that would not be started
    /// without it, unless a request is ended, by the host or by a budget, or
    /// its demand is replaced, with work left to do: the priorities then
    /// decide which of that work had started.
    /// The work that confirms what an edited snapshot inherited (below) runs
    /// at the highest priority at which a live request still waits for an
    /// inherited answer there. Two things a priority does not do there
    /// (contract 10): it does not order the inherited entries, which are
    /// confirmed one at a time in the order of contract 4.4; and it does not
    /// start the next of them ahead of work that is ready, so an inherited
    /// answer that a high priority waits for can wait behind ready work of
    /// a low one.
    ///
    /// A request keeps its demand, and what its answers read, until the
    /// host or its budget ends it or its demand is replaced
    /// (`replace_demand`). The first request on a snapshot made by
    /// `Snapshot::edit` takes what the new snapshot inherits (contract
    /// 4.4): of what is kept then on the snapshot it was edited from, if
    /// that one still has its index and a live request is on it, whether
    /// or not that request has been answered in full or that one's own
    /// inherited entries confirmed, and whatever limit settings the two
    /// hold, the entries this request demands and those an inherited
    /// entry's recorded reads keep; an entry whose check may come out
    /// otherwise under the new settings is removed. What it inherits is confirmed outward from what the edit
    /// changed, and is answered again only where a read differs.
    ///
    /// # Panics
    ///
    /// If another core made `snapshot`, or if a limit setting of `snapshot`
    /// is not a u64.
    pub fn evaluate(&mut self, snapshot: &Snapshot, demand: Demand, budget: Budget) -> Request {
        self.executor.evaluate(snapshot, demand, budget)
    }

    /// Replaces what `request` demands with `demand` (contract 2.4). A path
    /// newly demanded is answered as `evaluate` answers one: told at once
    /// where the snapshot has answered it, otherwise once it is answered,
    /// and kept from then on. A path still demanded is not told again; what
    /// it still needs is worked out at the priority it has now. A
    /// path no longer demanded is told nothing more and leaves what the
    /// request keeps, so a snapshot edited afterwards does not inherit it
    /// through this request (contract 4.4); the work no live request still
    /// waits on is dropped, as `end` drops it (contract 4.1). Replacing the
    /// demand of a request the core has already ended does nothing.
    ///
    /// # Panics
    ///
    /// If another core opened `request`.
    pub fn replace_demand(&mut self, request: &Request, demand: Demand) {
        self.executor.replace_demand(request, demand);
    }

    /// Ends `request`, dropping every node in progress that no live request
    /// still waits on, directly or through what it reads (contract 10); a
    /// running section such a body started is told through `cancelled`, and
    /// what it makes is released when it is delivered. Its demand, as last
    /// replaced, is released: what only it kept is no longer inherited by a
    /// later snapshot. A snapshot that already inherited from its snapshot
    /// keeps what it took, so ending the request afterwards drops only the
    /// work nothing else needs. Ending the last live request on a snapshot while
    /// what it inherited is still being confirmed leaves the snapshot able
    /// to answer, but no snapshot edited from it inherits from it. Ending a
    /// request the core has already ended does nothing.
    ///
    /// # Panics
    ///
    /// If another core opened `request`.
    pub fn end(&mut self, request: Request) {
        self.executor.end(request);
    }

    /// The answers, progress notes and request endings given since the last
    /// call, in the order they were given; in the debug mode, also each
    /// disagreement found re-deriving an answer told. An answer is final;
    /// pending, where the core gave the path up for a failure outside the
    /// inputs, with the last final result the path had; or intermediate,
    /// before either of those (`Answer`). A request told a path pending,
    /// while it still demands it, is told its final answer when its
    /// snapshot comes to have one, and nothing else there before that. A
    /// partial and a progress note a body or its section sends are told for
    /// its node and for each lookup joined to its run, each at its own
    /// path, where that node is in a snapshot's own state, and for nothing
    /// under a view. Told for a node, a note goes to every live request
    /// that wants it or a node waiting on it, directly or through other
    /// waits, a joined lookup's wait on its run not being such a wait.
    pub fn take_events(&mut self) -> Vec<Event> {
        self.executor.take_events()
    }

    /// Runs every body that is ready until none is, one that a demand of a
    /// higher priority needs before the others (`evaluate`). Never blocks.
    /// If then no section is running either, every ring of waits is answered
    /// "cycle" (contract 7.7) and what that makes ready is run, until no
    /// body is ready and no ring is left.
    pub fn turn(&mut self) -> Turn {
        self.executor.turn()
    }

    /// Blocks until one running section is delivered to its body or a wake
    /// is taken (`wake_handle`), then takes a turn. A wake no `wait` has
    /// taken makes this one return without blocking, with no section
    /// delivered; several wakes before one `wait` are one. With no section
    /// running there is nothing to block for.
    pub fn wait(&mut self) -> Turn {
        self.executor.wait()
    }

    /// A handle that makes a `wait` return, for another thread to use while
    /// the host is blocked in one, so that the host can deliver an edit: it
    /// opens a request on the edited snapshot and ends the older one.
    pub fn wake_handle(&self) -> WakeHandle {
        self.executor.wake_handle()
    }

    /// Turns and waits until no section is running. A wake does not cut it
    /// short, and stays owed to the next `wait`; so in `drain`.
    pub fn run(&mut self) {
        self.executor.run();
    }

    /// Runs until no section is running, nothing a section produced is
    /// waiting to be delivered, and no release is waiting to run.
    pub fn drain(&mut self) {
        self.executor.drain();
    }

    /// Adds resource `R` on a thread of its own; `make` runs there, so `R`
    /// need not be `Send`. The resource is in a reach of its own, so it
    /// reaches only the things it made (see `add_resource_in`).
    ///
    /// `make` returns the resource with the outside engine it calls: the
    /// engine's name and version, read from the library loaded where it
    /// tells them, otherwise given through the closure, or
    /// `OutsideEngine::none()` for a resource that calls none
    /// (contract 5.5). A section a body asks for on `R` puts that engine
    /// into the body's key (contract 5.1, 5.3), so a stored result is
    /// found only on a core whose resource of type `R` states the same
    /// engine. The call returns once the resource is made. A make that
    /// panics leaves the resource dead, stating no engine.
    ///
    /// # Panics
    ///
    /// If the core already has a resource of type `R`.
    pub fn add_resource<R: 'static>(
        &mut self,
        make: impl FnOnce() -> (R, OutsideEngine) + Send + 'static,
    ) {
        self.executor.add_resource(&ResourceReach::new(), make);
    }

    /// Adds resource `R` as `add_resource` does, in `reach`: it reaches
    /// every thing held in a resource of type `R` added in `reach`, on any
    /// core, so a section on it may use such a thing.
    ///
    /// # Panics
    ///
    /// If the core already has a resource of type `R`.
    pub fn add_resource_in<R: 'static>(
        &mut self,
        reach: &ResourceReach,
        make: impl FnOnce() -> (R, OutsideEngine) + Send + 'static,
    ) {
        self.executor.add_resource(reach, make);
    }

    /// Trims the store (contract 2.4, 5.5): every result that nothing holds
    /// leaves it, with the steps of the store's lookup and the records of
    /// what a view-opener's trials rested on that lead only to it, and so
    /// does a result that only another result the trim removes held. A
    /// value is held by an entry of a live snapshot's index, or of a view
    /// open there, by a running body that read it, by another stored result
    /// that refers to it, by an answer the host keeps, or by another store
    /// sharing it (`selected_store`); a failure or an absent outcome, by
    /// such an entry answering with its content.
    /// A thing a trimmed result held inside a resource goes back to the
    /// resource's thread and is released there (`drain` waits for it). A
    /// later request finds no trimmed result, and runs its body again.
    pub fn trim(&mut self) {
        self.executor.trim();
    }

    /// What the core has counted (contract 2.4), for tests to assert on in
    /// place of time.
    pub fn counters(&self) -> &Counters {
        self.executor.counters()
    }

    /// What the store holds costs it, in estimated bytes (contract 2.4,
    /// 7.6): the unit of a request's store budget. Each value counts at
    /// its kind's `size` and each state kept beside a result at the bytes
    /// given to `Cx::keep`, once however many stored results share it; a
    /// failure or an absent outcome counts the bytes the store holds for
    /// it; the requests and records that lead to results count nothing. It
    /// does no evaluation and moves no counter.
    pub fn store_size(&self) -> u64 {
        self.executor.store_size()
    }

    /// What the answer at `path` in `snapshot` read, in the order it was
    /// read (PRD 5.2, 12.2): each place its body asked for, or the stored
    /// requests a lookup that found it followed, resolved, the declaration
    /// of each declarer a passed binding walked through before the place
    /// the binding reached. Among these, a child the answer's run or lookup
    /// declared is told as `Read::Child` at its step, not as the answer at
    /// its path, and the path's own declaration, which the core reads to
    /// work the path out, is not listed. For a node that opened a view,
    /// what it read through its views is not listed: the places it read
    /// itself come first, then each member of what its trials rested on
    /// (contract 6) as the place it names, once, in the order first read,
    /// a member that can name its own declaration; none follows where that
    /// was not recorded. Nothing is listed for a path with no final answer
    /// in `snapshot`: one never asked there, or whose inherited answer is
    /// not confirmed yet (contract 4.4). It does no evaluation and moves no
    /// counter.
    ///
    /// # Panics
    ///
    /// If another core made `snapshot`.
    pub fn reads(&self, snapshot: &Snapshot, path: &Path) -> Vec<Read> {
        self.executor.reads(snapshot, path)
    }

    /// The last final result the path at `path` had, for display
    /// (contract 9: a pending answer carries "the last result this path
    /// had, if any, for display"; contract 2.4): the outcome of the most
    /// recent final answer the core gave there, in any snapshot of the
    /// session, outside any view, if the core still holds its result. It is
    /// what `Answer::Pending` carries as `last`. The core holds it weakly,
    /// so it is none where the result was trimmed, as for a path never
    /// answered, answered only under a view, or never met; it is never an
    /// intermediate outcome. A typed read is the outcome's `downcast`, as
    /// for answers. It does no evaluation, moves no counter and tells no
    /// event.
    pub fn last_final(&self, path: &Path) -> Option<Outcome<Erased>> {
        self.executor.last_final(path)
    }

    /// The paths of the answers in `snapshot` that read the place at
    /// `path`, each once, sorted: the inverse of `reads` over the paths
    /// answered in `snapshot`. An answer whose `reads` has an `Answer` or a
    /// `Declaration` naming `path`, or a `Child` at the step from it down
    /// to `path`, read it; a path with no final answer in `snapshot` reads
    /// nothing. It does no evaluation and moves no counter. Its cost grows
    /// with the answers of `snapshot`, which it scans (PRD 12.1 rule 1),
    /// not with the readers it finds.
    ///
    /// # Panics
    ///
    /// If another core made `snapshot`.
    pub fn readers(&self, snapshot: &Snapshot, path: &Path) -> Vec<Path> {
        self.executor.readers(snapshot, path)
    }

    /// A fingerprint of the core's state, equal for two histories that
    /// reach the same state, for a test that walks a host's moves and
    /// skips a state it has seen (contract 2.4). Only a core built in the
    /// debug mode (`Builder::debug_mode`) answers; none otherwise, and none
    /// in a state the fingerprint does not describe, such as while events
    /// are untaken, which such a test never takes for another. It need not
    /// describe the core's id, kinds and settings, which are fixed when it
    /// is built; a fresh nonce, which equals nothing held, the marks one
    /// caused being described with each stored result; or the counters,
    /// which only measure.
    pub fn state_fingerprint(&self) -> Option<Fingerprint> {
        self.executor.state_fingerprint()
    }

    /// The core's results, as a store another core can be built on
    /// (`Builder::on_store`); the core is gone. The store carries the
    /// results it holds and nothing for an answer in no store, one whose
    /// run was filed nowhere (contract 6, "When nothing is filed"): a core
    /// built on it works such an answer out itself (contract 2.4, 5.6;
    /// Leo's ruling of 2026-12-17 on esc-11997-3). A result that holds a thing
    /// inside a resource stays good only beside this core's resource, which
    /// stays on its thread while the store holds its things (contract 5.5),
    /// or beside a resource of the same type in the same reach
    /// (`add_resource_in`): a section that reads the thing through its
    /// `Held` on a resource of its type outside that reach panics, naming
    /// both cores, and that resource is dead from then on (Leo's ruling of
    /// esc-10571-3, contract 5.5).
    pub fn into_store(self) -> Store {
        self.executor.into_store()
    }

    /// A new store holding each result `keep` accepts, with what leads to
    /// it, sharing those results with this core, which is left as it was.
    /// `keep` sees every stored result once, with its kind and whether it
    /// was claimed deterministic (PRD 5.2): a host can hand a new core the
    /// results that were not, so that the new core evaluates as this one
    /// did given those results. A view-opener whose trials took a result
    /// that is not deterministic is not deterministic, whatever its body
    /// claims, so where its run is filed its result is among them. The
    /// store carries nothing for an answer in no store, one whose run was
    /// filed nowhere (contract 6, "When nothing is filed"): a core built on
    /// it works such an answer out itself (contract 2.4, 5.6; Leo's ruling
    /// of 2026-12-17 on esc-11997-3). A result that holds a thing inside a
    /// resource stays good only where a resource can reach that thing, as
    /// with `into_store`: the thing names the core and the reach of the
    /// resource that made it, so a host that hands such a result to another
    /// core adds that core's resource of the same type in the same reach
    /// (`add_resource_in`), or leaves the result out. A section that reads
    /// the thing through its `Held` on a resource of its type outside that
    /// reach panics, naming both cores, and that resource is dead from then
    /// on (Leo's ruling of esc-10571-3, contract 5.5).
    pub fn selected_store(&self, keep: impl FnMut(&StoredResult) -> bool) -> Store {
        self.executor.selected_store(keep)
    }
}
