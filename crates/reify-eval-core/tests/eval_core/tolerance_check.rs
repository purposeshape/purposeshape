//! The debug mode's sampled check of results given again (contract 5.6,
//! 5.7; `Builder::rerun_returned_again`): of the runs that returned last
//! time's result again, the first and then one in every n is run again
//! cold, handed nothing from last time and given the answers its run was
//! given, and its kind is asked whether the result given again is within
//! its tolerance of the cold one (`Kind::within_tolerance`). A re-run its
//! kind cannot judge, or that cannot reach a cold outcome on its run's
//! answers, is counted and not judged. The check tells nothing but a
//! "no", and files nothing.

use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use reify_eval_core::{
    Builder, ClaimFailure, Core, Counters, Cx, Declaration, DisplayRuns, Event, Hash128, Input,
    InputKey, Kind, KindId, Outcome, OutsideEngine, Path, Previous, Produced, ReadAnswers,
    Snapshot,
};

use crate::toy::{self, Contented, Got, Part, Solution};
use crate::warm::{self, Drift, drift};

/// Reads the i64 at "x": absent, or a failure, is answered as
/// `toy::produced_int` answers it. Given a value from last time, it
/// returns that very result again; otherwise it answers x, claimed
/// deterministic. It states no tolerance.
struct Sticky;

impl Kind for Sticky {
    type Out = i64;
    const ID: KindId = KindId("test.tolerance.sticky");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let x = match toy::read_int(cx, "x").await {
            Ok(Some(x)) => x,
            read => return toy::produced_int(read),
        };
        match cx.previous::<i64, ()>() {
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) => Produced::NotDeterministic(Outcome::Value(last)),
            _ => Produced::Deterministic(Outcome::of(x)),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Runs as `Sticky` runs, and panics when asked whether a result given
/// again is within its tolerance.
struct PanicsWhenAsked;

impl Kind for PanicsWhenAsked {
    type Out = i64;
    const ID: KindId = KindId("test.tolerance.panics_when_asked");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        <Sticky as Kind>::run(cx).await
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }

    fn within_tolerance(
        _again: &i64,
        _cold: &Outcome<i64>,
        _read: &ReadAnswers<'_>,
    ) -> Option<bool> {
        panic!("the kind panics when asked")
    }
}

/// How many sections it has run, and the number of the section that
/// panics, if any.
struct Counting {
    sections: Arc<AtomicU64>,
    panics_at: Option<u64>,
}

/// Adds a `Counting` to `core` whose section numbered `panics_at`,
/// counted from 1, panics, and gives what reads how many sections it ran.
fn add_counting(core: &mut Core, panics_at: Option<u64>) -> Arc<AtomicU64> {
    let sections = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&sections);
    core.add_resource(move || {
        (
            Counting {
                sections: counted,
                panics_at,
            },
            OutsideEngine::none(),
        )
    });
    sections
}

/// How far from x a value given from last time may be for
/// `SectionedWarm` to return it again.
const SECTIONED_REACH: u64 = 10;

/// Reads the i64 at "x", runs one section on the `Counting`, then asks
/// `previous`: given a value within `SECTIONED_REACH` of x, it returns
/// that result again; otherwise it answers x, claimed deterministic only
/// where it was given nothing. It runs its section warm or cold, so what
/// it asks never depends on what it was given (O2). It states the
/// tolerance `STATED`: a cold value within `STATED` of the one given
/// again. A `STATED` below `SECTIONED_REACH` breaks the duty it states.
struct SectionedWarm<const STATED: u64>;

