//! A changed limit setting (contract 7.6, 4.2, 4.4; PRD 12.2, leaf ξ₃): a
//! snapshot whose depth or children setting differs from the one it was
//! edited from inherits what the live requests there keep, and treats as
//! changed every inherited path whose check now comes out otherwise. Each
//! request on a snapshot is left live until the first request on the next
//! one has run, so that the next one inherits. Each answer is pinned to
//! what a fresh core tells for the same snapshot and demand, the
//! catalogue's call's to the failure written out, and each test
//! shows that the snapshot inherited: it resolves fewer paths than a fresh
//! core does.

use std::iter;

use reify_eval_core::{
    Answer, Binding, Builder, Core, Cx, Declaration, Erased, Failure, Hash128, Input, InputKey,
    Kind, KindId, Limit, Outcome, Path, Produced, Ref, Request, Snapshot,
};

use crate::t_model;
use crate::toy::{self, Call, Calls, Cell, Contented, Got, got};

/// What a fresh core built by `builder` tells a request for `paths` on a
/// snapshot of `inputs`, one answer per path in order, and how many paths
/// it resolved.
fn fresh(
    builder: Builder,
    inputs: &[(InputKey, Input)],
    paths: &[&Path],
) -> (Vec<Answer<Erased>>, u64) {
    let mut core = builder.build();
    let snapshot = core.snapshot(inputs.iter().cloned());
    let answers = toy::answers_to(&mut core, &snapshot, paths);
    (answers, core.counters().paths_resolved())
}

/// A fresh request for `paths` on `snapshot`, run to idle and left live,
/// its answer at each path in order, and how many paths it resolved.
fn evaluated(
    core: &mut Core,
    snapshot: &Snapshot,
    paths: &[&Path],
) -> (Request, Vec<Answer<Erased>>, u64) {
    let before = core.counters().paths_resolved();
    let (request, events) = toy::evaluate_to_idle(core, snapshot, paths);
    let answers = paths
        .iter()
        .map(|path| toy::answer_at(&events, &request, path))
        .collect();
    (request, answers, core.counters().paths_resolved() - before)
}

/// `answers` typed as i64s: a value of another type, such as a scope's,
/// reads as the failure naming both types on either core.
fn i64s(answers: Vec<Answer<Erased>>) -> Vec<Answer<i64>> {
    answers.into_iter().map(Answer::downcast).collect()
}

fn value(value: i64) -> Answer<i64> {
    Answer::Final(Outcome::of(value))
}

fn failure(failure: Failure) -> Answer<i64> {
    Answer::Final(Outcome::Failure(failure))
}

fn blocked() -> Failure {
    Failure::BlockedBy {
        at: Ref::binding("0"),
    }
}

/// `snapshot` with the setting of `limit` set to `value`.
fn with_setting(snapshot: &Snapshot, limit: Limit, value: u64) -> Snapshot {
    toy::edited(snapshot, [toy::limit(limit, value)])
}

/// The path `nexts` Ts below root, then `then`: root is at depth 0, so the
/// T there is at depth `nexts`.
fn below_root(nexts: usize, then: &[&str]) -> Path {
    let steps: Vec<&str> = iter::repeat_n("next", nexts)
        .chain(then.iter().copied())
        .collect();
    toy::below("root", &steps)
}

/// How many children the call at root "calls" declares, one per term.
const CALLED: usize = 100_000;

/// The catalogue's model: root is the chain model's T, with d = 70 and
/// live = true, so root/next^k/leaf is at depth k + 1 and the leaf of the
/// T at depth 70 answers 1. Beside it, under a children setting of 1,000,
/// the root call "calls" over `CALLED` constant terms, whose one looping
/// site declares a cell per term. `at_depth` adds the depth setting.
fn catalogue() -> Vec<(InputKey, Input)> {
    let terms = iter::repeat_n(toy::constant(1), CALLED);
    let sites = Calls(vec![toy::site(&[1], true, 0, Declaration::new(Cell::ID))]);
    let mut inputs = vec![
        toy::named("d", 70_i64),
        toy::named("live", true),
        toy::named("calls.sites", sites),
        toy::root("root", t_model::t(toy::input("d"), toy::input("live"))),
        toy::root("calls", toy::call(terms, toy::input("calls.sites"))),
        toy::limit(Limit::ChildrenPerNode, 1000),
    ];
    inputs.extend(t_model::chain());
    inputs
}

