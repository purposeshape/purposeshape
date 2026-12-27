//! The narrowed-demand designs of task #12070: S2's request demands less
//! than S1's live requests do, so that S2 keeps only part of what S1's
//! demand kept. Each edit changes an input no member reads, so that the
//! walk over what S2 inherited has nothing to confirm and what S2 costs is
//! its take-over of what S1 kept and its request's own. Counted: index
//! entries touched and bookkeeping steps for S2, and no section starts.
//!
//! Designs (a) to (c) are flat: what S2 keeps, or what it lets go, does not
//! grow with N. Designs (d) and (e) are the designs at the limit: what
//! leaves and what stays both grow with N, and their cost is held to the
//! bound the race of a first request meets (`at_the_limit`).
//!
//! Design (f) narrows nothing and changes an input a part reads: it is
//! Finding 1 of the task's research, what filing an answer again costs
//! where the answer it replaces read as many places.
//!
//! Design (g) drops one root of N: what it costs beyond the same request
//! dropping none does not grow with N, since the removing loop of the race
//! starts from the roots the demand dropped, not from every root.
//!
//! The designs are built in `narrowed_designs`, which the timing harness
//! builds them from too.

use reify_eval_core::{Budget, Path};

use super::bench::{self, Cost, Design, Expect, Figure, Kinds, NONE, Point, SIZES, growth};
use super::narrowed_designs::{
    TwoTotals, a_total_and_a_small_value, a_total_and_every_part, a_total_answered_again,
    one_reader_of_a_total, readers_all_but_one, s3, two_totals, with_the_unused_edit,
};
use crate::toy;

use Expect::Meets;
use Figure::{Grows, Is};

/// Does not grow with the size.
const FLAT: Expect = Meets(Grows(NONE));

/// `design` at each of `points` on a core of cells and scopes: the entries
/// touched and the bookkeeping steps each hold `expect`, and no section
/// starts.
fn narrowed(points: &[Point], design: impl Fn(Point) -> Design, expect: Expect) {
    let measured = bench::measured(&Kinds::CELLS, points, design);
    measured.expect("index entries touched", bench::touched, expect);
    measured.expect("bookkeeping steps", bench::bookkeeping, expect);
    measured.expect("sections started", bench::sections, Meets(Is(NONE)));
}

/// (a), at N readers: what the one reader keeps does not grow with N,
/// though what is let go does.
#[test]
fn a_one_reader_alone_after_a_total_that_kept_everything() {
    narrowed(&SIZES, |at| one_reader_of_a_total(at.n), FLAT);
}

/// (b), at N parts.
#[test]
fn b_the_total_alone_after_the_total_and_every_part() {
    narrowed(&SIZES, |at| a_total_and_every_part(at.n), FLAT);
}

/// (c), at N parts.
#[test]
fn c_the_total_alone_after_the_total_and_a_small_value() {
    narrowed(&SIZES, |at| a_total_and_a_small_value(at.n), FLAT);
}

/// The places an entry of `paths` read, summed, each entry counted with
/// one more: an entry and each place it read, as the race's loops step
/// over them. Read through `Core::reads` (which gives every read but the
/// answer's own declaration) on S1 of `design`, its requests run to rest.
fn with_their_reads(design: &Design, paths: &[Path]) -> u64 {
    let (mut core, _) = Kinds::CELLS.core();
    let s1 = core.snapshot(design.inputs.clone());
    let live: Vec<_> = (design.first.iter())
        .map(|paths| toy::evaluate_to_rest(&mut core, &s1, &bench::refs(paths)).0)
        .collect();
    let places = |path: &Path| {
        let reads = core.reads(&s1, path);
        assert!(
            !reads.is_empty(),
            "{path:?} is answered on S1 and read something"
        );
        2 + u64::try_from(reads.len()).expect("a count of reads fits")
    };
    let places = paths.iter().map(places).sum();
    live.into_iter().for_each(|request| core.end(request));
    places
}