impl<const STATED: u64> Kind for SectionedWarm<STATED> {
    type Out = i64;
    const ID: KindId = KindId("test.tolerance.sectioned_warm");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let x = match toy::read_int(cx, "x").await {
            Ok(Some(x)) => x,
            read => return toy::produced_int(read),
        };
        cx.exclusive(|counting: &mut Counting, _| {
            let section = counting.sections.fetch_add(1, Ordering::SeqCst) + 1;
            assert_ne!(Some(section), counting.panics_at, "the configured section");
        })
        .await;
        match cx.previous::<i64, ()>() {
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) if last.abs_diff(x) <= SECTIONED_REACH => {
                Produced::NotDeterministic(Outcome::Value(last))
            }
            Some(_) => Produced::NotDeterministic(Outcome::of(x)),
            None => Produced::Deterministic(Outcome::of(x)),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }

    fn within_tolerance(again: &i64, cold: &Outcome<i64>, _read: &ReadAnswers<'_>) -> Option<bool> {
        Some(match cold {
            Outcome::Value(cold) => again.abs_diff(**cold) <= STATED,
            Outcome::Failure(_) | Outcome::Absent => false,
        })
    }
}

/// A sectioned warm root "w" over the input "x".
fn sectioned_warm<const STATED: u64>() -> Declaration {
    Declaration::new(SectionedWarm::<STATED>::ID).bind("x", toy::input("x"))
}

/// The debug mode set to re-run every run that returned a result again.
fn every_result_given_again(builder: Builder) -> Builder {
    builder.rerun_returned_again(NonZeroU64::MIN)
}

/// False claims told: where, of which kind, and how.
type Claims = Vec<(Path, KindId, ClaimFailure)>;

/// What a request was told: its answers, and the false claims told
/// meanwhile.
type Told = (Vec<Got>, Claims);

/// Each false claim told among `events`: where, of which kind, and how.
fn claims_failed(events: &[Event]) -> Claims {
    events
        .iter()
        .filter_map(|event| match event {
            Event::ClaimFailed {
                path,
                kind,
                failure,
                ..
            } => Some((path.clone(), *kind, failure.clone())),
            _ => None,
        })
        .collect()
}

/// What a fresh request on `snapshot` is told at `paths`, run until no
/// section is (`Core::run`) and ended, and the false claims told
/// meanwhile.
fn told(core: &mut Core, snapshot: &Snapshot, paths: &[&Path]) -> Told {
    let (request, events) = toy::evaluate_to_rest(core, snapshot, paths);
    let answers = paths
        .iter()
        .map(|path| toy::got(toy::answer_at(&events, &request, path)))
        .collect();
    core.end(request);
    (answers, claims_failed(&events))
}

/// The answers a `Sticky` root "s" over the input "x" is told along `xs`,
/// one request each, and the false claims told along the way.
fn sticky_along(core: &mut Core, xs: &[i64]) -> Told {
    let s = toy::at("s");
    let mut snapshot = core.snapshot([
        toy::root("s", Declaration::new(Sticky::ID).bind("x", toy::input("x"))),
        toy::named("x", xs[0]),
    ]);
    let (mut answers, mut failed) = (Vec::new(), Vec::new());
    for &x in xs {
        snapshot = toy::edited(&snapshot, [toy::named("x", x)]);
        let (told, claims) = told(core, &snapshot, &[&s]);
        answers.extend(told);
        failed.extend(claims);
    }
    (answers, failed)
}

/// A core of `Sticky` alone, as `mode` builds it.
fn sticky_core(mode: impl FnOnce(Builder) -> Builder) -> Core {
    let builder = Builder::new().kind::<Sticky>();
    mode(builder.expect("a fresh builder has no kinds")).build()
}

/// A kind that keeps the default `within_tolerance` states no tolerance:
/// its sampled re-run is counted and not judged, and nothing is told of
/// it. Without the setting, nothing is re-run at all.
#[test]
fn a_kind_that_states_no_tolerance_check_is_counted_not_judged() {
    let mut core = sticky_core(every_result_given_again);
    let (answers, failed) = sticky_along(&mut core, &[1, 2]);
    assert_eq!(
        answers,
        [Got::Int(1), Got::Int(1)],
        "S2 returns S1's result again"
    );
    assert_eq!(failed, [], "a re-run its kind cannot judge reports nothing");
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 1, "S2's run is re-run cold");
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        1,
        "Sticky states no tolerance"
    );

    let mut plain = sticky_core(Builder::debug_mode);
    let (plain_answers, plain_failed) = sticky_along(&mut plain, &[1, 2]);
    assert_eq!(plain_answers, answers, "the setting changes no answer");
    assert_eq!(plain_failed, []);
    let counters = plain.counters();
    assert_eq!(
        (
            counters.tolerance_reruns(),
            counters.tolerance_reruns_not_judged()
        ),
        (0, 0),
        "without the setting nothing is re-run"
    );
}

