//! Wall-clock figures of the narrowed-demand work of task #12070, printed
//! for Leo and asserted nowhere: a wall-clock figure never belongs in a
//! merge gate, so every test here is `#[ignore]`d. Run them by hand, in
//! release:
//!
//! ```text
//! cargo test --release -p reify-eval-core --test eval_core narrowing_timing -- --ignored --nocapture
//! ```
//!
//! Each host call is timed alone: an `Instant` around that one call. What
//! the call needs is made before the clock starts, and what the harness
//! itself lets go (the events it takes, the snapshot values and requests
//! it drops) is let go after the clock stops, so that none of the
//! harness's own frees falls inside a timed call; each group prints where
//! its frees fall. The events of a setup's evaluation from nothing are
//! held until the last timed call of their case has returned, not let go
//! before the first: let go just before it, they put the allocator's
//! tidying of what they held into that call. A figure is the minimum and
//! the median over `RUNS` runs, each on a core of its own wherever the
//! call must find the state it times the first time (a race, which a
//! second sibling of one source would not run). The tests take one lock,
//! so that however many test threads run them, one figure is measured at
//! a time.
//!
//! What they assert is what the gate tests already assert: every answer
//! told is a fresh core's (once for each design, size and sequence), and a
//! remembered result taken, or a tick after the first, touches no index
//! entry.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use reify_eval_core::{Budget, Core, Event, Input, InputKey, Path, Request, Snapshot};

use crate::adverse_designs::bench::{self, Design, Kinds, at};
use crate::adverse_designs::narrowed_designs;
use crate::narrowing_host::{self, r};
use crate::toy;

/// The sizes, N, of every design: the findings' 1,000, 10,000 and 100,000.
const SIZES: [u64; 3] = [1_000, 10_000, 100_000];

/// The readers a side of the sequences of a remembered result.
const SEQUENCE_SIZE: u64 = 10_000;

/// How many times each call is timed.
const RUNS: usize = 7;

/// One figure measured at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `f` timed alone, and what it gave.
fn timed<T>(f: impl FnOnce() -> T) -> (Duration, T) {
    let start = Instant::now();
    let given = f();
    (start.elapsed(), given)
}

/// The minimum and the median of `times`, in milliseconds.
fn figure(times: &[Duration]) -> String {
    let mut sorted = times.to_vec();
    sorted.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    format!(
        "min {:.3} ms, median {:.3} ms",
        ms(sorted[0]),
        ms(sorted[sorted.len() / 2])
    )
}

/// Index entries touched and bookkeeping steps on `core` so far.
fn counts(core: &Core) -> (u64, u64) {
    let counters = core.counters();
    (
        counters.index_entries_touched(),
        counters.bookkeeping_steps(),
    )
}

/// What one run of a design's S2 request cost: each host call's time, and
/// the counts of its opening and of its run to rest.
struct Run {
    evaluate: Duration,
    run: Duration,
    end: Duration,
    counted: (u64, u64),
}

/// S1 of `design` on a core of cells and scopes, its requests run to rest
/// and left live, and the events of that setup, for the caller to let go
/// after its last timed call.
fn source(design: &Design) -> (Core, Snapshot, Vec<Request>, Vec<Event>) {
    let (mut core, _) = Kinds::CELLS.core();
    let s1 = core.snapshot(design.inputs.clone());
    let mut setup_events = Vec::new();
    let live = (design.first.iter())
        .map(|paths| {
            let (request, events) = toy::evaluate_to_rest(&mut core, &s1, &bench::refs(paths));
            setup_events.extend(events);
            request
        })
        .collect();
    (core, s1, live, setup_events)
}

/// One run of `design`: S1 set up on a core of its own; S2's first request
/// opened (`Core::evaluate`, timed: where the take-over is), run to rest
/// (`Core::run`, timed), its events taken outside the clock, then ended
/// (`Core::end`, timed). Where `check`, its answers are compared with a
/// fresh core's.
fn run_once(design: &Design, n: u64, check: bool) -> Run {
    let (mut core, s1, live, setup_events) = source(design);
    let s2 = toy::edited(&s1, design.changed.iter().cloned());
    let demand = toy::demand(design.second.iter());
    let before = counts(&core);
    let (evaluate, request) = timed(|| core.evaluate(&s2, demand, Budget::unlimited()));
    let (run, ()) = timed(|| core.run());
    let after = counts(&core);
    let events = core.take_events();
    if check {
        let told = bench::told(&events, &request, &design.second);
        let inputs = toy::with_changed(&design.inputs, &design.changed);
        let fresh = bench::fresh_at(&Kinds::CELLS, inputs, &design.second);
        bench::assert_as_fresh(at(n), &design.second, &told, &fresh);
    }
    drop(events);
    let (end, ()) = timed(|| core.end(request));
    drop(setup_events);
    for request in live {
        core.end(request);
    }
    drop((core, s1, s2));
    Run {
        evaluate,
        run,
        end,
        counted: (after.0 - before.0, after.1 - before.1),
    }
}