/// `catalogue` under the depth setting `depth`. An input shares its value
/// and keeps its content hash, so the call's terms are built and hashed
/// once however many snapshots hold them.
fn at_depth(catalogue: &[(InputKey, Input)], depth: u64) -> Vec<(InputKey, Input)> {
    let mut inputs = catalogue.to_vec();
    inputs.push(toy::limit(Limit::Depth, depth));
    inputs
}

fn with_t_and_calls() -> Builder {
    t_model::with_t_kinds()
        .kind::<Call>()
        .expect("the call's kind id is its own")
}

/// The catalogue entry (counter-examples, leaf ξ₃), each request also
/// demanding root/next^2/leaf, the leaf just above the cut at depth 3.
#[test]
fn changing_a_limit_setting_reaches_every_path_whose_check_changes() {
    let leaf = below_root(0, &["leaf"]);
    let above_cut = below_root(2, &["leaf"]);
    let at_4 = below_root(3, &["leaf"]);
    let at_65 = below_root(64, &["leaf"]);
    let demand = [&leaf, &above_cut, &at_4, &at_65];
    let catalogue = catalogue();
    let fresh_at = |depth| {
        let inputs = at_depth(&catalogue, depth);
        let (answers, resolved) = fresh(with_t_and_calls(), &inputs, &demand);
        (i64s(answers), resolved)
    };

    let mut core = with_t_and_calls().build();
    let at_64_snapshot = core.snapshot(at_depth(&catalogue, 64));
    let (at_64, answers, _) = evaluated(&mut core, &at_64_snapshot, &demand);
    let answers = i64s(answers);
    assert_eq!(
        answers,
        [
            failure(blocked()),
            failure(blocked()),
            failure(blocked()),
            failure(Failure::TooDeep { limit: 64 }),
        ],
        "depth 64"
    );
    assert_eq!(answers, fresh_at(64).0, "depth 64, as a fresh core");

    let at_100_snapshot = with_setting(&at_64_snapshot, Limit::Depth, 100);
    let (at_100, answers, resolved) = evaluated(&mut core, &at_100_snapshot, &demand);
    core.end(at_64);
    let answers = i64s(answers);
    assert_eq!(
        answers,
        [value(1), value(1), value(1), value(1)],
        "depth 100"
    );
    let (fresh_answers, fresh_resolved) = fresh_at(100);
    assert_eq!(answers, fresh_answers, "depth 100, as a fresh core");
    assert!(
        resolved < fresh_resolved,
        "depth 100 inherits: {resolved} paths resolved, {fresh_resolved} fresh"
    );

    let at_3_snapshot = with_setting(&at_100_snapshot, Limit::Depth, 3);
    let (at_3, answers, resolved) = evaluated(&mut core, &at_3_snapshot, &demand);
    core.end(at_100);
    let answers = i64s(answers);
    let too_deep = || failure(Failure::TooDeep { limit: 3 });
    assert_eq!(
        answers,
        [
            failure(blocked()),
            failure(blocked()),
            too_deep(),
            too_deep()
        ],
        "depth 3: root/next^64/leaf answers the failure of the T at depth 4"
    );
    let (fresh_answers, fresh_resolved) = fresh_at(3);
    assert_eq!(answers, fresh_answers, "depth 3, as a fresh core");
    assert!(
        resolved < fresh_resolved,
        "depth 3 inherits: {resolved} paths resolved, {fresh_resolved} fresh"
    );

    let calls = toy::at("calls");
    let (called, answers, _) = evaluated(&mut core, &at_3_snapshot, &[&calls]);
    assert_eq!(
        i64s(answers),
        [failure(Failure::TooManyChildren { limit: 1000 })],
        "the call"
    );
    core.end(called);
    core.end(at_3);
}