/// A kind that panics when asked cannot say: the core contains the panic,
/// counts the re-run and does not judge it, tells nothing of it, and goes
/// on answering.
#[test]
fn a_kind_that_panics_when_asked_is_counted_not_judged() {
    let builder = Builder::new().kind::<PanicsWhenAsked>();
    let mut core = every_result_given_again(builder.expect("a fresh builder has no kinds")).build();
    let s = toy::at("s");
    let s1 = core.snapshot([
        toy::root(
            "s",
            Declaration::new(PanicsWhenAsked::ID).bind("x", toy::input("x")),
        ),
        toy::named("x", 1_i64),
    ]);
    assert_eq!(told(&mut core, &s1, &[&s]), (vec![Got::Int(1)], vec![]));
    let s2 = toy::edited(&s1, [toy::named("x", 2_i64)]);
    assert_eq!(
        told(&mut core, &s2, &[&s]),
        (vec![Got::Int(1)], vec![]),
        "S2 returns S1's result again, and its re-run's panic tells nothing"
    );
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 1, "S2's run is re-run cold");
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        1,
        "the kind panicked when asked"
    );
    let s3 = toy::edited(&s2, [toy::named("x", 3_i64)]);
    assert_eq!(
        told(&mut core, &s3, &[&s]),
        (vec![Got::Int(1)], vec![]),
        "the core goes on answering"
    );
    assert_eq!(core.counters().tolerance_reruns_not_judged(), 2);
}

/// The sample is drawn among the runs that returned a result again: the
/// first, then one in every n. A run cold from the start is never drawn.
#[test]
fn one_in_every_n_of_the_runs_that_returned_a_result_again_is_rerun_cold() {
    let mut core = sticky_core(|builder| {
        builder.rerun_returned_again(NonZeroU64::new(2).expect("two is not zero"))
    });
    let (answers, failed) = sticky_along(&mut core, &[1, 2, 3, 4, 5]);
    assert_eq!(answers, [1, 1, 1, 1, 1].map(Got::Int), "1 is given again");
    assert_eq!(failed, []);
    assert_eq!(
        core.counters().tolerance_reruns(),
        2,
        "the first and the third of the four runs that returned 1 again"
    );
}

/// A re-run whose section fails cannot reach a cold outcome: it is counted
/// and not judged, though its kind states a tolerance that any judged
/// re-run here would break.
#[test]
fn a_rerun_whose_section_fails_is_counted_not_judged() {
    let mut core = every_result_given_again(toy::with_cell())
        .kind::<SectionedWarm<0>>()
        .expect("a kind of the test's own")
        .build();
    let sections = add_counting(&mut core, Some(3));
    let w = toy::at("w");
    let s1 = core.snapshot([
        toy::root("w", sectioned_warm::<0>()),
        toy::named("x", 100_i64),
    ]);
    let (answers, failed) = told(&mut core, &s1, &[&w]);
    assert_eq!(
        (answers, failed),
        (vec![Got::Int(100)], vec![]),
        "S1 is cold"
    );

    let s2 = toy::edited(&s1, [toy::named("x", 105_i64)]);
    let (answers, failed) = told(&mut core, &s2, &[&w]);
    assert_eq!(answers, [Got::Int(100)], "S2 returns S1's result again");
    assert_eq!(failed, [], "a re-run whose section panicked is not judged");
    assert_eq!(
        sections.load(Ordering::SeqCst),
        3,
        "S1's section, S2's, and the re-run's, which panicked"
    );
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 1);
    assert_eq!(counters.tolerance_reruns_not_judged(), 1);
    core.drain();
}

/// What a core of the drifting kinds was told along Q-C12's sequence, L =
/// 100, 110, 120, 130, one request for roots "a" (`Drift<false>`) and "b"
/// (`Drift<true>`) each step: the answers, the false claims told at each
/// step, and the last snapshot.
struct Drifted {
    answers: Vec<Vec<Got>>,
    failed: Vec<Claims>,
    last: Snapshot,
}

