use std::any::type_name;
use std::collections::BTreeSet;
use std::marker::PhantomData;

use reify_eval_core::{Core, Cx, Failure, Kind, KindId, Outcome, Produced, Store};

use super::super::design::*;
use super::super::edited_snapshot::{EditedSnapshot, fresh_core, stayed};
use super::super::expected::{Expect, Out};
use super::super::reach::Shape;
use super::super::session::{core_with_probe, toy_core};
use super::super::trial_tree::{Chain, chains};
use super::super::under_probe::{au, n2, p, q, s2, s3, three_views};
use super::super::under_r::{at, probed, read};
use super::{Against, compare, sight};
use crate::probe::{Log, Probe, Saw, Sight};
use crate::toy;

/// One candidate of the probe r/p: n, f and g/x.
fn candidate(n: Part, f: bool, x: i64) -> Vec<Part> {
    vec![n, Part::Flag(f), Part::Int(x)]
}

/// Root scope r: the unknowns n and f, cells over the probe p, which read
/// their opener; over_input, a cell over "i0" = 7; over_n, a cell over n
/// and the constant 10; list, a collection of n cells over the constant
/// 1; the guard g on f over "g.m", passing p as "opener", holding m, a cell
/// over the constant 3, the unknown x, a cell over the opener, and y, a
/// cell over x; w, a cell over f; and the probe p over n, f and g/x,
/// trying `candidates`, reading `constraints`.
fn on_trial(candidates: &[Vec<Part>], constraints: &[Bind]) -> Inputs {
    let g = decl(
        ToyKind::Guard,
        [
            ("condition", read(&["f"])),
            ("members", input("g.m")),
            ("opener", read(&["p"])),
        ],
    );
    let g_members = members([
        (step("m"), cell([constant(int(3))])),
        (step("x"), cell([passed("opener", [])])),
        (step("y"), cell([read(&["x"])])),
    ]);
    let unknowns = [read(&["n"]), read(&["f"]), read(&["g", "x"])];
    let held = members([
        (step("n"), cell([read(&["p"])])),
        (step("f"), cell([read(&["p"])])),
        (step("over_input"), cell([input("i0")])),
        (step("over_n"), cell([read(&["n"]), constant(int(10))])),
        (step("list"), collection(read(&["n"]), input("elem"))),
        (step("g"), g),
        (step("w"), cell([read(&["f"])])),
        (
            step("p"),
            probe(input("problem"), unknowns, constraints.iter().cloned()),
        ),
    ]);
    let count = u64::try_from(constraints.len()).expect("a few constraints");
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (named("r.m"), held),
        (named("i0"), int(7)),
        (named("elem"), declaration(cell([constant(int(1))]))),
        (named("g.m"), g_members),
        (named("problem"), problem(candidates.to_vec(), count)),
    ])
}

/// The log the probe r/p answers on `core`, on the snapshot of `design`.
fn logged(mut core: Core, design: &Inputs) -> Log {
    let snapshot = core.snapshot(to_core(design));
    let answer = toy::answer_alone_and_end(&mut core, &snapshot, &at(&["p"]).to_core());
    toy::value_of::<Log>(answer)
}

/// What the comparison finds of the log an honest core gives on `design`.
fn compared_honestly(design: &Inputs) -> BTreeSet<Shape> {
    let core = toy_core(
        Store::default(),
        &toy::World::default(),
        &toy::Faults::default(),
    );
    let log = logged(core, design);
    match compare(design, &probed(design, &at(&["p"])), &at(&["p"]), &log) {
        Ok(shapes) => shapes,
        Err(contradiction) => panic!("the honest core contradicts: {contradiction}"),
    }
}

#[test]
fn a_count_on_trial_equals_the_edited_snapshot() {
    let candidates = [1, 3].map(|n| candidate(Part::Int(n), true, 5));
    let element = |at: u64| declarer([step("list"), index(at)]);
    let design = on_trial(&candidates, &[element(0), element(2)]);
    let shapes = compared_honestly(&design);
    assert!(
        shapes.contains(&Shape::EditedTrialCountOnTrial),
        "{shapes:?}"
    );
}