/// Answers the i64 it reads at "0": the kind of the independent roots,
/// so that their body runs are counted apart from every other node's.
struct Own;

impl Kind for Own {
    type Out = i64;
    const ID: KindId = KindId("limit_changes.own");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(cx.read::<i64>(&Ref::binding("0")).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `builder` with the independent roots' kind.
fn with_own(builder: Builder) -> Builder {
    builder
        .kind::<Own>()
        .expect("the independent roots' kind id is its own")
}

/// How many independent roots the scope and call tests keep beside what
/// the setting moves.
const INDEPENDENT: usize = 3;

/// The roots w0, w1, …, each answering its own input.
fn independent() -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let names: Vec<String> = (0..INDEPENDENT).map(|i| format!("w{i}")).collect();
    let mut inputs = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let own = format!("{name}.own");
        let value = i64::try_from(i).expect("few roots") + 100;
        inputs.push(toy::named(&own, value));
        let declaration = Declaration::new(Own::ID).bind("0", toy::input(&own));
        inputs.push(toy::root(name, declaration));
    }
    (inputs, names.iter().map(|name| toy::at(name)).collect())
}

/// How many bodies of the independent roots `core` has run.
fn own_runs(core: &Core) -> u64 {
    core.counters().body_runs(Own::ID)
}

/// Root scope R with the scope inner, whose members a, b and c are cells
/// over the input v = 1, and reader, a cell over R/inner/a; beside them
/// the independent roots; under the children setting `children`.
fn scoped(children: u64) -> Vec<(InputKey, Input)> {
    let three = toy::members(["a", "b", "c"].map(|name| (name, toy::cell(&["v"]))));
    let mut inputs = vec![
        toy::named("v", 1_i64),
        toy::named("inner.members", three),
        toy::limit(Limit::ChildrenPerNode, children),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("inner", toy::scope("inner.members")),
            ("reader", toy::cell_over([toy::sibling(&["inner", "a"])])),
        ]),
    ));
    inputs.extend(independent().0);
    inputs
}

/// The children setting goes 3 (legal), 2, then 4: never back to 3, since
/// equal inputs make the same snapshot, whose open index inherits nothing.
#[test]
fn a_children_setting_change_moves_a_kept_scope_across_it_and_back() {
    let inner = toy::below("R", &["inner"]);
    let members: Vec<Path> = ["a", "b", "c"]
        .map(|name| toy::below("R", &["inner", name]))
        .into();
    let reader = toy::below("R", &["reader"]);
    let independent = independent().1;
    let demand: Vec<&Path> = iter::once(&inner)
        .chain(&members)
        .chain([&reader])
        .chain(&independent)
        .collect();
    let fresh_at = |children| {
        let (answers, resolved) = fresh(with_own(toy::with_scope()), &scoped(children), &demand);
        (i64s(answers), resolved)
    };

    let mut core = with_own(toy::with_scope()).build();
    let at_3_snapshot = core.snapshot(scoped(3));
    let (at_3, answers, _) = evaluated(&mut core, &at_3_snapshot, &demand);
    assert!(
        matches!(answers[0], Answer::Final(Outcome::Value(_))),
        "inner at 3: {:?}",
        answers[0]
    );
    assert_eq!(i64s(answers), fresh_at(3).0, "at 3, as a fresh core");

    let ran = own_runs(&core);
    let at_2_snapshot = with_setting(&at_3_snapshot, Limit::ChildrenPerNode, 2);
    let (at_2, answers, resolved) = evaluated(&mut core, &at_2_snapshot, &demand);
    core.end(at_3);
    let answers = i64s(answers);
    let too_many = || failure(Failure::TooManyChildren { limit: 2 });
    assert_eq!(
        answers[..5],
        [
            too_many(),
            too_many(),
            too_many(),
            too_many(),
            failure(blocked())
        ],
        "at 2: inner and its members fail, and the reader is blocked"
    );
    let (fresh_answers, fresh_resolved) = fresh_at(2);
    assert_eq!(answers, fresh_answers, "at 2, as a fresh core");
    assert_eq!(
        own_runs(&core),
        ran,
        "at 2, no independent root's body runs"
    );
    assert!(
        resolved < fresh_resolved,
        "at 2 inherits: {resolved} paths resolved, {fresh_resolved} fresh"
    );

    let at_4_snapshot = with_setting(&at_2_snapshot, Limit::ChildrenPerNode, 4);
    let (at_4, answers, resolved) = evaluated(&mut core, &at_4_snapshot, &demand);
    core.end(at_2);
    assert!(
        matches!(answers[0], Answer::Final(Outcome::Value(_))),
        "inner at 4: {:?}",
        answers[0]
    );
    let answers = i64s(answers);
    assert_eq!(
        answers[1..5],
        [value(1), value(1), value(1), value(1)],
        "at 4"
    );
    let (fresh_answers, fresh_resolved) = fresh_at(4);
    assert_eq!(answers, fresh_answers, "at 4, as a fresh core");
    assert_eq!(
        own_runs(&core),
        ran,
        "at 4, no independent root's body runs"
    );
    assert!(
        resolved < fresh_resolved,
        "at 4 inherits: {resolved} paths resolved, {fresh_resolved} fresh"
    );
    core.end(at_4);
}