/// The roots of S1's demand that S2 drops in the designs at the limit:
/// the one of A and B, which nothing reads, that S2 does not demand.
const DROPPED_ROOTS: u64 = 1;

/// The paths S2 demands in the designs at the limit.
const DEMANDED: u64 = 1;

/// What S2's request costs beyond its take-over in the designs at the
/// limit, where nothing is let go (design (b)'s figure, flat).
fn own(points: &[Point]) -> Vec<u64> {
    points
        .iter()
        .map(|point| {
            let cost = bench::measure(&Kinds::CELLS, *point, &a_total_and_every_part(point.n));
            bench::touched(&cost) + bench::bookkeeping(&cost)
        })
        .collect()
}

/// A design at the limit, at each of `points`: S2's index entries touched
/// and bookkeeping steps together are linear in the size (`Figure::Linear`)
/// and at most `2 * min(L, R) + 2 * max(S, D) + W`, where L is what leaves
/// and R what stays, each entry with its reads (`with_their_reads`), S
/// the roots of S1's demand that S2 drops, D the paths S2 demands, and W
/// what S2's request costs where it lets nothing go (`own`).
///
/// The bound is the race's rule, not a fit. A first request that drops a
/// root runs two loops in turn, one step each: one removing what the
/// dropped roots alone kept, which starts from the S dropped roots, one
/// step for each, and then takes one step for each entry that leaves and
/// one for each of its reads, at most S + L steps; it looks at no root
/// the demand keeps. The other collects what the new demand keeps,
/// one step for each of the D paths demanded, for each entry taken in and
/// for each of its reads, at most D + R steps. The first to finish wins;
/// the other has taken at most as many steps. Each step is an index entry
/// touched (an entry the winner removed or took in) or a bookkeeping step,
/// so the two counts together are at most 2 * min(S + L, D + R), which is
/// at most 2 * min(L, R) + 2 * max(S, D).
fn at_the_limit(points: &[Point], two_totals: impl Fn(Point) -> TwoTotals) {
    let costs: Vec<(Cost, TwoTotals)> = points
        .iter()
        .map(|point| {
            let measured = two_totals(*point);
            (
                bench::measure(&Kinds::CELLS, *point, &measured.design),
                measured,
            )
        })
        .collect();
    let both: Vec<u64> = costs
        .iter()
        .map(|(cost, _)| bench::touched(cost) + bench::bookkeeping(cost))
        .collect();
    let sections: Vec<u64> = costs
        .iter()
        .map(|(cost, _)| bench::sections(cost))
        .collect();
    bench::expect_counts(points, &sections, "sections started", Meets(Is(NONE)));
    let what = "index entries touched and bookkeeping steps";
    bench::expect_counts(points, &both, what, Meets(Figure::Linear));
    let own = own(points);
    for ((point, count), ((_, totals), own)) in points.iter().zip(&both).zip(costs.iter().zip(own))
    {
        let leaves = with_their_reads(&totals.design, &totals.leaves);
        let stays = with_their_reads(&totals.design, &totals.stays);
        let bound = 2 * leaves.min(stays) + 2 * DROPPED_ROOTS.max(DEMANDED) + own;
        eprintln!("{what} at {point:?}: {count}, L = {leaves}, R = {stays}, W = {own}");
        assert!(
            *count <= bound,
            "{what} at {point:?} is {count}, more than 2 * min(L = {leaves}, R = {stays}) + \
             2 * max(S = {DROPPED_ROOTS}, D = {DEMANDED}) + W = {own}: {bound}"
        );
    }
}

/// (d): two equal halves, N readers under each total; S2 demands A, so
/// that B and its N readers leave and A and its N readers stay.
#[test]
fn d_one_of_two_equal_totals_dropped() {
    at_the_limit(&SIZES, |at| two_totals(0..at.n, at.n..2 * at.n, true));
}

/// (e): N readers, a tenth under A and nine tenths under B; S2 demands B,
/// so that A and its tenth leave and nine tenths stay.
#[test]
fn e_a_tenth_dropped_and_nine_tenths_kept() {
    at_the_limit(&SIZES, |at| {
        two_totals(0..at.n / 10, at.n / 10..at.n, false)
    });
}

