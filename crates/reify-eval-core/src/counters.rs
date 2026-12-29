//! What the core counts, for tests to assert on in place of time.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::kind_id::KindId;

#[derive(Debug, Default)]
pub struct Counters {
    body_runs: BTreeMap<KindId, u64>,
    display_runs: BTreeMap<KindId, DisplayRuns>,
    sections: u64,
    paths_resolved: u64,
    store_lookups: u64,
    index_entries_touched: u64,
    answers_rederived: u64,
    determinism_reruns: u64,
    reruns_not_compared_by_bits: u64,
    tolerance_reruns: u64,
    tolerance_reruns_not_judged: u64,
    results_trimmed: u64,
    cheap_parts_nobody_came_for: u64,
    cheap_parts_run_twice: u64,
    sections_started_again_after_a_request_ended: u64,
    bodies_dropped_for_want_of_a_demanded_path: BTreeMap<KindId, u64>,
    bookkeeping: Bookkeeping,
}

impl Counters {
    /// How many bodies of `kind` have been started.
    pub fn body_runs(&self, kind: KindId) -> u64 {
        self.body_runs.get(&kind).copied().unwrap_or(0)
    }

    /// The display runs of `kind` (contract 2.4, "display runs per kind";
    /// contract 9): how many bodies of it were run for display, to show a
    /// reader of a partial intermediate, and how many of those ran to their
    /// end. A display run is never a body run (contract 2.4, the counter
    /// of display runs; 9): it is work a fresh evaluation that saw no partial
    /// would not do, so `body_runs` never counts it.
    pub fn display_runs(&self, kind: KindId) -> DisplayRuns {
        self.display_runs.get(&kind).copied().unwrap_or_default()
    }

    /// How many sections have been started on a resource's thread.
    pub fn sections(&self) -> u64 {
        self.sections
    }

    /// How many times the core has worked out what a path is in a
    /// snapshot: a root from its snapshot input, any other path from its
    /// parent's final answer.
    pub fn paths_resolved(&self) -> u64 {
        self.paths_resolved
    }

    /// How many times the core has probed the store for what is filed at
    /// a key: each step of each lookup.
    pub fn store_lookups(&self) -> u64 {
        self.store_lookups
    }

    /// How many times the core has touched an entry of an index (contract
    /// 2.4, 11 G1): each answer filed in an index, fresh or answered again
    /// after an edit; each inherited entry a confirmation reads, once
    /// however that reading ends, among them each child whose declaration
    /// is compared and each reader looked at to decide whether an entry is
    /// re-checked; each inherited entry removed from its index before it
    /// was confirmed, whether passed over, left out of what a new snapshot
    /// inherits, or let go once nothing keeps it, as a demand is released
    /// or an answer filed again stops reading it; each entry of the kept
    /// set looked at because a limit setting changed; each entry of the
    /// kept set that a new snapshot's first request removes or takes in as
    /// it works out what stays, counted for whichever of its two ways of
    /// doing so finishes first (contract 4.4); and each kept entry raised
    /// above an answer it read that was filed lying higher than it, which
    /// moves it in the order a confirmation takes entries in. A first
    /// request that takes the kept set whole, or takes a remembered result,
    /// removes and takes in none so. Confirming an inherited entry files no
    /// new answer, so it counts only as the read. Telling a request an
    /// answer, and keeping count of what is kept and of who read what,
    /// touch no entry: an answer no longer kept stays in its index.
    pub fn index_entries_touched(&self) -> u64 {
        self.index_entries_touched
    }

    /// How many final answers the debug mode re-derived and gave a verdict
    /// on (`Builder::debug_mode`); none with it off. The re-derivation
    /// moves no other counter: it probes the store without counting a
    /// lookup.
    pub fn answers_rederived(&self) -> u64 {
        self.answers_rederived
    }

    /// How many runs that claimed their result deterministic the debug mode
    /// ran again to check the claim (`Builder::rerun_claims`); none unset.
    /// A re-run moves no other counter: its body is not counted as a run,
    /// and what it reads is given it from its first run, so it looks
    /// nothing up and touches no index entry.
    pub fn determinism_reruns(&self) -> u64 {
        self.determinism_reruns
    }

    /// How many of those re-runs ended claiming determinism with a value
    /// its kind does not hash by value, having made every request their
    /// first run made: the core holds no bits of such a value it can see,
    /// so of such a re-run only the requests were compared (contract 5.6).
    /// A re-run that ended with a failure or absent is compared by its
    /// content, and one that ended otherwise is reported, so neither is
    /// counted. Counting one moves no other counter.
    pub fn reruns_not_compared_by_bits(&self) -> u64 {
        self.reruns_not_compared_by_bits
    }

    /// How many runs that returned last time's value again the debug mode
    /// ran again cold, to ask their kind whether that value is within its
    /// tolerance of the cold one (`Builder::rerun_returned_again`); none
    /// unset. A re-run moves no other counter: its body is not counted as
    /// a run, and what it reads is given it from its first run, so it looks
    /// nothing up and touches no index entry.
    pub fn tolerance_reruns(&self) -> u64 {
        self.tolerance_reruns
    }