/// `design` at each size, `RUNS` runs each, printed.
fn time_design(name: &str, design: impl Fn(u64) -> Design) {
    let _one = one_at_a_time();
    for n in SIZES {
        let design = design(n);
        let runs: Vec<Run> = (0..RUNS).map(|i| run_once(&design, n, i == 0)).collect();
        let pick = |f: fn(&Run) -> Duration| runs.iter().map(f).collect::<Vec<_>>();
        println!(
            "{name} at N = {n}: S2's first request (evaluate) {}; its run to rest {}; \
             its end {}; touched {}, bookkeeping {}",
            figure(&pick(|run| run.evaluate)),
            figure(&pick(|run| run.run)),
            figure(&pick(|run| run.end)),
            runs[0].counted.0,
            runs[0].counted.1,
        );
    }
    println!(
        "{name}: frees outside the clock: S2's events before S2's end; S1's events, \
         the core and its snapshots after it"
    );
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn a_one_reader_alone_after_a_total_that_kept_everything() {
    time_design(
        "(a) one reader alone",
        narrowed_designs::one_reader_of_a_total,
    );
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn b_the_total_alone_after_the_total_and_every_part() {
    time_design(
        "(b) the total alone",
        narrowed_designs::a_total_and_every_part,
    );
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn c_the_total_alone_after_the_total_and_a_small_value() {
    time_design(
        "(c) the total alone",
        narrowed_designs::a_total_and_a_small_value,
    );
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn d_one_of_two_equal_totals_dropped() {
    time_design("(d) one of two halves", |n| {
        narrowed_designs::two_totals(0..n, n..2 * n, true).design
    });
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn e_a_tenth_dropped_and_nine_tenths_kept() {
    time_design("(e) nine tenths kept", |n| {
        narrowed_designs::two_totals(0..n / 10, n / 10..n, false).design
    });
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn f_a_total_answered_again_over_n_parts() {
    time_design(
        "(f) a total answered again",
        narrowed_designs::a_total_answered_again,
    );
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn g_one_root_of_n_readers_of_one_node_dropped() {
    time_design("(g) one root of N dropped", |n| {
        narrowed_designs::readers_all_but_one(n, true)
    });
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn s3_narrowed_demand_keeps_the_last_reader() {
    time_design("S3, the last reader", |n| narrowed_designs::s3(n, true));
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn s3_narrowed_demand_keeps_the_first_reader() {
    time_design("S3, the first reader", |n| narrowed_designs::s3(n, false));
}

/// A host of two totals over `n` readers a side on a core of cells and
/// scopes with no debug mode, every host call it makes timed and printed
/// under `label`.
struct Timed {
    core: Core,
    inputs: Vec<(InputKey, Input)>,
    source: Snapshot,
    live: Vec<Request>,
    edits: i64,
    label: String,
    /// The events of the setup, let go once the case is closed.
    setup_events: Vec<Event>,
}

impl Timed {
    /// S, the first snapshot, with a live request for A and B run to rest
    /// (untimed: the setup).
    fn new(n: u64, label: &str) -> Self {
        let inputs = narrowing_host::two_totals(n);
        let (mut core, _) = Kinds::CELLS.core();
        let source = core.snapshot(inputs.iter().cloned());
        let (live, setup_events) = toy::evaluate_to_rest(&mut core, &source, &[&r("A"), &r("B")]);
        Timed {
            core,
            inputs,
            source,
            live: vec![live],
            edits: 0,
            label: label.to_owned(),
            setup_events,
        }
    }

    /// S, an edit of the first snapshot in `changed`, its first request
    /// for A and B opened and left unfinished: a source whose own walk
    /// goes on.
    fn unfinished(n: u64, label: &str) -> Self {
        let mut host = Timed::new(n, label);
        let changed = [toy::named("x.in0", 100_i64)];
        host.source = toy::edited(&host.source, changed.iter().cloned());
        host.inputs = toy::with_changed(&host.inputs, &changed);
        let demand = toy::demand([&r("A"), &r("B")]);
        let (opened, request) = timed(|| {
            host.core
                .evaluate(&host.source, demand, Budget::unlimited())
        });
        host.print(
            "the source's own first request, left unfinished: evaluate",
            opened,
        );
        host.live.push(request);
        host
    }

    fn print(&self, what: &str, took: Duration) {
        println!("{}: {what}: {:.3} ms", self.label, took.as_secs_f64() * 1e3);
    }

    /// A sibling of S, the unused input set anew, its first request for
    /// R's members `names` opened and ended, each call timed. Where `run`,
    /// it is run to rest between (timed) and its answers are a fresh
    /// core's; otherwise it is ended before any turn, as the first three of
    /// the gate's sequence from an unfinished source are, so that S's own
    /// walk has not moved since the first.
    fn sibling(&mut self, names: &[&str], run: bool) {
        self.edits += 1;
        let changed = [toy::named("unused", self.edits)];
        let sibling = toy::edited(&self.source, changed.iter().cloned());
        let paths: Vec<Path> = names.iter().map(|name| r(name)).collect();
        let what = format!("sibling {} for {}", self.edits, names.join(" and "));
        let before = counts(&self.core);
        let demand = toy::demand(paths.iter());
        let (opened, request) = timed(|| self.core.evaluate(&sibling, demand, Budget::unlimited()));
        let taken_over = counts(&self.core);
        self.print(&format!("{what}: evaluate"), opened);
        println!(
            "{}: {what}: its opening touched {} and took {} bookkeeping steps",
            self.label,
            taken_over.0 - before.0,
            taken_over.1 - before.1,
        );
        if !run {
            let (ended, ()) = timed(|| self.core.end(request));
            self.print(&format!("{what}: end, before any turn"), ended);
            return;
        }
        let (ran, ()) = timed(|| self.core.run());
        let events: Vec<Event> = self.core.take_events();
        let told = bench::told(&events, &request, &paths);
        drop(events);
        let (ended, ()) = timed(|| self.core.end(request));
        self.print(&format!("{what}: run"), ran);
        self.print(&format!("{what}: end"), ended);
        let inputs = toy::with_changed(&self.inputs, &changed);
        let fresh = bench::fresh_at(&Kinds::CELLS, inputs, &paths);
        bench::assert_as_fresh(at(SEQUENCE_SIZE), &paths, &told, &fresh);
        drop(sibling);
    }

    /// A write to S: a request on S for C, run to rest and ended, each call
    /// timed.
    fn write(&mut self) {
        let demand = toy::demand([&r("C")]);
        let (opened, request) = timed(|| {
            self.core
                .evaluate(&self.source, demand, Budget::unlimited())
        });
        let (ran, ()) = timed(|| self.core.run());
        drop(self.core.take_events());
        let (ended, ()) = timed(|| self.core.end(request));
        self.print("a write to the source: evaluate", opened);
        self.print("a write to the source: run", ran);
        self.print("a write to the source: end", ended);
    }

    /// Ends every live request, untimed, and drops the core and the
    /// setup's events.
    fn close(self) {
        let Timed {
            mut core,
            live,
            setup_events,
            ..
        } = self;
        drop(setup_events);
        for request in live {
            core.end(request);
        }
    }
}

/// A step of a sequence: a sibling demanding these members of R, run
/// to rest, or opened and ended before any turn; or a write to S.
enum Step {
    Sibling(&'static [&'static str]),
    Opened(&'static [&'static str]),
    Write,
}

fn sequence(label: &str, mut host: Timed, steps: &[Step]) {
    for step in steps {
        match step {
            Step::Sibling(names) => host.sibling(names, true),
            Step::Opened(names) => host.sibling(names, false),
            Step::Write => host.write(),
        }
    }
    host.close();
    println!(
        "{label}: frees outside the clock: each sibling's events and snapshot value \
         after its last call; the setup's events and the core at the close"
    );
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn the_four_sequences_of_a_remembered_result() {
    let _one = one_at_a_time();
    let a = || Step::Sibling(&["A"]);
    let b = || Step::Sibling(&["B"]);
    let both = || Step::Sibling(&["A", "B"]);
    let n = SEQUENCE_SIZE;
    let label = "(1) A, both, both, A";
    sequence(label, Timed::new(n, label), &[a(), both(), both(), a()]);
    let label = "(2) A, write, both, A";
    sequence(
        label,
        Timed::new(n, label),
        &[a(), Step::Write, both(), a()],
    );
    let label = "(3) A, both, B, both, A";
    sequence(
        label,
        Timed::new(n, label),
        &[a(), both(), b(), both(), a()],
    );
    let label = "(4) A, both, both, A from an unfinished source";
    let host = Timed::unfinished(n, label);
    let opened = |names| Step::Opened(names);
    let steps = [
        opened(&["A"]),
        opened(&["A", "B"]),
        opened(&["A", "B"]),
        a(),
    ];
    sequence(label, host, &steps);
}

/// Ten ticks from one source of `design`, at each size: each tick a
/// sibling of S1 demanding S2's paths, every host call timed.
fn ten_ticks(name: &str, design: impl Fn(u64) -> Design) {
    let _one = one_at_a_time();
    for n in SIZES {
        let design = design(n);
        let (mut core, s1, live, setup_events) = source(&design);
        for tick in 1..=10_i64 {
            let changed = vec![toy::named("unused", tick)];
            let s2 = toy::edited(&s1, changed.iter().cloned());
            let before = counts(&core);
            let demand = toy::demand(design.second.iter());
            let (opened, request) = timed(|| core.evaluate(&s2, demand, Budget::unlimited()));
            let taken_over = counts(&core);
            let (ran, ()) = timed(|| core.run());
            let events = core.take_events();
            if tick == 1 || tick == 10 {
                let told = bench::told(&events, &request, &design.second);
                let inputs = toy::with_changed(&design.inputs, &changed);
                let fresh = bench::fresh_at(&Kinds::CELLS, inputs, &design.second);
                bench::assert_as_fresh(at(n), &design.second, &told, &fresh);
            }
            drop(events);
            let (ended, ()) = timed(|| core.end(request));
            drop(s2);
            let touched = taken_over.0 - before.0;
            if tick > 1 {
                assert_eq!(
                    touched, 0,
                    "{name}, tick {tick} at {n}: touches no index entry"
                );
            }
            println!(
                "{name} at N = {n}, tick {tick}: evaluate {:.3} ms, run {:.3} ms, end {:.3} ms; \
                 its opening touched {touched} and took {} bookkeeping steps",
                opened.as_secs_f64() * 1e3,
                ran.as_secs_f64() * 1e3,
                ended.as_secs_f64() * 1e3,
                taken_over.1 - before.1,
            );
        }
        drop(setup_events);
        for request in live {
            core.end(request);
        }
    }
    println!(
        "{name}: frees outside the clock: each tick's events and snapshot value before \
         its end; S1's events and the core after the tenth tick"
    );
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn ten_ticks_of_s3_from_one_source() {
    ten_ticks("ticks of S3", |n| {
        narrowed_designs::with_the_unused_edit(narrowed_designs::s3(n, true))
    });
}

#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn ten_ticks_of_two_halves_from_one_source() {
    ten_ticks("ticks of two halves", |n| {
        narrowed_designs::two_totals(0..n, n..2 * n, true).design
    });
}

/// The end of a finished tick's request under an unchanged demand that
/// keeps everything (design (b) with S2 demanding what S1 demands): the
/// one-step end of a snapshot's last request.
#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn the_end_of_a_finished_tick_under_an_unchanged_demand() {
    time_design("the end of a tick, every part and the total kept", |n| {
        let mut design = narrowed_designs::a_total_and_every_part(n);
        design.second = design.first[0].clone();
        design
    });
}

/// The end of a finished tick's request under one demanded path that
/// keeps everything (design (a) with S2 demanding the total S1 demands
/// alone): the findings' tick under one demanded path, whose end let go
/// each of N kept entries one at a time.
#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn the_end_of_a_finished_tick_under_one_demanded_path() {
    time_design("the end of a tick, the total alone kept", |n| {
        let mut design = narrowed_designs::one_reader_of_a_total(n);
        design.second = design.first[0].clone();
        design
    });
}

/// The calls in which a remembered result is freed, each timed against
/// the same call where none is: the racing first request that replaces
/// it, a trim after its source changed, and the end that drops its
/// source's index.
#[test]
#[ignore = "a wall-clock figure, printed for Leo: run by hand in release"]
fn the_calls_that_free_a_remembered_result() {
    let _one = one_at_a_time();
    let n = SEQUENCE_SIZE;
    for run in 0..RUNS {
        let replacing = format!("run {run}, B racing after A, replacing A's result");
        let mut host = Timed::new(n, &replacing);
        host.sibling(&["A"], true);
        host.sibling(&["B"], true);
        host.close();
        let first = format!("run {run}, B racing first, nothing to replace");
        let mut host = Timed::new(n, &first);
        host.sibling(&["B"], true);
        host.close();

        for stale in [true, false] {
            let label = format!("run {run}, a trim, the remembered result stale: {stale}");
            let mut host = Timed::new(n, &label);
            host.sibling(&["A"], true);
            if stale {
                host.write();
            }
            let (trimmed, ()) = timed(|| host.core.trim());
            host.print("trim", trimmed);
            host.close();
        }

        for remembered in [true, false] {
            let label = format!("run {run}, the source dropped, a result remembered: {remembered}");
            let mut host = Timed::new(n, &label);
            if remembered {
                host.sibling(&["A"], true);
            }
            let Timed {
                mut core,
                source,
                live,
                setup_events,
                ..
            } = host;
            drop(source);
            let mut live = live.into_iter();
            let last = live.next().expect("the live request on the source");
            let (ended, ()) = timed(|| core.end(last));
            drop(setup_events);
            println!(
                "{label}: the end that drops the source's index: {:.3} ms",
                ended.as_secs_f64() * 1e3
            );
        }
    }
    println!(
        "the calls that free a remembered result: frees outside the clock: each \
         sibling's events and snapshot value after its last call; the setup's events \
         and the core after each case"
    );
}