/// (g): N readers of one node, each demanded by S1; S2 demands all but the
/// last, so that one root of S1's demand is dropped
/// (`readers_all_but_one`). The control is the same S2 demanding every
/// reader again, which takes what S1 kept whole. At each size, S2's
/// answers are a fresh core's, it touches one entry, the reader let go, no
/// section starts, and its bookkeeping steps beyond the control's do not
/// grow with N: the removing loop looks only at the root the demand
/// dropped, not at each of the N roots S1's demand kept.
#[test]
fn g_one_root_of_n_readers_of_one_node_dropped() {
    let costs: Vec<(Cost, Cost)> = SIZES
        .iter()
        .map(|at| {
            let measure =
                |drop_one| bench::measure(&Kinds::CELLS, *at, &readers_all_but_one(at.n, drop_one));
            (measure(true), measure(false))
        })
        .collect();
    let dropped = |count: fn(&Cost) -> u64| -> Vec<u64> {
        costs.iter().map(|(dropped, _)| count(dropped)).collect()
    };
    let touched = Meets(Is(bench::ONCE));
    bench::expect_counts(
        &SIZES,
        &dropped(bench::touched),
        "index entries touched",
        touched,
    );
    let none = Meets(Is(NONE));
    bench::expect_counts(&SIZES, &dropped(bench::sections), "sections started", none);
    let control: Vec<u64> = costs
        .iter()
        .map(|(_, control)| bench::bookkeeping(control))
        .collect();
    eprintln!(
        "bookkeeping steps, one root dropped: {:?}; the control: {control:?}",
        dropped(bench::bookkeeping)
    );
    let beyond: Vec<u64> = costs
        .iter()
        .map(|(dropped, control)| {
            let (dropped, control) = (bench::bookkeeping(dropped), bench::bookkeeping(control));
            dropped
                .checked_sub(control)
                .expect("dropping a root takes at least the control's bookkeeping steps")
        })
        .collect();
    let what = "bookkeeping steps beyond the control's";
    bench::expect_counts(&SIZES, &beyond, what, FLAT);
}

/// (f), at N parts: index entries touched as main shows them, N and a
/// constant (the total's run reads the N parts), and bookkeeping steps
/// that grow no faster than N does. Filing the total compares the N reads
/// of the answer it replaces with the N of the new one; on main each probe
/// scans the new answer's reads from the first, (N + 1)(N + 2) / 2 reads
/// scanned in all, and no counter sees them.
#[test]
fn f_a_total_answered_again_over_n_parts() {
    let measured = bench::measured(&Kinds::CELLS, &SIZES, |at| a_total_answered_again(at.n));
    let touched = Meets(Grows(growth("N", |at| at.n)));
    measured.expect("index entries touched", bench::touched, touched);
    let linear = Meets(Figure::Linear);
    measured.expect("bookkeeping steps", bench::bookkeeping, linear);
}

/// How many ticks a source is edited for.
const TICKS: i64 = 10;

/// What each of ten ticks cost on `design`: S1's requests run to rest and
/// left live, then ten S2s, each S1 with the input no member reads set to
/// the tick's number, each S2's request for `second` run to rest, its
/// answers compared with a fresh core's, and ended.
fn ticks(point: Point, design: &Design) -> Vec<Cost> {
    let kinds = Kinds::CELLS;
    let (mut core, _) = kinds.core();
    let s1 = core.snapshot(design.inputs.clone());
    let live: Vec<_> = (design.first.iter())
        .map(|paths| toy::evaluate_to_rest(&mut core, &s1, &bench::refs(paths)).0)
        .collect();
    let costs = (1..=TICKS)
        .map(|tick| {
            let changed = vec![toy::named("unused", tick)];
            let tick_design = Design {
                inputs: design.inputs.clone(),
                first: Vec::new(),
                changed,
                second: design.second.clone(),
            };
            bench::measure_from(&mut core, &[], &s1, &kinds, point, &tick_design)
        })
        .collect();
    live.into_iter().for_each(|request| core.end(request));
    costs
}