    /// How many of those re-runs the debug mode could not judge: the kind
    /// could not say (`Kind::within_tolerance` gave none, as a kind that
    /// states no tolerance does), or the re-run asked what its run was not
    /// answered, or it ended with a failure outside the inputs, so it
    /// reached no cold outcome on its run's answers. Counting one moves no
    /// other counter.
    pub fn tolerance_reruns_not_judged(&self) -> u64 {
        self.tolerance_reruns_not_judged
    }

    /// How many results trimming has removed from the store (contract
    /// 5.5): each result nothing live held, whether the host asked for a
    /// trim (`Core::trim`) or a store budget did.
    pub fn results_trimmed(&self) -> u64 {
        self.results_trimmed
    }

    /// How many steps the core has taken in its own bookkeeping between
    /// bodies that no other counter counts: each wait followed and each
    /// node visited to keep track of which work in progress is still
    /// awaited and to withdraw work that is not; each entry or recorded
    /// read examined to decide what a confirmation does next, beyond those
    /// that index entries touched already counts; each entry an unfinished
    /// confirmation had still to check, as the confirmation of a new
    /// snapshot takes it over; each step of the two ways in which a new
    /// snapshot's first request works out what stays (contract 4.4), a step
    /// handling one path, one entry or one recorded read, beyond the
    /// entries that index entries touched already counts; each entry a
    /// remembered result names as having left while an entry that stays
    /// still reads from it, as the confirmation takes it up; each recorded
    /// read of a kept answer, and of the answer filed in its place,
    /// compared to find which reads changed; and, outside those two ways,
    /// each keeper added to or taken from a path (a live demand on it, or a
    /// kept entry's read that keeps it), each link made or forgotten
    /// between a kept entry and what it read, and each kept entry let go
    /// that index entries touched does not count. Looking at each path a
    /// first request demands is not a step, and neither is emptying a kept
    /// set at once when its snapshot's last request ends.
    ///
    /// It counts too each kept reader looked at and not raised as an answer
    /// it read is filed, one raised being an index entry touched; each
    /// changed input the confirmation of a new snapshot takes over from an
    /// unfinished one; each step of an inherited value's children counted
    /// to decide whether a changed children setting comes out otherwise for
    /// it; and each entry of an open index and each stored result looked at
    /// to decide what a trim removes.
    // A ruled text, word for word. The first paragraph is the joint
    // definition Leo approved on 2026-12-23 (esc-12070-7 with
    // esc-11515-13), landed whole by task #11515 as the second of #12070
    // and #11515 to land; the second is the clause Leo approved as
    // written on 2026-12-24 (esc-11515-17). The tracked record is the
    // amendment-log row of contract 2.4 for these words.
    pub fn bookkeeping_steps(&self) -> u64 {
        self.bookkeeping.steps()
    }

    /// How many bodies a confirmation started for a node that, in the end,
    /// no demanded path waited on and nothing a demand keeps rested on. A
    /// body dropped before a costly step and a body that ran to its end
    /// both count. Counted once the matter is settled, once each.
    pub fn cheap_parts_nobody_came_for(&self) -> u64 {
        self.cheap_parts_nobody_came_for
    }

    /// How many bodies were started for a node whose body had been dropped
    /// earlier in the confirmation of the same snapshot because no demanded
    /// path waited on its node, the host having taken no demand away.
    pub fn cheap_parts_run_twice(&self) -> u64 {
        self.cheap_parts_run_twice
    }

    /// How many sections were started by a run standing at a key at which
    /// an earlier run was dropped while its own section was running, where
    /// that drop was made because a request ended: by the host
    /// (`Core::end`), by its paths or store budget, or by a change of its
    /// demand (`Core::replace_demand`). A run under a view that closed
    /// because the request's end dropped the view's opener is among them.
    /// Each counts the section that was running at a drop and is made
    /// again, as the second known limit of contract 10 makes it: not the
    /// sections that run had already finished, which are made again too.
    ///
    /// A drop for any other cause is not counted: a call dropped as it
    /// declares the child its last waiter waited through; a run dropped when
    /// the lookups joined to it are released at its request; a run withdrawn
    /// because its view closed for a reason other than a request's end; a
    /// failure outside the inputs; work dropped at a costly step it might
    /// not take (contract 4.4), which has no section running; and a body
    /// dropped because no demanded path waits on it any more for another
    /// reason, such as its reader having been answered again and gone
    /// another way (contract 10). Nor is a dropped run that had no section
    /// running, nor a section asked after a read through a view. One drop a
    /// change of demand makes is not counted either: where the new demand
    /// names a path below a node of a kind the core was not built with, and
    /// that node is worked out within the call, its failure outside the
    /// inputs drops what only the old demand kept before the change of
    /// demand would.
    ///
    /// Each drop accounts for one section started again at most, and what
    /// is remembered of the drops is bounded: the last 65,536 of them, over
    /// every path and key, so a section started again after that many later
    /// drops is not counted (`DroppedSections`). It is not
    /// `cheap_parts_run_twice`, which counts bodies started again after a
    /// drop for want of a demanded path.
    pub fn sections_started_again_after_a_request_ended(&self) -> u64 {
        self.sections_started_again_after_a_request_ended
    }