/// A core from `builder`, with the drifting kinds, driven along Q-C12's
/// sequence, and what it was told.
fn drifted(builder: Builder) -> (Core, Drifted) {
    let mut core = builder
        .kind::<Drift<false>>()
        .and_then(|builder| builder.kind::<Drift<true>>())
        .expect("toy kind ids are distinct")
        .build();
    let (a, b) = (toy::at("a"), toy::at("b"));
    let mut snapshot = core.snapshot([
        toy::root("a", drift::<false>()),
        toy::root("b", drift::<true>()),
        toy::named("L", 100_i64),
        toy::named("report", false),
    ]);
    let (mut answers, mut failed) = (Vec::new(), Vec::new());
    for l in [100_i64, 110, 120, 130] {
        snapshot = toy::edited(&snapshot, [toy::named("L", l)]);
        let (told, claims) = told(&mut core, &snapshot, &[&a, &b]);
        answers.push(told);
        failed.push(claims);
    }
    let drifted = Drifted {
        answers,
        failed,
        last: snapshot,
    };
    (core, drifted)
}

/// Q-C12's sequence under the check (Leo's ruling, esc-10572-4, "Kind's
/// duty + check"): `Drift<false>` returns 100 again at 120 and at 130, more
/// than its tolerance of 15 from the cold 120 and 130, and is reported
/// there. `Drift<true>` keeps its duty and is never reported; every
/// sampled re-run is judged.
#[test]
fn a_sampled_result_given_again_outside_its_kinds_tolerance_is_reported() {
    let (core, drifted) = drifted(every_result_given_again(warm::with_warm()));
    let a = toy::at("a");
    let beyond = || vec![(a.clone(), Drift::<false>::ID, ClaimFailure::BeyondTolerance)];
    assert_eq!(
        drifted.failed,
        [vec![], vec![], beyond(), beyond()],
        "at 110 a's 100 is 10 from the cold 110; at 120 and 130 it is 20 and 30 away"
    );
    let column = |at: usize| {
        let told: Vec<Got> = drifted
            .answers
            .iter()
            .map(|told| told[at].clone())
            .collect();
        told
    };
    let along = |values: [i64; 4]| values.map(Got::Int).to_vec();
    assert_eq!(column(0), along([100, 100, 100, 100]), "the answers stand");
    assert_eq!(column(1), along([100, 100, 120, 120]));
    let counters = core.counters();
    assert_eq!(
        counters.tolerance_reruns(),
        5,
        "Drift<false> keeps the target each run, so it returns 100 again at 110, 120 and 130, \
         each 10 from the kept target; Drift<true> keeps its old reference, so it returns 100 \
         again at 110 (10 from 100), computes 120 at 120 (20 from 100) and returns 120 again \
         at 130 (10 from 120): 3 + 2"
    );
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        0,
        "Drift states its tolerance, and its re-run asks what its run was answered"
    );
}

/// What the check must leave as it was: every counter but its own two,
/// and what the store holds.
#[derive(Debug, PartialEq)]
struct Untouched {
    body_runs: [u64; 2],
    display_runs: [DisplayRuns; 2],
    sections: u64,
    store_lookups: u64,
    paths_resolved: u64,
    index_entries_touched: u64,
    answers_rederived: u64,
    determinism_reruns: u64,
    results_trimmed: u64,
    store_size: u64,
    /// Per drifting kind, the results stored, and of those the ones not
    /// claimed deterministic.
    stored: [(usize, usize); 2],
}

impl Untouched {
    fn of(core: &Core) -> Self {
        let counters: &Counters = core.counters();
        let kinds = [Drift::<false>::ID, Drift::<true>::ID];
        Self {
            body_runs: kinds.map(|kind| counters.body_runs(kind)),
            display_runs: kinds.map(|kind| counters.display_runs(kind)),
            sections: counters.sections(),
            store_lookups: counters.store_lookups(),
            paths_resolved: counters.paths_resolved(),
            index_entries_touched: counters.index_entries_touched(),
            answers_rederived: counters.answers_rederived(),
            determinism_reruns: counters.determinism_reruns(),
            results_trimmed: counters.results_trimmed(),
            store_size: core.store_size(),
            stored: kinds.map(|kind| stored(core, kind)),
        }
    }
}