/// Ten ticks of `design` at each of `points`: the first races; each later
/// tick takes the result the first remembered on S1, touching no index
/// entry and taking the same bookkeeping steps at every size.
fn ten_ticks(points: &[Point], design: impl Fn(Point) -> Design) {
    let runs: Vec<Vec<Cost>> = points
        .iter()
        .map(|point| ticks(*point, &design(*point)))
        .collect();
    for tick in 1..runs[0].len() {
        let costs: Vec<&Cost> = runs.iter().map(|costs| &costs[tick]).collect();
        let touched: Vec<u64> = costs.iter().map(|cost| bench::touched(cost)).collect();
        let bookkept: Vec<u64> = costs.iter().map(|cost| bench::bookkeeping(cost)).collect();
        let what = |count: &str| format!("{count}, tick {}", tick + 1);
        bench::expect_counts(
            points,
            &touched,
            &what("index entries touched"),
            Meets(Is(NONE)),
        );
        bench::expect_counts(points, &bookkept, &what("bookkeeping steps"), FLAT);
    }
}

/// Ten ticks of S3 from one source.
#[test]
fn ticks_of_s3_from_one_source_take_the_first_tick_s_result() {
    ten_ticks(&SIZES, |at| with_the_unused_edit(s3(at.n, true)));
}

/// Ten ticks of two equal halves from one source, A demanded.
#[test]
fn ticks_of_two_halves_from_one_source_take_the_first_tick_s_result() {
    ten_ticks(&SIZES, |at| {
        two_totals(0..at.n, at.n..2 * at.n, true).design
    });
}

/// What the end of S2's request cost on `design` at `point`: S1's
/// requests run to rest and left live, S2's request run to rest, its
/// answers a fresh core's, then ended while the host still holds S2. The
/// index entries touched and the bookkeeping steps of the end alone.
fn the_end(point: Point, design: &Design) -> (u64, u64) {
    let kinds = Kinds::CELLS;
    let (mut core, _) = kinds.core();
    let s1 = core.snapshot(design.inputs.clone());
    let live: Vec<_> = (design.first.iter())
        .map(|paths| toy::evaluate_to_rest(&mut core, &s1, &bench::refs(paths)).0)
        .collect();
    let s2 = toy::edited(&s1, design.changed.iter().cloned());
    let (request, events) = toy::evaluate_to_rest(&mut core, &s2, &bench::refs(&design.second));
    let told = bench::told(&events, &request, &design.second);
    let fresh_inputs = toy::with_changed(&design.inputs, &design.changed);
    let fresh = bench::fresh_at(&kinds, fresh_inputs, &design.second);
    bench::assert_as_fresh(point, &design.second, &told, &fresh);
    let counters = core.counters();
    let (touched, bookkept) = (
        counters.index_entries_touched(),
        counters.bookkeeping_steps(),
    );
    core.end(request);
    let counters = core.counters();
    let cost = (
        counters.index_entries_touched() - touched,
        counters.bookkeeping_steps() - bookkept,
    );
    drop(s2);
    live.into_iter().for_each(|request| core.end(request));
    cost
}

/// (7) A tick's request ended under an unchanged demand that keeps
/// everything: S1 and S2 each demand every part and the total of design
/// (b). The end touches no index entry and takes no bookkeeping step at
/// any size, whether it lets the kept set go entry by entry or in one
/// step; what the one step changes is the time the end takes, which no
/// counter shows and the timing harness (tests/eval_core/narrowing_timing.rs)
/// measures.
#[test]
fn the_end_of_a_tick_under_an_unchanged_demand_counts_nothing() {
    let design = |n: u64| {
        let mut design = a_total_and_every_part(n);
        design.second = design.first[0].clone();
        design
    };
    let costs: Vec<(u64, u64)> = SIZES.iter().map(|at| the_end(*at, &design(at.n))).collect();
    let touched: Vec<u64> = costs.iter().map(|cost| cost.0).collect();
    let bookkept: Vec<u64> = costs.iter().map(|cost| cost.1).collect();
    let ended = "index entries touched by the end";
    bench::expect_counts(&SIZES, &touched, ended, Meets(Is(NONE)));
    let ended = "bookkeeping steps of the end";
    bench::expect_counts(&SIZES, &bookkept, ended, Meets(Is(NONE)));
}