/// Root scope R with the call R/call over the loads 10, 20 and 30, whose
/// one site [1] declares a cell per load, and reader, a cell over R/call;
/// beside them the independent roots; under the children setting
/// `children`. The call answers the loads' sum plus its children's, 120.
fn called(children: u64) -> Vec<(InputKey, Input)> {
    let terms = ["l0", "l1", "l2"].map(toy::input);
    let sites = Calls(vec![toy::site(&[1], true, 0, Declaration::new(Cell::ID))]);
    let mut inputs = vec![
        toy::named("calls", sites),
        toy::named("l0", 10_i64),
        toy::named("l1", 20_i64),
        toy::named("l2", 30_i64),
        toy::limit(Limit::ChildrenPerNode, children),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("call", toy::call(terms, toy::input("calls"))),
            ("reader", toy::cell_over([toy::sibling(&["call"])])),
        ]),
    ));
    inputs.extend(independent().0);
    inputs
}

/// The setting goes 3, 2, then 4. At 2 the call fails while the children
/// its run declared keep their answers (contract 7.1, 7.6); its body runs
/// once in all, later snapshots finding its result in the store.
#[test]
fn a_children_setting_change_moves_a_kept_call_across_it_and_its_children_keep_their_answers() {
    let call = toy::below("R", &["call"]);
    let children: Vec<Path> = (0..3)
        .map(|index| call.child(toy::call_step(&[1], Some(index))))
        .collect();
    let reader = toy::below("R", &["reader"]);
    let independent = independent().1;
    let demand: Vec<&Path> = iter::once(&call)
        .chain(&children)
        .chain([&reader])
        .chain(&independent)
        .collect();
    let fresh_at = |setting| {
        let (answers, resolved) = fresh(with_own(toy::with_calls()), &called(setting), &demand);
        (i64s(answers), resolved)
    };
    let loads = || [value(10), value(20), value(30)];

    let mut core = with_own(toy::with_calls()).build();
    let at_3_snapshot = core.snapshot(called(3));
    let (at_3, answers, _) = evaluated(&mut core, &at_3_snapshot, &demand);
    let ran = own_runs(&core);
    let answers = i64s(answers);
    assert_eq!(
        answers[..5],
        [&[value(120)][..], &loads(), &[value(120)]].concat()
    );
    assert_eq!(answers, fresh_at(3).0, "at 3, as a fresh core");

    let at_2_snapshot = with_setting(&at_3_snapshot, Limit::ChildrenPerNode, 2);
    let (at_2, answers, resolved) = evaluated(&mut core, &at_2_snapshot, &demand);
    core.end(at_3);
    let answers = i64s(answers);
    let too_many = failure(Failure::TooManyChildren { limit: 2 });
    assert_eq!(
        answers[..5],
        [&[too_many][..], &loads(), &[failure(blocked())]].concat(),
        "at 2: the call fails, its children keep their answers, the reader is blocked"
    );
    let (fresh_answers, fresh_resolved) = fresh_at(2);
    assert_eq!(answers, fresh_answers, "at 2, as a fresh core");
    assert_eq!(
        own_runs(&core),
        ran,
        "at 2, no independent root's body runs"
    );
    assert!(
        resolved < fresh_resolved,
        "at 2 inherits: {resolved} paths resolved, {fresh_resolved} fresh"
    );

    let at_4_snapshot = with_setting(&at_2_snapshot, Limit::ChildrenPerNode, 4);
    let (at_4, answers, resolved) = evaluated(&mut core, &at_4_snapshot, &demand);
    core.end(at_2);
    let answers = i64s(answers);
    assert_eq!(
        answers[..5],
        [&[value(120)][..], &loads(), &[value(120)]].concat()
    );
    let (fresh_answers, fresh_resolved) = fresh_at(4);
    assert_eq!(answers, fresh_answers, "at 4, as a fresh core");
    assert_eq!(
        own_runs(&core),
        ran,
        "at 4, no independent root's body runs"
    );
    assert!(
        resolved < fresh_resolved,
        "at 4 inherits: {resolved} paths resolved, {fresh_resolved} fresh"
    );
    assert_eq!(
        core.counters().body_runs(Call::ID),
        1,
        "the call's body runs once; later snapshots find it in the store"
    );
    core.end(at_4);
}