    /// How many bodies of `kind` have been dropped for want of a demanded
    /// path (contract 4.4): withdrawn at a costly step that no demanded
    /// path waited on, with the node and everything waiting on it. A test
    /// instrument, readable at any instant, which the run checks of the
    /// snapshot-function check read to excuse such a body and no other;
    /// like `answers_rederived` it is not among the counters of contract
    /// 2.4, and `cheap_parts_nobody_came_for` and `cheap_parts_run_twice`,
    /// counted once the matter is settled, say what became of each.
    pub fn bodies_dropped_for_want_of_a_demanded_path(&self, kind: KindId) -> u64 {
        self.bodies_dropped_for_want_of_a_demanded_path
            .get(&kind)
            .copied()
            .unwrap_or(0)
    }

    /// The tally `bookkeeping_steps` reads, for a reader that takes such
    /// steps to count them where it reads.
    pub(crate) fn bookkeeping(&self) -> Bookkeeping {
        self.bookkeeping.clone()
    }

    pub(crate) fn count_bookkeeping_steps(&self, count: u64) {
        self.bookkeeping.count(count);
    }

    pub(crate) fn count_body_run(&mut self, kind: KindId) {
        *self.body_runs.entry(kind).or_default() += 1;
    }

    /// Counts a display run of `kind`, which ran to its end where
    /// `ran_to_end`.
    pub(crate) fn count_display_run(&mut self, kind: KindId, ran_to_end: bool) {
        let runs = self.display_runs.entry(kind).or_default();
        runs.started += 1;
        runs.ran_to_end += u64::from(ran_to_end);
    }

    pub(crate) fn count_section(&mut self) {
        self.sections += 1;
    }

    pub(crate) fn count_path_resolved(&mut self) {
        self.paths_resolved += 1;
    }

    pub(crate) fn count_store_lookup(&mut self) {
        self.store_lookups += 1;
    }

    pub(crate) fn count_index_entry_touched(&mut self) {
        self.count_index_entries_touched(1);
    }

    pub(crate) fn count_index_entries_touched(&mut self, count: u64) {
        self.index_entries_touched += count;
    }

    pub(crate) fn count_answer_rederived(&mut self) {
        self.answers_rederived += 1;
    }

    pub(crate) fn count_determinism_rerun(&mut self) {
        self.determinism_reruns += 1;
    }

    pub(crate) fn count_rerun_not_compared_by_bits(&mut self) {
        self.reruns_not_compared_by_bits += 1;
    }

    pub(crate) fn count_tolerance_rerun(&mut self) {
        self.tolerance_reruns += 1;
    }

    pub(crate) fn count_tolerance_rerun_not_judged(&mut self) {
        self.tolerance_reruns_not_judged += 1;
    }

    pub(crate) fn count_results_trimmed(&mut self, count: u64) {
        self.results_trimmed += count;
    }

    pub(crate) fn count_cheap_part_nobody_came_for(&mut self) {
        self.cheap_parts_nobody_came_for += 1;
    }

    pub(crate) fn count_cheap_part_run_twice(&mut self) {
        self.cheap_parts_run_twice += 1;
    }

    pub(crate) fn count_section_started_again(&mut self) {
        self.sections_started_again_after_a_request_ended += 1;
    }

    pub(crate) fn count_body_dropped_for_want_of_a_demanded_path(&mut self, kind: KindId) {
        *self
            .bodies_dropped_for_want_of_a_demanded_path
            .entry(kind)
            .or_default() += 1;
    }
}

/// The one tally of `Counters::bookkeeping_steps`. Each reader of the
/// core's bookkeeping holds a clone of it and counts each step where it
/// takes it, so no caller has to remember to count what it asked for. It
/// is shared through an atomic, so a core stays `Send`. The steps taken in
/// telling a note of progress (`progress::tell`) or a partial result
/// (`display::publish`) that a resource's thread sent are counted too, and
/// land in whichever of `turn`, `wait` or `drain` takes the report in, so
/// which call counts them turns on the thread's timing (contract 2.4).
#[derive(Debug, Clone, Default)]
pub(crate) struct Bookkeeping(Arc<AtomicU64>);

impl Bookkeeping {
    /// Counts `steps` bookkeeping steps.
    pub fn count(&self, steps: u64) {
        self.0.fetch_add(steps, Ordering::Relaxed);
    }

    fn steps(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// The display runs of one kind (`Counters::display_runs`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct DisplayRuns {
    /// Display runs started: each body of the kind run for display.
    pub started: u64,
    /// Of those, the ones whose body ran to its end: it returned, whatever
    /// it returned. One that gave up (it would wait, read through a view,
    /// start a section, made two requests at once, panicked or waited
    /// outside the core) was started and did not run to its end.
    pub ran_to_end: u64,
}