/// How many results of `kind` `core`'s store holds, and how many of those
/// are not claimed deterministic.
fn stored(core: &Core, kind: KindId) -> (usize, usize) {
    let mut counted = (0, 0);
    let _ = core.selected_store(|result| {
        if result.kind() == kind {
            counted.0 += 1;
            counted.1 += usize::from(!result.deterministic());
        }
        false
    });
    counted
}

/// The check is a debug check: it changes no answer, files nothing and
/// moves no counter but its own, even where it reports.
#[test]
fn the_tolerance_check_changes_no_answer_and_files_nothing() {
    let (mut plain, unchecked) = drifted(warm::with_warm().debug_mode());
    let (mut checked, checked_run) = drifted(every_result_given_again(warm::with_warm()));
    assert_eq!(checked_run.answers, unchecked.answers, "every answer told");
    assert!(
        checked_run.failed.iter().any(|claims| !claims.is_empty()),
        "the checked core reported Drift<false>"
    );
    assert_eq!(Untouched::of(&checked), Untouched::of(&plain));

    let (a, b) = (toy::at("a"), toy::at("b"));
    let (again, _) = told(&mut checked, &checked_run.last, &[&a, &b]);
    let (plain_again, _) = told(&mut plain, &unchecked.last, &[&a, &b]);
    assert_eq!(again, plain_again, "a further request tells the same");
    assert_eq!(again, [Got::Int(100), Got::Int(120)]);
}

/// A re-run of a kind with a section runs its section again before its
/// kind is asked, and a "no" is told once that section is delivered.
/// `SectionedWarm<2>` returns a value again within 10 of x, so it breaks
/// the tolerance of 2 it states.
#[test]
fn a_result_given_again_by_a_kind_with_a_section_is_reported_after_its_section_runs_again() {
    let mut core = every_result_given_again(toy::with_cell())
        .kind::<SectionedWarm<2>>()
        .expect("a kind of the test's own")
        .build();
    let sections = add_counting(&mut core, None);
    let w = toy::at("w");
    let s1 = core.snapshot([
        toy::root("w", sectioned_warm::<2>()),
        toy::named("x", 100_i64),
    ]);
    let (answers, failed) = told(&mut core, &s1, &[&w]);
    assert_eq!((answers, failed), (vec![Got::Int(100)], vec![]));

    let s2 = toy::edited(&s1, [toy::named("x", 105_i64)]);
    let (answers, failed) = told(&mut core, &s2, &[&w]);
    assert_eq!(answers, [Got::Int(100)], "S2 returns S1's result again");
    assert_eq!(
        failed,
        [(w, SectionedWarm::<2>::ID, ClaimFailure::BeyondTolerance)],
        "the cold re-run gives 105, 5 away"
    );
    assert_eq!(
        sections.load(Ordering::SeqCst),
        3,
        "S1's section, S2's, and the re-run's"
    );
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 1);
    assert_eq!(counters.tolerance_reruns_not_judged(), 0);
    core.drain();
}

/// The warm kind states its tolerance through what its run read: t, at its
/// binding "tolerance" (`ReadAnswers`). A value it returns again within t
/// of x is judged, and nothing is told.
#[test]
fn a_warm_result_returned_again_within_its_tolerance_is_judged_and_not_reported() {
    let mut core = every_result_given_again(warm::with_warm()).build();
    let w = toy::at("w");
    let s1 = core.snapshot([
        toy::root("w", warm::warm(toy::input("x"), 5)),
        toy::named("x", 100_i64),
    ]);
    let (answers, failed) = told(&mut core, &s1, &[&w]);
    assert_eq!((answers, failed), (vec![Got::Int(100)], vec![]));
    let s2 = toy::edited(&s1, [toy::named("x", 103_i64)]);
    let (answers, failed) = told(&mut core, &s2, &[&w]);
    assert_eq!(answers, [Got::Int(100)], "100 is within 5 of 103");
    assert_eq!(failed, [], "within its tolerance");
    let counters = core.counters();
    assert_eq!(
        counters.tolerance_reruns(),
        1,
        "x = 103's run returned 100 again"
    );
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        0,
        "Warm states its tolerance, read through what its run read"
    );
}