/// Root scope R with s, a toy solve over the unknown R/x, trying -2 to 2,
/// whose one constraint is the cell c over R/g/y; x, the part s solves;
/// g, a scope whose binding x names R/x and whose member y is a cell over
/// that binding, passed along, so that y, at depth 2, reads the trial and
/// is read only inside s's views; and w, a cell over its own input. Under
/// the depth setting `depth`.
fn solved_through_a_member(depth: u64) -> Vec<(InputKey, Input)> {
    let y = toy::cell_over([Binding::Passed(Ref::binding("x"))]);
    let mut inputs = vec![
        toy::named("problem", toy::ints(-2..=2, 1)),
        toy::named("g.members", toy::members([("y", y)])),
        toy::named("w.own", 5_i64),
        toy::limit(Limit::Depth, depth),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            (
                "s",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["x"])],
                    [toy::sibling(&["c"])],
                ),
            ),
            ("x", toy::solved_int(toy::sibling(&["s"]), 0)),
            ("c", toy::cell_over([toy::sibling(&["g", "y"])])),
            ("g", toy::scope("g.members").bind("x", toy::sibling(&["x"]))),
            ("w", toy::cell(&["w.own"])),
        ]),
    ));
    inputs
}

/// The depth setting goes 2, then 1: R/g/y is then too deep under every
/// trial, which the solve's own reads outside its views never show.
#[test]
fn a_kept_solve_is_answered_again_when_a_depth_change_cuts_a_node_its_trials_read() {
    let (s, x, w) = (
        toy::below("R", &["s"]),
        toy::below("R", &["x"]),
        toy::below("R", &["w"]),
    );
    let demand = [&s, &x, &w];
    let fresh_at = |depth| {
        let (answers, resolved) =
            fresh(toy::with_solve(), &solved_through_a_member(depth), &demand);
        let told: Vec<Got> = answers.into_iter().map(got).collect();
        (told, resolved)
    };

    let mut core = toy::with_solve().build();
    let at_2_snapshot = core.snapshot(solved_through_a_member(2));
    let (at_2, answers, _) = evaluated(&mut core, &at_2_snapshot, &demand);
    let at_2_told: Vec<Got> = answers.into_iter().map(got).collect();
    assert_eq!(
        at_2_told,
        [Got::solution(0), Got::Int(0), Got::Int(5)],
        "depth 2: the first trial with y >= 0"
    );
    assert_eq!(at_2_told, fresh_at(2).0, "depth 2, as a fresh core");

    let at_1_snapshot = with_setting(&at_2_snapshot, Limit::Depth, 1);
    let (at_1, answers, resolved) = evaluated(&mut core, &at_1_snapshot, &demand);
    core.end(at_2);
    let at_1_told: Vec<Got> = answers.into_iter().map(got).collect();
    let (fresh_told, fresh_resolved) = fresh_at(1);
    assert_eq!(at_1_told, fresh_told, "depth 1, as a fresh core");
    assert_ne!(at_1_told[0], at_2_told[0], "the solve's answer changes");
    assert!(
        resolved < fresh_resolved,
        "depth 1 inherits: {resolved} paths resolved, {fresh_resolved} fresh"
    );
    core.end(at_1);
}