/// What opening S2's first request on `design` cost, before any turn:
/// the index entries touched and the bookkeeping steps of `Core::evaluate`
/// alone, S1's requests run to rest and left live. S2's request is then
/// run to rest, and its answers are a fresh core's.
fn opened(point: Point, design: &Design) -> (u64, u64) {
    let kinds = Kinds::CELLS;
    let (mut core, _) = kinds.core();
    let s1 = core.snapshot(design.inputs.clone());
    let live: Vec<_> = (design.first.iter())
        .map(|paths| toy::evaluate_to_rest(&mut core, &s1, &bench::refs(paths)).0)
        .collect();
    let s2 = toy::edited(&s1, design.changed.iter().cloned());
    let counters = core.counters();
    let before = (
        counters.index_entries_touched(),
        counters.bookkeeping_steps(),
    );
    let request = core.evaluate(&s2, toy::demand(&design.second), Budget::unlimited());
    let counters = core.counters();
    let cost = (
        counters.index_entries_touched() - before.0,
        counters.bookkeeping_steps() - before.1,
    );
    core.run();
    let told = bench::told(&core.take_events(), &request, &design.second);
    let fresh_inputs = toy::with_changed(&design.inputs, &design.changed);
    let fresh = bench::fresh_at(&kinds, fresh_inputs, &design.second);
    bench::assert_as_fresh(point, &design.second, &told, &fresh);
    core.end(request);
    live.into_iter().for_each(|request| core.end(request));
    cost
}

/// A first request whose demand covers the roots of what it inherited
/// takes that kept set whole (`Kept::with_demand`), over N demanded paths:
/// design (g)'s control, S1 and S2 each demanding the N readers of p. The
/// definition of `Counters::bookkeeping_steps` counts each keeper added to
/// a path, a live demand on it, outside the race of a narrowed demand, and
/// "Looking at each path a first request demands is not a step": so
/// opening S2's request takes N bookkeeping steps for the N demands it
/// adds, none for looking at each of them to find that it drops no root
/// (`Inherited::dropped_by`), and two for each demanded path wanted: its
/// mark (`Mark::Wanted`) and the node it hangs as demanded, a node visited
/// to keep track of what is awaited (task #11524's counting): 3N, touching
/// no index entry. Answers as a fresh core's.
#[test]
fn a_first_request_taking_its_kept_set_whole_counts_each_demand_it_adds_and_no_look() {
    let costs: Vec<(u64, u64)> = SIZES
        .iter()
        .map(|at| opened(*at, &readers_all_but_one(at.n, false)))
        .collect();
    let touched: Vec<u64> = costs.iter().map(|cost| cost.0).collect();
    let bookkept: Vec<u64> = costs.iter().map(|cost| cost.1).collect();
    let what = "index entries touched as S2's request is opened";
    bench::expect_counts(&SIZES, &touched, what, Meets(Is(NONE)));
    let what = "bookkeeping steps as S2's request is opened: N demands added, N marks, N hung";
    let figure = Meets(Is(growth("3N", |at| 3 * at.n)));
    bench::expect_counts(&SIZES, &bookkept, what, figure);
}