/// Root scope "root": the warm-started solve s of the problem at
/// "problem", candidates 3, 4 and 5, over the unknown u, its solved part,
/// whose one constraint is the cell k, u plus the input "offset": it holds
/// where u + offset >= 0.
fn warm_solve_over_offset(offset: i64) -> Vec<(InputKey, Input)> {
    let members = toy::members([
        (
            "s",
            warm::warm_solve(
                toy::input("problem"),
                [toy::sibling(&["u"])],
                [toy::sibling(&["k"])],
            ),
        ),
        ("u", toy::solved_int(toy::sibling(&["s"]), 0)),
        (
            "k",
            toy::cell_over([toy::sibling(&["u"]), toy::input("offset")]),
        ),
    ]);
    let mut inputs = toy::root_scope("root", members).to_vec();
    inputs.push(toy::named("problem", toy::ints([3, 4, 5], 1)));
    inputs.push(toy::named("offset", offset));
    inputs
}

/// What the warm-started solve's core holds after `warm_solve_sequence`:
/// its store's size, and how many results it holds.
fn store_of(core: &Core) -> (u64, usize) {
    let mut held = 0;
    let _ = core.selected_store(|_| {
        held += 1;
        false
    });
    (core.store_size(), held)
}

/// What a core from `builder` tells member s at offset -4 and then -3,
/// with the false claims told; and the core.
fn warm_solve_sequence(builder: Builder) -> (Core, Vec<Told>) {
    warm_solve_at_offsets(builder, -4, -3)
}

/// What a core from `builder` tells member s at offset `first` and then
/// `then`, with the false claims told; and the core.
fn warm_solve_at_offsets(builder: Builder, first: i64, then: i64) -> (Core, Vec<Told>) {
    let mut core = builder.build();
    let s = toy::member("s");
    let s1 = core.snapshot(warm_solve_over_offset(first));
    let s2 = toy::edited(&s1, [toy::named("offset", then)]);
    let told = [s1, s2]
        .iter()
        .map(|snapshot| told(&mut core, snapshot, &[&s]))
        .collect();
    (core, told)
}

/// A cold re-run of the warm-started solve tries the problem's first
/// candidate, a trial its warm run never made: a request through a view
/// may differ (O2), so the re-run cannot be answered from its run's
/// answers, and the core does not answer it either: it files nothing. The
/// re-run is counted and not judged, and nothing is told.
#[test]
fn a_rerun_asking_what_its_first_run_was_not_answered_is_counted_not_judged() {
    let (core, told) = warm_solve_sequence(every_result_given_again(warm::with_warm()));
    assert_eq!(
        told,
        [
            (vec![Got::solution(4)], vec![]),
            (vec![Got::solution(4)], vec![]),
        ],
        "3 does not hold at offset -4; at -3 the warm run tries last time's 4 first, which holds"
    );
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 1, "S2's run returned 4 again");
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        1,
        "the cold re-run tries 3 first, which its run never asked"
    );
    let (plain, plain_told) = warm_solve_sequence(warm::with_warm().debug_mode());
    assert_eq!(plain_told, told);
    assert_eq!(
        store_of(&core),
        store_of(&plain),
        "the re-run's trial of 3 is filed nowhere"
    );
    assert_eq!(
        core.counters().body_runs(warm::WarmSolve::ID),
        plain.counters().body_runs(warm::WarmSolve::ID)
    );
}