/// Root scope R with the scope inner, whose members m_0 … m_{n-1} are
/// cells over the input v, under the children setting 10n: inner declares
/// n children, well within it.
fn wide_scope(n: u64) -> Vec<(InputKey, Input)> {
    let names: Vec<String> = (0..n).map(|k| format!("m{k}")).collect();
    let cells = toy::members(names.iter().map(|name| (name.as_str(), toy::cell(&["v"]))));
    let mut inputs = vec![
        toy::named("v", 1_i64),
        toy::named("inner.members", cells),
        toy::limit(Limit::ChildrenPerNode, 10 * n),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("inner", toy::scope("inner.members"))]),
    ));
    inputs
}

/// A scope of n children (`wide_scope`), demanded by S1's request, left
/// live; S2, S1 with the children setting 10n + 1, inherits R and inner,
/// and to decide whether either check comes out otherwise counts the
/// children each value declares (`limit_check::changed_by_settings`): R's
/// one, inner, and inner's n, each step looked at though the two entries
/// are two index entries touched whatever their number. Leo's ruling of
/// 2026-12-23 (esc-11515-13, item 53) makes this task count those steps,
/// each a bookkeeping step, so S2's bookkeeping steps less n are one
/// figure at every size. S2's answer is a fresh core's.
#[test]
fn a_changed_children_setting_counts_a_bookkeeping_step_for_each_child_it_counts() {
    let inner = toy::below("R", &["inner"]);
    let demand = [&inner];
    let sizes = [10_u64, 100, 1000];
    let mut beyond = Vec::new();
    for n in sizes {
        let inputs = wide_scope(n);
        let mut core = toy::with_scope().build();
        let s1 = core.snapshot(inputs.clone());
        let (earlier, _, _) = evaluated(&mut core, &s1, &demand);
        let s2 = with_setting(&s1, Limit::ChildrenPerNode, 10 * n + 1);
        let before = core.counters().bookkeeping_steps();
        let (later, answers, _) = evaluated(&mut core, &s2, &demand);
        let steps = core.counters().bookkeeping_steps() - before;
        beyond.push(steps.checked_sub(n).unwrap_or_else(|| {
            panic!("S2 takes {steps} bookkeeping steps at n = {n}, fewer than inner's n children")
        }));
        let setting = [toy::limit(Limit::ChildrenPerNode, 10 * n + 1)];
        let (fresh_answers, _) = fresh(
            toy::with_scope(),
            &toy::with_changed(&inputs, &setting),
            &demand,
        );
        assert_eq!(
            i64s(answers),
            i64s(fresh_answers),
            "S2 as a fresh core, at n = {n}"
        );
        core.end(later);
        core.end(earlier);
    }
    let what = "S2's bookkeeping steps less inner's n children counted";
    toy::assert_same_figure(&sizes, &beyond, what);
}