/// The steps one of the race's loops takes over the entry at `path`, read
/// through `Core::reads` on S1 of `design`, its requests run to rest: one
/// to remove or take it in, and one for each of its reads, its own
/// declaration's among them, which a host is not told.
fn entry_steps(design: &Design, path: &Path) -> u64 {
    let (mut core, _) = Kinds::CELLS.core();
    let s1 = core.snapshot(design.inputs.clone());
    let live: Vec<_> = (design.first.iter())
        .map(|paths| toy::evaluate_to_rest(&mut core, &s1, &bench::refs(paths)).0)
        .collect();
    let reads = u64::try_from(core.reads(&s1, path).len()).expect("a count of reads fits");
    live.into_iter().for_each(|request| core.end(request));
    2 + reads
}

/// Which loop of a race should win, and so finish its work first.
#[derive(Debug, Clone, Copy)]
enum Winner {
    Removing,
    Collecting,
}

/// The cost of opening S2's request on `totals` (`opened`), derived from
/// the design: what its race takes (`kept_race::race`) and, beyond the
/// race's steps, one bookkeeping step for each demand the removing loop's
/// copy of the inherited set is given before it starts, and two for each
/// demanded path wanted, its mark and the node it hangs as demanded
/// (`a_first_request_taking_its_kept_set_whole_counts_each_demand_it_adds_and_no_look`).
/// The removing loop takes S + L steps, one
/// for each root dropped and one for each entry leaving and each of its
/// reads; the collecting loop D + R, one for each path demanded and one
/// for each entry staying, the root scope R among them, and each of its
/// reads. They step in turn, the removing loop first: a removing loop that
/// wins in k steps leaves the other k - 1, a collecting loop that wins in
/// k leaves the other k. Each entry the winner removed or took in is an
/// index entry touched, and every other step of either loop a bookkeeping
/// step; no keeper, link or entry let go that a step of the race makes is
/// a step besides. The index entries touched and the bookkeeping steps.
fn race_figure(totals: &TwoTotals, winner: Winner) -> (u64, u64) {
    let design = &totals.design;
    let sum = |paths: &[Path]| {
        paths
            .iter()
            .map(|path| entry_steps(design, path))
            .sum::<u64>()
    };
    let demanded = u64::try_from(design.second.len()).expect("a count of paths fits");
    let count = |paths: &[Path]| u64::try_from(paths.len()).expect("a count of paths fits");
    let (touched, steps) = match winner {
        Winner::Removing => {
            let won_in = DROPPED_ROOTS + sum(&totals.leaves);
            (count(&totals.leaves), 2 * won_in - 1)
        }
        Winner::Collecting => {
            let root = entry_steps(design, &toy::below("R", &[]));
            let won_in = demanded + sum(&totals.stays) + root;
            (count(&totals.stays) + 1, 2 * won_in)
        }
    };
    (touched, steps - touched + 3 * demanded)
}

/// A narrowed first request, decided by each of the race's two ways: two
/// totals, A over two readers and B over N; S1 demands both, S2 one. Where
/// S2 demands B, A's side leaves and the removing loop wins; where S2
/// demands A, B's side leaves and the collecting loop wins. Opening S2's
/// request costs exactly what the race and the demands come to
/// (`race_figure`), at every size: the keepers the race's loops add and
/// take, the links they make and forget and the entries they let go are
/// the race's own steps, and none is counted again as keeping work. S2's
/// answers are a fresh core's.
#[test]
fn a_narrowed_first_request_counts_no_keeping_step_for_what_its_race_keeps_or_lets_go() {
    for (keep_a, winner) in [(false, Winner::Removing), (true, Winner::Collecting)] {
        let mut touched = Vec::new();
        let mut bookkept = Vec::new();
        let mut figures = Vec::new();
        for at in SIZES {
            let totals = two_totals(0..2, 2..2 + at.n, keep_a);
            let (entries, steps) = opened(at, &totals.design);
            touched.push(entries);
            bookkept.push(steps);
            figures.push(race_figure(&totals, winner));
        }
        let expected: (Vec<u64>, Vec<u64>) = figures.into_iter().unzip();
        assert_eq!(
            (touched, bookkept),
            expected,
            "index entries touched and bookkeeping steps as S2's request is opened, the \
             {winner:?} loop winning, at {SIZES:?}"
        );
    }
}