/// Unlike the test before it, the cold re-run's first trial is its run's
/// first trial: at offset -3 the solve tells 3, the problem's first
/// candidate, and at -2 the warm run tries last time's 3 first and returns
/// it again. The cold re-run, given nothing, tries the problem's first
/// candidate, the same 3, so its run's answers answer it, and the re-run
/// reaches the kind: an equal solution is judged within, and nothing is
/// told.
#[test]
fn a_warm_solution_returned_again_equal_to_its_cold_one_is_judged_and_not_reported() {
    let (core, told) = warm_solve_at_offsets(every_result_given_again(warm::with_warm()), -3, -2);
    assert_eq!(
        told,
        [
            (vec![Got::solution(3)], vec![]),
            (vec![Got::solution(3)], vec![]),
        ],
        "3 holds at offset -3; at -2 the warm run tries last time's 3 first, which holds"
    );
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 1, "S2's run returned 3 again");
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        0,
        "the cold re-run tries 3 first, as its run did, and finds 3"
    );
}

/// A carrier for the toy `WarmSolve`'s statement of its tolerance, which
/// the core can ask only of an equal solution when the kind is `WarmSolve`
/// itself. Reads the i64 at "x". Given a value from last time, it returns
/// that very result again, whatever x is. Otherwise x gives the solution of
/// one int, x, claimed deterministic; absent is its answer, and a failure
/// makes it blocked by the ref. Its `within_tolerance` is `WarmSolve`'s.
struct JudgedAsWarmSolve;

impl Kind for JudgedAsWarmSolve {
    type Out = Solution;
    const ID: KindId = KindId("test.tolerance.judged_as_warm_solve");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        let x = toy::read_int(cx, "x").await;
        if let Some(Previous {
            outcome: Outcome::Value(last),
            ..
        }) = cx.previous::<Solution, ()>()
        {
            return Produced::NotDeterministic(Outcome::Value(last));
        }
        Produced::Deterministic(match x {
            Ok(Some(x)) => Outcome::of(Solution(vec![Part::Int(x)])),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }

    fn within_tolerance(
        again: &Solution,
        cold: &Outcome<Solution>,
        read: &ReadAnswers<'_>,
    ) -> Option<bool> {
        <warm::WarmSolve as Kind>::within_tolerance(again, cold, read)
    }
}

/// The toy `WarmSolve` states its tolerance only as equality (choice d of
/// esc-11889-4). Through the core, `WarmSolve` reaches its kind only with
/// an equal cold solution, so its other arms are reached through
/// `JudgedAsWarmSolve`, which carries its statement: an unequal cold
/// solution cannot be judged, and a cold absent is beyond it.
#[test]
fn the_toy_warm_solve_states_its_tolerance_only_as_equality() {
    let builder = Builder::new().kind::<JudgedAsWarmSolve>();
    let mut core = every_result_given_again(builder.expect("a fresh builder has no kinds")).build();
    let s = toy::at("s");
    let s1 = core.snapshot([
        toy::root(
            "s",
            Declaration::new(JudgedAsWarmSolve::ID).bind("x", toy::input("x")),
        ),
        toy::named("x", 3_i64),
    ]);
    assert_eq!(
        told(&mut core, &s1, &[&s]),
        (vec![Got::solution(3)], vec![]),
        "S1 is cold"
    );

    let s2 = toy::edited(&s1, [toy::named("x", 4_i64)]);
    assert_eq!(
        told(&mut core, &s2, &[&s]),
        (vec![Got::solution(3)], vec![]),
        "S2 returns 3 again; WarmSolve cannot say of the cold 4"
    );
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 1, "S2's run is re-run cold");
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        1,
        "an unequal cold solution is not judged"
    );

    let s3 = s2.edit([(InputKey::named("x"), None)]);
    assert_eq!(
        told(&mut core, &s3, &[&s]),
        (
            vec![Got::solution(3)],
            vec![(s, JudgedAsWarmSolve::ID, ClaimFailure::BeyondTolerance)]
        ),
        "S3 returns 3 again; the cold re-run is absent, which is beyond it"
    );
    let counters = core.counters();
    assert_eq!(counters.tolerance_reruns(), 2, "S3's run is re-run cold");
    assert_eq!(
        counters.tolerance_reruns_not_judged(),
        1,
        "S3's re-run is judged"
    );
}