#[test]
fn a_guard_on_trial_equals_the_edited_snapshot() {
    let candidates = [true, false].map(|f| candidate(Part::Int(1), f, 5));
    let design = on_trial(&candidates, &[read(&["g", "m"])]);
    let shapes = compared_honestly(&design);
    assert!(
        shapes.contains(&Shape::EditedTrialGuardOnTrial),
        "{shapes:?}"
    );
}

#[test]
fn a_supposed_value_below_an_absent_parent_equals_the_edited_snapshot() {
    let candidates = [false, true].map(|f| candidate(Part::Int(1), f, 5));
    let design = on_trial(&candidates, &[read(&["g", "x"]), read(&["g", "y"])]);
    let shapes = compared_honestly(&design);
    assert!(
        shapes.contains(&Shape::EditedTrialSupposedBelowAbsentParent),
        "{shapes:?}"
    );
}

#[test]
fn a_supposed_value_of_another_type_equals_the_edited_snapshot() {
    let candidates = [
        candidate(Part::Flag(true), true, 5),
        candidate(Part::Int(2), true, 5),
    ];
    let constraints = [
        read(&["w"]),
        read(&["g", "m"]),
        declarer([step("list"), index(0)]),
        read(&["over_n"]),
    ];
    let shapes = compared_honestly(&on_trial(&candidates, &constraints));
    assert!(
        shapes.contains(&Shape::EditedTrialSupposedOtherType),
        "{shapes:?}"
    );
}

#[test]
fn a_read_that_did_not_depend_equals_the_unedited_snapshot() {
    let candidates = [1, 2].map(|n| candidate(Part::Int(n), true, 5));
    let design = on_trial(&candidates, &[read(&["over_input"]), read(&["over_n"])]);
    let shapes = compared_honestly(&design);
    assert!(
        shapes.contains(&Shape::EditedTrialReadDidNotDepend),
        "{shapes:?}"
    );
}

/// What a faulty probe does to the honest probe's log.
pub(crate) trait Fault: 'static {
    fn misreport(log: &Log) -> Log;
}

/// Each trial's reads are reported under another candidate: the trials of
/// the log reversed.
pub(crate) struct TrialsReversed;

impl Fault for TrialsReversed {
    fn misreport(log: &Log) -> Log {
        Log(log.0.iter().rev().cloned().collect())
    }
}

/// Every read is reported as not depending on its view.
struct NeverDepended;

impl Fault for NeverDepended {
    fn misreport(log: &Log) -> Log {
        let undepended = |saw: &Saw| Saw::of(saw.sight.clone(), false);
        Log(log
            .0
            .iter()
            .map(|trial| trial.iter().map(undepended).collect())
            .collect())
    }
}

/// The last trial is left out of the log.
struct LastTrialDropped;

impl Fault for LastTrialDropped {
    fn misreport(log: &Log) -> Log {
        let kept = log.0.len().saturating_sub(1);
        Log(log.0[..kept].to_vec())
    }
}

/// The probe, its log misreported by `F`, registered in the probe's place.
pub(crate) struct FaultyProbe<F>(PhantomData<fn() -> F>);

impl<F: Fault> Kind for FaultyProbe<F> {
    type Out = Log;
    const ID: KindId = Probe::ID;
    const VERSION: u32 = Probe::VERSION;

    async fn run(cx: &Cx) -> Produced<Log> {
        match <Probe as Kind>::run(cx).await {
            Produced::Deterministic(Outcome::Value(log)) => {
                Produced::Deterministic(Outcome::of(F::misreport(&log)))
            }
            honest => honest,
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The design the faulty probes are compared on: n tried at 1 and 3, read
/// through over_input, which did not depend, and over_n, which did.
pub(crate) fn faulty_design() -> Inputs {
    let candidates = [1, 3].map(|n| candidate(Part::Int(n), true, 5));
    on_trial(&candidates, &[read(&["over_input"]), read(&["over_n"])])
}

#[test]
fn a_probe_reporting_each_trial_under_another_candidate_contradicts_the_edited_snapshot() {
    let design = faulty_design();
    let log = logged(
        core_with_probe::<FaultyProbe<TrialsReversed>>(
            Store::default(),
            &toy::World::default(),
            &toy::Faults::default(),
        ),
        &design,
    );
    let contradiction = compare(&design, &probed(&design, &at(&["p"])), &at(&["p"]), &log)
        .expect_err("over_n is 11 under n = 1 and 13 under n = 3");
    assert_eq!(contradiction.against, Against::Edited, "{contradiction}");
    assert_eq!(contradiction.place, at(&["over_n"]), "{contradiction}");
}

#[test]
fn a_probe_flagging_every_read_not_depended_contradicts_the_unedited_snapshot() {
    let design = faulty_design();
    let log = logged(
        core_with_probe::<FaultyProbe<NeverDepended>>(
            Store::default(),
            &toy::World::default(),
            &toy::Faults::default(),
        ),
        &design,
    );
    let contradiction = compare(&design, &probed(&design, &at(&["p"])), &at(&["p"]), &log)
        .expect_err("over_n depended on n, which in the snapshot reads the probe");
    assert_eq!(contradiction.against, Against::Enclosing, "{contradiction}");
    assert_eq!(contradiction.place, at(&["over_n"]), "{contradiction}");
    let wrong = Failure::WrongType {
        expected: type_name::<i64>(),
        found: type_name::<Log>(),
    };
    assert_eq!(
        contradiction.answer,
        Sight::Failed(wrong),
        "outside the view n is a cell over the probe's log"
    );
}

#[test]
#[should_panic(expected = "logged 1 trials where the reference ran 2")]
fn a_log_missing_a_trial_the_reference_ran_is_refused() {
    let design = faulty_design();
    let log = logged(
        core_with_probe::<FaultyProbe<LastTrialDropped>>(
            Store::default(),
            &toy::World::default(),
            &toy::Faults::default(),
        ),
        &design,
    );
    let _ = compare(&design, &probed(&design, &at(&["p"])), &at(&["p"]), &log);
}

#[test]
fn the_nested_comparison_meets_each_shape_of_views_inside_views() {
    let shapes = compared_honestly(&three_views(false));
    for shape in [
        Shape::EditedTrialThreeViewsDeep,
        Shape::EditedTrialReachedFollower,
        Shape::EditedTrialReachedDeferredFromTwoViews,
        Shape::EditedTrialAnswerStayed,
    ] {
        assert!(shapes.contains(&shape), "{shape:?} in {shapes:?}");
    }
    let with_pair = compared_honestly(&three_views(true));
    assert!(
        with_pair.contains(&Shape::EditedTrialLoopAccepted),
        "{with_pair:?}"
    );
}

/// What a fresh core answers at `place` on `edited`, as a probe sees it.
fn sight_on(edited: &EditedSnapshot, place: &ModelPath) -> Sight {
    let mut core = fresh_core();
    let snapshot = core.snapshot(edited.inputs().to_vec());
    sight(toy::answer_alone(&mut core, &snapshot, &place.to_core()))
}

/// The chains under the probe whose openers are `openers`, outermost
/// first.
fn chains_of<'r>(
    reference: &'r super::super::reference::Reference,
    openers: &[ModelPath],
) -> Vec<Chain<'r>> {
    chains(reference, &p())
        .into_iter()
        .filter(|chain| chain.links().iter().map(|link| link.opener).eq(openers))
        .collect()
}

#[test]
fn the_answer_that_stays_decides_what_q_reads_under_the_probe_s_trial() {
    let design = three_views(false);
    let reference = probed(&design, &p());
    let under_s3 = chains_of(&reference, &[p(), s3()]);
    assert_eq!(under_s3.len(), 4, "S3, counting 1, tries m = 0 to 3");
    for chain in &under_s3 {
        let enclosing = chain.enclosing().expect("a chain of two");
        let outer = EditedSnapshot::of_chain(&design, &enclosing, &[]).expect("n is a member");
        let s2_there = sight_on(&outer, &s2());
        let mut core = fresh_core();
        let snapshot = core.snapshot(outer.inputs().to_vec());
        let stays = stayed(toy::answer_alone(&mut core, &snapshot, &s2().to_core()))
            .unwrap_or_else(|| panic!("S2 answers a solution: {s2_there:?}"));
        let answered = chain.innermost().trial.answer(&q()).map(|q| &q.outcome);
        let Some(Expect::Value(Out::Int(saw))) = answered else {
            panic!("S3's trial reads q as an int: {answered:?}");
        };
        let saw = Sight::Int(*saw);
        let without = EditedSnapshot::of_chain(&design, chain, &[]).expect("m is a member");
        let with = EditedSnapshot::of_chain(&design, chain, &[(s2(), stays)])
            .expect("S2 is a member of the group");
        assert_ne!(
            sight_on(&without, &q()),
            saw,
            "worked out again with m held, S2 chooses another n2 (len/k)"
        );
        assert_eq!(sight_on(&with, &q()), saw, "S2 held at its answer there");
    }
}

/// The first read of each trial is reported one more than it saw.
struct FirstReadOff;

impl Fault for FirstReadOff {
    fn misreport(log: &Log) -> Log {
        let off = |(at, saw): (usize, &Saw)| match (at, &saw.sight) {
            (0, Sight::Int(seen)) => Saw::of(Sight::Int(seen + 1), saw.depended),
            _ => saw.clone(),
        };
        Log(log
            .0
            .iter()
            .map(|trial| trial.iter().enumerate().map(off).collect())
            .collect())
    }
}

#[test]
fn a_probe_misreporting_the_outer_solve_s_part_contradicts_the_chain_s_edited_snapshot() {
    let design = three_views(false);
    let log = logged(
        core_with_probe::<FaultyProbe<FirstReadOff>>(
            Store::default(),
            &toy::World::default(),
            &toy::Faults::default(),
        ),
        &design,
    );
    let contradiction = compare(&design, &probed(&design, &p()), &p(), &log)
        .expect_err("elems/[0]/n is S2's part, 1, reported as 2");
    assert_eq!(contradiction.against, Against::Edited, "{contradiction}");
    assert_eq!(contradiction.place, n2(), "{contradiction}");
    assert_eq!(contradiction.chain, [(p(), 0)], "{contradiction}");
}

#[test]
fn a_read_of_a_nested_trial_that_did_not_depend_is_compared_with_the_enclosing_edited_snapshot() {
    let design = three_views(true);
    let log = logged(
        toy_core(
            Store::default(),
            &toy::World::default(),
            &toy::Faults::default(),
        ),
        &design,
    );
    let flagged = log.0.iter().flatten().all(|saw| saw.depended);
    assert!(
        flagged,
        "every read of the probe depended on its view: {log:?}"
    );
    let shapes = compared_honestly(&design);
    assert!(
        shapes.contains(&Shape::EditedTrialReadDidNotDepend),
        "ka in a's trial reads bu, which b, deferred, answers: {shapes:?}"
    );
}

#[test]
fn the_probe_s_read_of_the_pair_fails_in_the_core_and_in_the_fresh_core_and_agrees() {
    let design = three_views(true);
    let log = logged(
        toy_core(
            Store::default(),
            &toy::World::default(),
            &toy::Faults::default(),
        ),
        &design,
    );
    let [trial] = &log.0[..] else {
        panic!("the probe tries n = 1 only");
    };
    let read_au = &trial[3].sight;
    assert!(matches!(read_au, Sight::Failed(_)), "{read_au:?}");
    let reference = probed(&design, &p());
    let [chain] = chains_of(&reference, &[p()])
        .try_into()
        .unwrap_or_else(|_| panic!("one probe trial"));
    let edited = EditedSnapshot::of_chain(&design, &chain, &[]).expect("n is a member");
    let fresh = sight_on(&edited, &au());
    assert!(
        matches!(fresh, Sight::Failed(_)),
        "a and b on a ring: {fresh:?}"
    );
    compared_honestly(&design);
}
