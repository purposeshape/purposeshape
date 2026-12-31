//! Inheriting a node whose body declared children (contract 7.1, 4.4):
//! what a new snapshot answers at and under such a node is what a fresh
//! evaluation answers, and a kept declarer and its children cost no work
//! where nothing they read changed. The kinds here are this module's own
//! (PRD 5.4), each counted apart.

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Erased, Failure, Hash128, Input,
    InputKey, Kind, KindId, Limit, Link, Outcome, Path, Produced, Ref, Request, Snapshot, Space,
    Step, Turn, Wanted,
};

use crate::tally::{self, Tallied};
use crate::toy::{
    self, Call, Calls, Cell, Contented, Members, Scope, Watch, Work, after_an_unrelated_edit,
    edited, live_i64, rested_i64, told_i64, with_changed,
};

/// The space of the child a peak check declares.
const CHECK_SPACE: Space = Space::Named("inherited_children.check");

/// The step of the child X a peak check declares.
fn x_step() -> Step {
    Step::chain(CHECK_SPACE, [Link::Site(1)])
}

/// Answers the i64 it reads at "peak".
struct Peak;

impl Kind for Peak {
    type Out = i64;
    const ID: KindId = KindId("inherited_children.peak");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(cx.read::<i64>(&Ref::binding("peak")).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `ok = if flag then X.peak < 400 else true`: reads the bool at "flag";
/// true declares X, a peak of 300, at `x_step`, reads it and answers
/// whether it is under 400; false answers true. Its content is the same
/// either way.
struct PeakCheck;

impl Kind for PeakCheck {
    type Out = bool;
    const ID: KindId = KindId("inherited_children.peak_check");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<bool> {
        Produced::Deterministic(match cx.read::<bool>(&Ref::binding("flag")).await {
            Outcome::Value(flag) if *flag => {
                let x = Declaration::new(Peak::ID).bind("peak", toy::constant(300));
                match cx.child::<i64>(x_step(), x).await {
                    Outcome::Value(peak) => Outcome::of(*peak < 400),
                    Outcome::Absent => Outcome::Absent,
                    Outcome::Failure(failure) => Outcome::Failure(failure),
                }
            }
            Outcome::Value(_) => Outcome::of(true),
            other => other,
        })
    }

    fn content(out: &bool) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `if then else false`: reads the bool at "if"; true answers the bool at
/// "then", false answers false without reading it.
struct Either;

impl Kind for Either {
    type Out = bool;
    const ID: KindId = KindId("inherited_children.either");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<bool> {
        Produced::Deterministic(match cx.read::<bool>(&Ref::binding("if")).await {
            Outcome::Value(holds) if *holds => cx.read::<bool>(&Ref::binding("then")).await,
            Outcome::Value(_) => Outcome::of(false),
            other => other,
        })
    }

    fn content(out: &bool) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Answers whether the i64 at "load" is over 100.
struct Detailed;

impl Kind for Detailed {
    type Out = bool;
    const ID: KindId = KindId("inherited_children.detailed");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<bool> {
        Produced::Deterministic(match cx.read::<i64>(&Ref::binding("load")).await {
            Outcome::Value(load) => Outcome::of(*load > 100),
            Outcome::Absent => Outcome::Absent,
            Outcome::Failure(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &bool) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Answers the i64 at "load" times 7: an expensive analysis, made in a
/// section on a tally of its own after the read.
struct Fea;

impl Kind for Fea {
    type Out = i64;
    const ID: KindId = KindId("inherited_children.fea");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let load = match cx.read::<i64>(&Ref::binding("load")).await {
            Outcome::Value(load) => *load,
            other => return Produced::Deterministic(other),
        };
        let fea = tally::computed::<Self, _>(cx, move || load * 7).await;
        Produced::Deterministic(Outcome::of(fea))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A fea over the input "load".
fn fea() -> Declaration {
    Declaration::new(Fea::ID).bind("load", toy::input("load"))
}

/// `r = if detailed then fea else load / 2`: reads the bool at "detailed";
/// true declares a fea over the input "load" at the step "fea" and answers
/// it; false answers the i64 at "load" halved.
struct Analysis;

impl Kind for Analysis {
    type Out = i64;
    const ID: KindId = KindId("inherited_children.analysis");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(match cx.read::<bool>(&Ref::binding("detailed")).await {
            Outcome::Value(detailed) if *detailed => {
                cx.child::<i64>(Step::named("fea"), fea()).await
            }
            Outcome::Value(_) => match cx.read::<i64>(&Ref::binding("load")).await {
                Outcome::Value(load) => Outcome::of(*load / 2),
                other => other,
            },
            Outcome::Absent => Outcome::Absent,
            Outcome::Failure(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The space of the scope a maker declares.
const MADE_SPACE: Space = Space::Named("inherited_children.made");

/// The step of the scope a maker declares.
fn made_step() -> Step {
    Step::chain(MADE_SPACE, [Link::Site(1)])
}

/// Declares, at `made_step`, a scope whose members are the input
/// "made.members" and whose binding b is the maker's own b, passed along;
/// answers how many members it has.
struct Maker;

impl Kind for Maker {
    type Out = i64;
    const ID: KindId = KindId("inherited_children.maker");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let made = toy::scope("made.members").bind("b", Binding::Passed(Ref::binding("b")));
        Produced::Deterministic(match cx.child::<Members>(made_step(), made).await {
            Outcome::Value(members) => {
                Outcome::of(i64::try_from(members.0.len()).expect("few members"))
            }
            Outcome::Absent => Outcome::Absent,
            Outcome::Failure(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The space of the children a fan declares.
const FAN_SPACE: Space = Space::Named("inherited_children.fan");

/// The step of a fan's `i`th child.
fn fan_step(i: u64) -> Step {
    Step::chain(FAN_SPACE, [Link::Iteration(i)])
}

/// A fan's `i`th child: a cell over the input `x{i}`, divided by the
/// input "hundred".
fn fan_child(i: u64) -> Declaration {
    toy::divided(toy::cell(&[&format!("x{i}")]), toy::input("hundred"))
}

/// Reads the i64 at "pre", then the count at "n"; declares that many
/// children, the `i`th a `fan_child(i)` at `fan_step(i)`, reading them in
/// one read; and answers pre plus their sum.
struct Fan;

impl Kind for Fan {
    type Out = i64;
    const ID: KindId = KindId("inherited_children.fan");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let pre = match cx.read::<i64>(&Ref::binding("pre")).await {
            Outcome::Value(pre) => *pre,
            other => return Produced::Deterministic(other),
        };
        let count = match cx.read::<i64>(&Ref::binding("n")).await {
            Outcome::Value(count) => u64::try_from(*count).unwrap_or(0),
            other => return Produced::Deterministic(other),
        };
        let children: Vec<Wanted> = (0..count)
            .map(|i| Wanted::child(fan_step(i), fan_child(i)))
            .collect();
        let mut total = pre;
        for child in cx.read_all::<i64>(&children).await {
            match child {
                Outcome::Value(value) => total += *value,
                Outcome::Absent => {}
                failure @ Outcome::Failure(_) => return Produced::Deterministic(failure),
            }
        }
        Produced::Deterministic(Outcome::of(total))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the bool at "on", then the declaration at "child"; absent or a
/// failure there is its answer. While on is true its run declares the
/// child at the step "a" and reads it, a failure of the child being its
/// answer. Either way its value declares the child as its member a, so its
/// content is the same whether on or off.
struct SwitchingDeclarer;

impl Kind for SwitchingDeclarer {
    type Out = Members;
    const ID: KindId = KindId("inherited_children.switching_declarer");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        let on = match cx.read::<bool>(&Ref::binding("on")).await {
            Outcome::Value(on) => *on,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let child = match cx.read::<Declaration>(&Ref::binding("child")).await {
            Outcome::Value(child) => (*child).clone(),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        if on
            && let Outcome::Failure(failure) =
                cx.child::<i64>(Step::named("a"), child.clone()).await
        {
            return Produced::Deterministic(Outcome::Failure(failure));
        }
        Produced::Deterministic(Outcome::of(toy::members([("a", child)])))
    }

    fn content(out: &Members) -> Option<Hash128> {
        Scope::content(out)
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        Scope::declares(out, step)
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        Scope::steps(out)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A builder with the toy cells, scopes and calls and every kind of this
/// module, and no tally: a core built from it alone cannot run fea, whose
/// section runs on fea's tally. Build a core through `core_with_fea`; this
/// is for the toy helpers that take a builder, on designs with no fea.
fn untallied_builder() -> Builder {
    toy::with_calls()
        .kind::<Peak>()
        .and_then(|builder| builder.kind::<PeakCheck>())
        .and_then(|builder| builder.kind::<Either>())
        .and_then(|builder| builder.kind::<Detailed>())
        .and_then(|builder| builder.kind::<Fea>())
        .and_then(|builder| builder.kind::<Analysis>())
        .and_then(|builder| builder.kind::<Maker>())
        .and_then(|builder| builder.kind::<Fan>())
        .and_then(|builder| builder.kind::<SwitchingDeclarer>())
        .expect("this module's kind ids are its own")
}

/// A core with every kind of this module and fea's tally, and what reads
/// the tally: the one constructor of this module's cores.
fn core_with_fea() -> (Core, Tallied) {
    let mut core = untallied_builder().build();
    let fea = tally::add::<Fea>(&mut core);
    (core, fea)
}

/// The i64 answers a fresh core of this module gives at `paths` on a
/// snapshot of `inputs`, its request run to rest.
fn fresh_with_fea(inputs: Vec<(InputKey, Input)>, paths: &[Path]) -> Vec<i64> {
    let (fresh, _fea) = core_with_fea();
    tally::fresh_i64(fresh, inputs, paths)
}

fn value<T: Send + Sync + 'static>(value: T) -> Answer<T> {
    Answer::Final(Outcome::of(value))
}

fn absent<T>() -> Answer<T> {
    Answer::Final(Outcome::Absent)
}

/// A peak check over the input "flag".
fn peak_check() -> Declaration {
    Declaration::new(PeakCheck::ID).bind("flag", toy::input("flag"))
}

/// The path of ok's child X.
fn x() -> Path {
    toy::member("ok").child(x_step())
}

/// Root scope "root" whose member ok is a peak check over the input flag,
/// set to `flag`.
fn ok_design(flag: bool) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("flag", flag)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([("ok", peak_check())]),
    ));
    inputs
}

/// What a request for ok and X was told.
#[derive(Debug, PartialEq)]
struct OkAndX {
    ok: Answer<bool>,
    x: Answer<i64>,
}

/// A request for ok and X on `snapshot`, run to idle and left live for
/// the caller to end, with what it was told.
fn ok_and_x(core: &mut Core, snapshot: &Snapshot) -> (Request, OkAndX) {
    let (ok, x) = (toy::member("ok"), x());
    let (request, events) = toy::evaluate_to_idle(core, snapshot, &[&ok, &x]);
    let told = OkAndX {
        ok: toy::answer_at(&events, &request, &ok).downcast(),
        x: toy::answer_at(&events, &request, &x).downcast(),
    };
    (request, told)
}

/// What a fresh core tells a request for ok and X on a snapshot of
/// `inputs`.
fn fresh_ok_and_x(inputs: Vec<(InputKey, Input)>) -> OkAndX {
    let (mut fresh, _fea) = core_with_fea();
    let snapshot = fresh.snapshot(inputs);
    ok_and_x(&mut fresh, &snapshot).1
}

/// The catalogue entry: S1 (flag true) declares X; S2 flips flag, so ok's
/// run declares no X and answers true, as before. X is absent in S2.
#[test]
fn child_a_rerun_body_stops_declaring_becomes_absent() {
    let (mut core, _fea) = core_with_fea();
    let s1 = core.snapshot(ok_design(true));
    let (first, told) = ok_and_x(&mut core, &s1);
    let declared = OkAndX {
        ok: value(true),
        x: value(300),
    };
    assert_eq!(told, declared, "S1's ok declares X");

    let s2 = edited(&s1, [toy::named("flag", false)]);
    let (second, told) = ok_and_x(&mut core, &s2);
    let undeclared = OkAndX {
        ok: value(true),
        x: absent(),
    };
    assert_eq!(told, undeclared, "S2's ok declares no X");
    assert_eq!(told, fresh_ok_and_x(ok_design(false)));
    core.end(first);
    core.end(second);
}

/// The catalogue entry: as `child_a_rerun_body_stops_declaring_becomes_absent`,
/// but S0 (flag false) put ok's answer without X in the store, so S2 finds
/// ok there rather than running its body. X is still absent in S2.
#[test]
fn child_of_a_parent_answered_from_the_store_is_absent_when_not_declared() {
    let (mut core, _fea) = core_with_fea();
    let ok = toy::member("ok");
    let s0 = core.snapshot(ok_design(false));
    let (zeroth, _) = toy::evaluate_to_idle(&mut core, &s0, &[&ok]);
    let s1 = edited(&s0, [toy::named("flag", true)]);
    let (first, told) = ok_and_x(&mut core, &s1);
    assert_eq!(told.x, value(300), "S1's ok declares X");
    core.end(zeroth);

    let runs = core.counters().body_runs(PeakCheck::ID);
    let s2 = edited(&s1, [toy::named("flag", false)]);
    let (second, told) = ok_and_x(&mut core, &s2);
    assert_eq!(
        core.counters().body_runs(PeakCheck::ID),
        runs,
        "S2 finds ok in the store"
    );
    let undeclared = OkAndX {
        ok: value(true),
        x: absent(),
    };
    assert_eq!(told, undeclared, "the stored ok declares no X");
    assert_eq!(told, fresh_ok_and_x(ok_design(false)));
    core.end(first);
    core.end(second);
}

/// The catalogue entry: S1 (flag false) answers X absent; S2 flips flag,
/// so ok's run declares X and answers true, as before. X is found in S2.
#[test]
fn child_appearing_at_a_path_already_answered_absent_is_found() {
    let (mut core, _fea) = core_with_fea();
    let s1 = core.snapshot(ok_design(false));
    let (first, told) = ok_and_x(&mut core, &s1);
    let undeclared = OkAndX {
        ok: value(true),
        x: absent(),
    };
    assert_eq!(told, undeclared, "S1's ok declares no X");

    let s2 = edited(&s1, [toy::named("flag", true)]);
    let (second, told) = ok_and_x(&mut core, &s2);
    let declared = OkAndX {
        ok: value(true),
        x: value(300),
    };
    assert_eq!(told, declared, "X is the peak, and ok is unchanged");
    assert_eq!(told, fresh_ok_and_x(ok_design(true)));
    core.end(first);
    core.end(second);
}

/// Root scope "root" with detailed, over the input load set to `load`,
/// and r, an analysis reading detailed.
fn analysis_design(load: i64) -> Vec<(InputKey, Input)> {
    let detailed = Declaration::new(Detailed::ID).bind("load", toy::input("load"));
    let r = Declaration::new(Analysis::ID)
        .bind("detailed", toy::sibling(&["detailed"]))
        .bind("load", toy::input("load"));
    let mut inputs = vec![toy::named("load", load)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([("detailed", detailed), ("r", r)]),
    ));
    inputs
}

/// The catalogue entry (PRD 13.1 point 1 for a declared child): S1 (load
/// 150) runs r's fea child; S2 (load 50) flips detailed and changes what
/// fea read. r is re-checked before fea and leaves fea's branch, so no
/// section of fea starts for S2, and fea's path, passed over, is absent in
/// S2.
#[test]
fn branch_left_by_an_edit_is_not_evaluated_before_its_reader_is_rechecked() {
    let (mut core, fea_tally) = core_with_fea();
    let r = toy::member("r");
    let s1 = core.snapshot(analysis_design(150));
    let (first, answer) = rested_i64(&mut core, &s1, &r);
    assert_eq!(answer, value(1050), "r is its fea child");
    tally::assert_one_section_ran(&core, &fea_tally, "S1 runs r's fea child");
    let sections = core.counters().sections();
    let fea_sections = fea_tally.sections();

    let s2 = edited(&s1, [toy::named("load", 50_i64)]);
    let (second, answer) = rested_i64(&mut core, &s2, &r);
    assert_eq!(answer, value(25), "r is load / 2");
    assert_eq!(
        core.counters().sections(),
        sections,
        "no section of fea starts for S2"
    );
    assert_eq!(
        fea_tally.sections(),
        fea_sections,
        "no section of fea starts for S2"
    );
    let fresh = fresh_with_fea(analysis_design(50), std::slice::from_ref(&r));
    assert_eq!(fresh, [25], "a fresh core's answer");

    let fea = r.child(Step::named("fea"));
    let (later, answer) = rested_i64(&mut core, &s2, &fea);
    assert_eq!(answer, absent(), "S2's r declares no fea");
    assert_eq!(core.counters().sections(), sections);
    assert_eq!(fea_tally.sections(), fea_sections);
    core.end(first);
    core.end(second);
    core.end(later);
}

/// A child kept without its declarer: S1 (flag true) demands X alone, and
/// S2 flips flag. X is absent in S2, as a fresh core answers.
#[test]
fn a_child_demanded_without_its_declarer_answers_as_the_declarer_now_declares() {
    let (mut core, _fea) = core_with_fea();
    let x = x();
    let s1 = core.snapshot(ok_design(true));
    let (first, answer) = live_i64(&mut core, &s1, &x);
    assert_eq!(answer, value(300), "S1's ok declares X");

    let s2 = edited(&s1, [toy::named("flag", false)]);
    let (second, answer) = live_i64(&mut core, &s2, &x);
    assert_eq!(answer, absent(), "S2's ok declares no X");
    assert_eq!(answer, fresh_ok_and_x(ok_design(false)).x);
    core.end(first);
    core.end(second);
}

/// Root scope "root" with ok over the input flag, set to `flag`; either =
/// if flag then ok else false; and w, a cell over ok's child X.
fn ok_read_by_a_branch(flag: bool) -> Vec<(InputKey, Input)> {
    let either = Declaration::new(Either::ID)
        .bind("if", toy::input("flag"))
        .bind("then", toy::sibling(&["ok"]));
    let w = toy::cell_over([Binding::Declarer(vec![Step::named("ok"), x_step()])]);
    let mut inputs = vec![toy::named("flag", flag)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([("ok", peak_check()), ("either", either), ("w", w)]),
    ));
    inputs
}

/// What a request for either, w and X was told.
#[derive(Debug, PartialEq)]
struct BranchAndChild {
    either: Answer<bool>,
    w: Answer<i64>,
    x: Answer<i64>,
}

/// A request for either, w and X on `snapshot`, run to idle and left live
/// for the caller to end, with what it was told.
fn branch_and_child(core: &mut Core, snapshot: &Snapshot) -> (Request, BranchAndChild) {
    let (either, w, x) = (toy::member("either"), toy::member("w"), x());
    let (request, events) = toy::evaluate_to_idle(core, snapshot, &[&either, &w, &x]);
    let told = BranchAndChild {
        either: toy::answer_at(&events, &request, &either).downcast(),
        w: toy::answer_at(&events, &request, &w).downcast(),
        x: toy::answer_at(&events, &request, &x).downcast(),
    };
    (request, told)
}

/// A child whose declarer no reader needs any more: either leaves the
/// branch that read ok on the edit that flips flag, while w, kept, reads
/// ok's child X. X and w answer as a fresh core does.
#[test]
fn a_child_whose_declarer_its_reader_left_answers_as_a_fresh_core_does() {
    let (mut core, _fea) = core_with_fea();
    let (either, w) = (toy::member("either"), toy::member("w"));
    let s1 = core.snapshot(ok_read_by_a_branch(true));
    let (first, events) = toy::evaluate_to_idle(&mut core, &s1, &[&either, &w]);
    assert_eq!(
        toy::value_of::<i64>(toy::answer_at(&events, &first, &w)),
        300
    );

    let s2 = edited(&s1, [toy::named("flag", false)]);
    let (second, told) = branch_and_child(&mut core, &s2);
    let left = BranchAndChild {
        either: value(false),
        w: value(0),
        x: absent(),
    };
    assert_eq!(told, left, "S2's ok declares no X");
    let (mut fresh, _fea) = core_with_fea();
    let snapshot = fresh.snapshot(ok_read_by_a_branch(false));
    assert_eq!(told, branch_and_child(&mut fresh, &snapshot).1);
    core.end(first);
    core.end(second);
}

/// R's members: p1 = 5, p2 = 7, and maker, whose binding b is `b`.
fn maker_members(b: Binding) -> Members {
    toy::members([
        ("p1", toy::cell(&["five"])),
        ("p2", toy::cell(&["seven"])),
        ("maker", Declaration::new(Maker::ID).bind("b", b)),
    ])
}

/// Root scope R with `maker_members(b)`; the scope maker's run declares
/// has the member m, a cell over the scope's binding b, which the scope
/// passes along from maker's own.
fn passed_through_a_made_scope(b: Binding) -> Vec<(InputKey, Input)> {
    let m = toy::cell_over([Binding::Passed(Ref::binding("b"))]);
    let mut inputs = vec![
        toy::named("five", 5_i64),
        toy::named("seven", 7_i64),
        toy::named("made.members", toy::members([("m", m)])),
    ];
    inputs.extend(toy::root_scope("R", maker_members(b)));
    inputs
}

/// A member of a scope a run declared, whose binding the scope passes
/// along from a binding of its declarer: re-pointing the declarer's
/// binding re-points the member, although the scope's own declaration and
/// the declarer's content are unchanged.
#[test]
fn repointing_a_binding_passed_through_a_declared_child_reaches_its_member() {
    let (mut core, _fea) = core_with_fea();
    let m = toy::below("R", &["maker"])
        .child(made_step())
        .child(Step::named("m"));
    let s1 = core.snapshot(passed_through_a_made_scope(toy::sibling(&["p1"])));
    let (first, answer) = live_i64(&mut core, &s1, &m);
    assert_eq!(answer, value(5), "m reads R/p1");

    let [members, _] = toy::root_scope("R", maker_members(toy::sibling(&["p2"])));
    let s2 = edited(&s1, [members]);
    let (second, answer) = live_i64(&mut core, &s2, &m);
    assert_eq!(answer, value(7), "m reads R/p2 now");
    let fresh = fresh_with_fea(
        passed_through_a_made_scope(toy::sibling(&["p2"])),
        std::slice::from_ref(&m),
    );
    assert_eq!(fresh, [7], "a fresh core's answer");
    core.end(first);
    core.end(second);
}

/// Maker kept and inherited, with m: maker's binding b names an input,
/// which m reads through its passed binding. Re-pointing b answers maker
/// again with the same content and record of children and another
/// declaration, which m reads only through that binding, a back read that
/// keeps nothing, and nothing else m reads changes: the walk must make m
/// dirty for the declaration.
#[test]
fn a_kept_declarer_s_changed_declaration_reaches_the_member_its_child_passes_it_to() {
    let (mut core, _fea) = core_with_fea();
    let maker = toy::below("R", &["maker"]);
    let m = maker.child(made_step()).child(Step::named("m"));
    let demand = [maker.clone(), m.clone()];
    let s1 = core.snapshot(passed_through_a_made_scope(toy::input("five")));
    let (first, events) = toy::evaluate_to_idle(&mut core, &s1, &[&maker, &m]);
    assert_eq!(told_i64(&events, &first, &demand), [1, 5], "m reads five");

    let [members, _] = toy::root_scope("R", maker_members(toy::input("seven")));
    let s2 = edited(&s1, [members]);
    let (second, events) = toy::evaluate_to_idle(&mut core, &s2, &[&maker, &m]);
    let told = told_i64(&events, &second, &demand);
    assert_eq!(told, [1, 7], "m reads seven now");
    let s2_inputs = passed_through_a_made_scope(toy::input("seven"));
    let fresh = fresh_with_fea(s2_inputs, &demand);
    assert_eq!(told, fresh, "a fresh core's answers");
    core.end(first);
    core.end(second);
}

/// R's members: call, a toy call whose one child, at call step [1], is a
/// fea over the input load, set to `load`; and other, a cell over the
/// input one.
fn a_call_beside_a_cell(load: i64) -> Vec<(InputKey, Input)> {
    let calls = Calls(vec![toy::site(&[1], false, 0, fea())]);
    let mut inputs = vec![
        toy::named("load", load),
        toy::named("one", 1_i64),
        toy::named("calls", calls),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("call", toy::call([], toy::input("calls"))),
            ("other", toy::cell(&["one"])),
        ]),
    ));
    inputs
}

/// Once the only request that wanted a call and its child is ended,
/// nothing kept reads either: the two do not keep each other. An edit of
/// what the child read then starts no section of its kind, while a
/// request on another path stays live.
#[test]
fn a_call_and_its_child_are_not_kept_by_one_another() {
    let (mut core, fea_tally) = core_with_fea();
    let call = toy::below("R", &["call"]);
    let child = call.child(toy::call_step(&[1], None));
    let other = toy::below("R", &["other"]);
    let s1 = core.snapshot(a_call_beside_a_cell(10));
    let (wanting, events) = toy::evaluate_to_rest(&mut core, &s1, &[&call, &child]);
    assert_eq!(
        toy::value_of::<i64>(toy::answer_at(&events, &wanting, &call)),
        70
    );
    tally::assert_one_section_ran(&core, &fea_tally, "S1 runs the call's fea child");
    let (staying, _) = toy::evaluate_to_rest(&mut core, &s1, &[&other]);
    core.end(wanting);

    let sections = core.counters().sections();
    let fea_sections = fea_tally.sections();
    let s2 = edited(&s1, [toy::named("load", 20_i64)]);
    let (request, events) = toy::evaluate_to_rest(&mut core, &s2, &[&other]);
    assert_eq!(
        core.counters().sections(),
        sections,
        "nothing wants the child in S2: no section of fea starts"
    );
    assert_eq!(
        fea_tally.sections(),
        fea_sections,
        "nothing wants the child in S2: no section of fea starts"
    );
    let others = std::slice::from_ref(&other);
    assert_eq!(
        told_i64(&events, &request, others),
        fresh_with_fea(a_call_beside_a_cell(20), others)
    );
    core.end(staying);
    core.end(request);
}

/// The kinds whose body runs `a_call_beside_a_cell`'s work counts.
const CALL_BESIDE_A_CELL: [KindId; 3] = [Call::ID, Fea::ID, Cell::ID];

/// What a request for R/call and its child on S2 cost and was told, on a
/// core whose store holds what S0 filed for the two. S0, S1 and S2 are
/// snapshots of `inputs` with the input "unrelated", which nothing reads,
/// set to 0, 1 and 2: S0 and S1 are made apart, so they share no index,
/// and S2 is an edit of S1. S1 has a request on R/other live throughout;
/// with `wanted`, a request for the call and its child on S1 was made, ran
/// no body, and was ended.
fn call_and_child_after_an_unrelated_edit(
    mut inputs: Vec<(InputKey, Input)>,
    wanted: bool,
) -> (Work, [Answer<Erased>; 2]) {
    let (mut core, _fea) = core_with_fea();
    let call = toy::below("R", &["call"]);
    let child = call.child(toy::call_step(&[1], None));
    let other = toy::below("R", &["other"]);
    inputs.push(toy::named("unrelated", 1_i64));
    let s0 = core.snapshot(with_changed(&inputs, &[toy::named("unrelated", 0_i64)]));
    let (filing, _) = toy::evaluate_to_rest(&mut core, &s0, &[&call, &child]);
    core.end(filing);

    let s1 = core.snapshot(inputs);
    let (staying, _) = toy::evaluate_to_rest(&mut core, &s1, &[&other]);
    if wanted {
        let before = Work::of(&core, &CALL_BESIDE_A_CELL);
        let (wanting, _) = toy::evaluate_to_rest(&mut core, &s1, &[&call, &child]);
        let work = Work::of(&core, &CALL_BESIDE_A_CELL).since(&before);
        assert_eq!(work.runs(), 0, "S1 finds what S0 filed: {work:?}");
        core.end(wanting);
    }

    let s2 = edited(&s1, [toy::named("unrelated", 2_i64)]);
    let before = Work::of(&core, &CALL_BESIDE_A_CELL);
    let (request, events) = toy::evaluate_to_rest(&mut core, &s2, &[&call, &child]);
    let work = Work::of(&core, &CALL_BESIDE_A_CELL).since(&before);
    let told = [&call, &child].map(|path| toy::answer_at(&events, &request, path));
    core.end(request);
    core.end(staying);
    (work, told)
}

/// A call and the child its run declared, both found in the store, do
/// not keep each other either: the child reads its own declaration back
/// from the call. Once the request that wanted them is ended, S2 inherits
/// neither and looks both up again, as it does where S1 never wanted them.
#[test]
fn a_call_and_its_child_found_in_the_store_are_not_kept_by_one_another() {
    let (work, told) = call_and_child_after_an_unrelated_edit(a_call_beside_a_cell(10), true);
    let (unwanted, unwanted_told) =
        call_and_child_after_an_unrelated_edit(a_call_beside_a_cell(10), false);
    let told = told.map(toy::value_of::<i64>);
    assert_eq!(told, [70, 70], "the child is load * 7, the call its child");
    assert_eq!(told, unwanted_told.map(toy::value_of::<i64>));
    assert_eq!(work, unwanted, "S2's work against S1 never wanting them");
}

/// A call's child past the depth setting answers that failure with no
/// lookup, reading only its own declaration back from the call; the call
/// is blocked by it. Once the request that wanted them is ended, S2
/// inherits neither, as where S1 never wanted them.
#[test]
fn a_call_and_its_child_past_the_depth_setting_are_not_kept_by_one_another() {
    let mut inputs = a_call_beside_a_cell(10);
    inputs.push(toy::limit(Limit::Depth, 1));
    let (work, told) = call_and_child_after_an_unrelated_edit(inputs.clone(), true);
    let (unwanted, unwanted_told) = call_and_child_after_an_unrelated_edit(inputs, false);
    let failed = told.map(toy::failed);
    let step = toy::call_step(&[1], None);
    assert_eq!(
        failed,
        [toy::blocked_by_child(step), Failure::TooDeep { limit: 1 }]
    );
    assert_eq!(failed, unwanted_told.map(toy::failed));
    assert_eq!(work, unwanted, "S2's work against S1 never wanting them");
}

/// R's members: call, a toy call over the input a whose one child, at call
/// step [1], is a cell; and maker, whose run declares a scope with the
/// member leaf, a cell over a.
fn calls_and_a_maker() -> Vec<(InputKey, Input)> {
    let calls = Calls(vec![toy::site(&[1], false, 0, Declaration::new(Cell::ID))]);
    let mut inputs = vec![
        toy::named("a", 1_i64),
        toy::named("calls", calls),
        toy::named("made.members", toy::members([("leaf", toy::cell(&["a"]))])),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("call", toy::call([toy::input("a")], toy::input("calls"))),
            ("maker", Declaration::new(Maker::ID)),
        ]),
    ));
    inputs
}

/// The kinds whose body runs this module's work counts: every kind
/// `calls_and_a_maker` and `fan_inputs` declare.
const COUNTED: [KindId; 5] = [Cell::ID, Scope::ID, Call::ID, Maker::ID, Fan::ID];

/// `toy::after_an_unrelated_edit` on `calls_and_a_maker`, with the i64s
/// told.
fn calls_and_a_maker_after_an_unrelated_edit(demand: &[Path], keep: bool) -> (Work, Vec<i64>) {
    let builder = untallied_builder();
    let (work, told) =
        after_an_unrelated_edit(builder, calls_and_a_maker(), &COUNTED, demand, keep);
    (work, told.into_iter().map(toy::value_of::<i64>).collect())
}

/// Contract 7.1 and 4.4: a kept call and the child its run declared are
/// inherited, and confirmed with no work where nothing they read changed.
/// A path under a scope a run declared, demanded alone, is inherited too:
/// it costs S2 fewer resolutions than a snapshot that inherited nothing,
/// though the run that declared the scope, which nothing kept reads, is
/// answered again to declare it.
#[test]
fn a_kept_call_and_its_child_are_inherited_and_confirmed_without_work() {
    let call = toy::below("R", &["call"]);
    let child = call.child(toy::call_step(&[1], None));
    let (work, told) = calls_and_a_maker_after_an_unrelated_edit(&[call, child], true);
    assert_eq!(told, [2, 1], "call is a + its child, given a");
    assert_eq!(
        (work.resolved, work.runs(), work.lookups),
        (0, 0, 0),
        "S2 confirms both with no work: {work:?}"
    );

    let leaf = toy::below("R", &["maker"])
        .child(made_step())
        .child(Step::named("leaf"));
    let leaves = std::slice::from_ref(&leaf);
    let (inheriting, told) = calls_and_a_maker_after_an_unrelated_edit(leaves, true);
    assert_eq!(told, [1], "leaf is a");
    let (inheriting_nothing, _) = calls_and_a_maker_after_an_unrelated_edit(leaves, false);
    assert!(
        inheriting.resolved < inheriting_nothing.resolved,
        "leaf is inherited: {inheriting:?} against {inheriting_nothing:?}"
    );
}

/// The sizes of fan the growth test is asserted at.
const FAN_SIZES: [usize; 2] = [100, 1000];

/// Root scope R whose member fan is a fan over the inputs pre = 0 and n =
/// `count`, with hundred = 100 and each x_i = 100 i + 30, so that child i
/// answers i.
fn fan_inputs(count: usize) -> Vec<(InputKey, Input)> {
    let fan = Declaration::new(Fan::ID)
        .bind("pre", toy::input("pre"))
        .bind("n", toy::input("n"));
    let size = i64::try_from(count).expect("sizes are small");
    let mut inputs = vec![
        toy::named("pre", 0_i64),
        toy::named("n", size),
        toy::named("hundred", 100_i64),
    ];
    inputs.extend((0..size).map(|i| toy::named(&format!("x{i}"), 100 * i + 30)));
    inputs.extend(toy::root_scope("R", toy::members([("fan", fan)])));
    inputs
}

/// The work for S2 when a fan of `count` children, kept, is edited by
/// `changed`, with the fan demanded and, beside it, its children
/// `children`; its answers in S2 are a fresh core's.
fn work_after_a_fan_edit(count: usize, children: &[u64], changed: &[(InputKey, Input)]) -> Work {
    let (mut core, _fea) = core_with_fea();
    let fan = toy::below("R", &["fan"]);
    let mut demand = vec![fan.clone()];
    demand.extend(children.iter().map(|i| fan.child(fan_step(*i))));
    let demanded: Vec<&Path> = demand.iter().collect();
    let inputs = fan_inputs(count);
    let s1 = core.snapshot(inputs.clone());
    let (first, _) = toy::evaluate_to_idle(&mut core, &s1, &demanded);
    let before = Work::of(&core, &COUNTED);
    let s2 = edited(&s1, changed.iter().cloned());
    let (second, events) = toy::evaluate_to_idle(&mut core, &s2, &demanded);
    let work = Work::of(&core, &COUNTED).since(&before);
    let fresh = fresh_with_fea(with_changed(&inputs, changed), &demand);
    assert_eq!(told_i64(&events, &second, &demand), fresh, "N = {count}");
    core.end(first);
    core.end(second);
    work
}

/// Contract 11 (G1) for a node whose run declared N children: an edit
/// inside one child, or to what the declarer read before its children,
/// costs work that does not grow with N. A child that answers alike costs
/// no lookup, touch or run that grows with N; a child that answers
/// otherwise, and a declarer run again, cost no store lookup that grows
/// with N, each unchanged child being confirmed by a re-check rather than
/// looked up afresh (the declarer, run again, reads all N, so its touches
/// may grow).
#[test]
fn an_edit_inside_a_call_with_n_children_costs_work_independent_of_n() {
    type Part = (&'static str, fn(&Work) -> u64);
    let lookups: Part = ("store lookups", |work| work.lookups);
    let touched: Part = ("entries touched", |work| work.touched);
    let runs: Part = ("body runs", Work::runs);
    let edits: [(&str, (InputKey, Input), Vec<Part>); 3] = [
        (
            "a child answering alike",
            toy::named("x0", 31_i64),
            vec![lookups, touched, runs],
        ),
        (
            "a child answering otherwise",
            toy::named("x0", -1000_i64),
            vec![lookups],
        ),
        (
            "what the declarer read before its children",
            toy::named("pre", 7_i64),
            vec![lookups],
        ),
    ];
    for (what, change, parts) in edits {
        let changed = [change];
        let works = FAN_SIZES.map(|count| work_after_a_fan_edit(count, &[], &changed));
        for (part, of) in parts {
            let at_each = works.each_ref().map(of);
            assert!(
                at_each.iter().all(|at| *at == at_each[0]),
                "{what}: {part} grow with N: {at_each:?} at N = {FAN_SIZES:?}"
            );
        }
    }
}

/// Contract 7.1 (O2): a fan of two children kept with its first child,
/// both demanded, and an edit inside that child that leaves its answer
/// alike. The walk re-checks the child for its demand, and the child
/// awaits its declarer for its own declaration; the declarer's re-check,
/// reaching its read of the child with every read before it as it was,
/// declares the child again as recorded. So the edit costs the
/// resolutions, body runs and store lookups it costs with the fan alone
/// demanded, where the walk re-checks the child on the fan's behalf: the
/// child alone is resolved, looked up and run, and the fan is confirmed
/// without being looked up. Only the fan's own re-check touches more.
#[test]
fn a_declarer_re_checked_for_its_demanded_child_declares_that_child_again() {
    let changed = [toy::named("x0", 31_i64)];
    let fan_alone = work_after_a_fan_edit(2, &[], &changed);
    let with_child = work_after_a_fan_edit(2, &[0], &changed);
    let costs = |work: &Work| (work.resolved, work.runs(), work.lookups);
    assert_eq!(
        costs(&with_child),
        costs(&fan_alone),
        "resolutions, body runs and store lookups: {with_child:?} against {fan_alone:?}"
    );
}

/// R's members: top, a toy call over the input when, whose one child, at
/// call step [1], is a toy call whose one child, at call step [1], is a
/// cell over the input c = 5; and w, a cell over that grandchild.
fn a_grandchild_read_beside_its_declarers(when: bool) -> Vec<(InputKey, Input)> {
    let site = |callee: Declaration| toy::CallSite {
        sites: vec![1],
        each: false,
        offset: 0,
        argument: String::from("given"),
        callee,
        beside: false,
    };
    let inner = Calls(vec![site(toy::cell(&["c"]))]);
    let middle = toy::call([], toy::input("inner"));
    let outer = Calls(vec![site(middle)]);
    let top = toy::call([], toy::input("outer")).bind("when", toy::input("when"));
    let step = toy::call_step(&[1], None);
    let w = toy::cell_over([Binding::Declarer(vec![
        Step::named("top"),
        step.clone(),
        step,
    ])]);
    let mut inputs = vec![
        toy::named("when", when),
        toy::named("c", 5_i64),
        toy::named("inner", inner),
        toy::named("outer", outer),
    ];
    inputs.extend(toy::root_scope("R", toy::members([("top", top), ("w", w)])));
    inputs
}

/// A child whose declarer's run stops declaring it leaves the index once
/// that declarer's new answer is filed, as nothing else keeps it, before
/// the walk can make it dirty. Its own child, kept by w, back-reads it, so
/// the walk must re-check that grandchild: absent now, as a fresh core
/// answers, and so is w's term.
#[test]
fn a_kept_grandchild_under_a_child_no_longer_declared_is_absent() {
    let (mut core, _fea) = core_with_fea();
    let top = toy::below("R", &["top"]);
    let w = toy::below("R", &["w"]);
    let demand = [top.clone(), w.clone()];
    let s1 = core.snapshot(a_grandchild_read_beside_its_declarers(true));
    let (first, events) = toy::evaluate_to_idle(&mut core, &s1, &[&top, &w]);
    assert_eq!(
        told_i64(&events, &first, &demand),
        [5, 5],
        "top and w are c"
    );
    let s2 = edited(&s1, [toy::named("when", false)]);
    let (second, events) = toy::evaluate_to_idle(&mut core, &s2, &[&top, &w]);
    let told = told_i64(&events, &second, &demand);
    assert_eq!(told, [0, 0], "top declares nothing, and w's term is absent");
    let fresh = fresh_with_fea(a_grandchild_read_beside_its_declarers(false), &demand);
    assert_eq!(told, fresh, "a fresh core's answers");
    core.end(first);
    core.end(second);
}

/// The input child: a cell over the constant `w`.
fn child_over(w: i64) -> (InputKey, Input) {
    toy::named("child", toy::cell_over([toy::constant(w)]))
}

/// Roots K, a switching declarer over the input on, set to `on`, and the
/// input `child_over(w)`; and other, a cell over the input one.
fn switching_design(on: bool, w: i64) -> Vec<(InputKey, Input)> {
    let k = Declaration::new(SwitchingDeclarer::ID)
        .bind("on", toy::input("on"))
        .bind("child", toy::input("child"));
    vec![
        toy::named("on", on),
        child_over(w),
        toy::named("one", 1_i64),
        toy::root("K", k),
        toy::root("other", toy::cell(&["one"])),
    ]
}

/// K's member a, the step K's run declares while on.
fn switching_child() -> Path {
    toy::at("K").child(Step::named("a"))
}

/// K/a, declared by K's run in S1 (on), is declared by K's value alone in
/// S2 (off), where K's content is unchanged. Each ask wants K and K/a, its
/// request live until the next is at rest. An edit of the child in S3
/// reaches K/a through K's value, as a fresh core answers.
#[test]
fn a_child_its_declarer_s_run_stops_declaring_follows_the_declarer_s_value_on_a_later_edit() {
    let (mut core, _fea) = core_with_fea();
    let (k, a) = (toy::at("K"), switching_child());
    let only_a = std::slice::from_ref(&a);
    let s1 = core.snapshot(switching_design(true, 1));
    let (first, events) = toy::evaluate_to_idle(&mut core, &s1, &[&k, &a]);
    assert_eq!(told_i64(&events, &first, only_a), [1], "S1's K runs a");

    let s2 = edited(&s1, [toy::named("on", false)]);
    let (second, events) = toy::evaluate_to_idle(&mut core, &s2, &[&k, &a]);
    core.end(first);
    let told = told_i64(&events, &second, only_a);
    assert_eq!(told, [1], "S2's K declares a by its value");
    assert_eq!(told, fresh_with_fea(switching_design(false, 1), only_a));

    let s3 = edited(&s2, [child_over(2)]);
    let (third, events) = toy::evaluate_to_idle(&mut core, &s3, &[&k, &a]);
    core.end(second);
    let fresh = fresh_with_fea(switching_design(false, 2), only_a);
    assert_eq!(fresh, [2], "a fresh core's answer");
    assert_eq!(
        told_i64(&events, &third, only_a),
        fresh,
        "a is the new child"
    );
    core.end(third);
}

/// K/a, declared by K's value alone in S1 (off), is declared by K's run in
/// S2 (on). Once the requests that wanted K and K/a are ended, nothing
/// kept reads either: the two do not keep each other. An edit of the child
/// in S3 then costs K no body run, while a request on other stays live.
#[test]
fn a_child_its_declarer_s_run_starts_declaring_does_not_keep_its_declarer() {
    let (mut core, _fea) = core_with_fea();
    let (k, a, other) = (toy::at("K"), switching_child(), toy::at("other"));
    let only_a = std::slice::from_ref(&a);
    let s1 = core.snapshot(switching_design(false, 1));
    let (first, _) = toy::evaluate_to_idle(&mut core, &s1, &[&k, &a]);

    let s2 = edited(&s1, [toy::named("on", true)]);
    let (second, events) = toy::evaluate_to_idle(&mut core, &s2, &[&k, &a]);
    let told = told_i64(&events, &second, only_a);
    assert_eq!(told, [1], "S2's K runs a");
    assert_eq!(told, fresh_with_fea(switching_design(true, 1), only_a));
    core.end(first);
    let (staying, _) = toy::evaluate_to_idle(&mut core, &s2, &[&other]);
    core.end(second);

    let runs = core.counters().body_runs(SwitchingDeclarer::ID);
    let s3 = edited(&s2, [child_over(2)]);
    let (request, events) = toy::evaluate_to_idle(&mut core, &s3, &[&other]);
    assert_eq!(
        core.counters().body_runs(SwitchingDeclarer::ID),
        runs,
        "nothing wants K in S3"
    );
    let others = std::slice::from_ref(&other);
    assert_eq!(
        told_i64(&events, &request, others),
        fresh_with_fea(switching_design(true, 2), others)
    );
    core.end(staying);
    core.end(request);
}

/// Root scope R, its call read by k where the input f holds. The call adds
/// x, which divides the volume of box, a shape of side 2, by 100; the i64 of
/// its first child, a cell over what x answered; then, in one request, the
/// input load, 10, and its second child, such a cell too; then its third
/// child, a fea over load. k is the call, or 7 where f does not hold; m is a
/// cell over x, and n over k.
fn a_call_after_a_box() -> Vec<(InputKey, Input)> {
    let calls = Calls(vec![
        toy::site(&[1], false, 0, Declaration::new(Cell::ID)),
        toy::site(&[2], false, 0, Declaration::new(Cell::ID)).reading_beside(),
        toy::site(&[3], false, 0, fea()),
    ]);
    let over = |name: &str| toy::cell_over([toy::sibling(&[name])]);
    let call = toy::call([toy::sibling(&["x"])], toy::input("calls"))
        .bind(toy::BESIDE, toy::input("load"));
    let k = toy::choose(
        toy::input("f"),
        toy::sibling(&["call"]),
        toy::input("seven"),
    );
    let members = toy::members([
        ("box", toy::shape("side")),
        ("volume", toy::measure(toy::sibling(&["box"]))),
        ("x", toy::divided(over("volume"), toy::input("hundred"))),
        ("call", call),
        ("k", k),
        ("m", over("x")),
        ("n", over("k")),
    ]);
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("hundred", 100_i64),
        toy::named("load", 10_i64),
        toy::named("f", true),
        toy::named("seven", 7_i64),
        toy::named("calls", calls),
    ];
    inputs.extend(toy::root_scope("R", members));
    inputs
}

/// Contract 4.4: a kept call goes on being checked, as the entry whose turn
/// it is, after the one reader that kept it leaves it, and takes no costly
/// step then, as no demanded path waits on it. S2 changes the box, whose
/// section m waits on and holds up the call's check; the load, which the
/// call and its fea child read; and f. n has k answered meanwhile, which
/// turns k away from the call. x then answers as it did in S1, so the check
/// goes on past the call's first child, to the load that changed: the call
/// runs again as far as its fea child, and is set aside there. No fea runs
/// for S2 until the call itself is asked for.
#[test]
fn a_kept_call_its_reader_leaves_while_it_is_re_checked_takes_no_costly_step() {
    let watch = Watch::default();
    let builder = untallied_builder()
        .kind::<toy::Shape>()
        .and_then(|builder| builder.kind::<toy::Measure>())
        .and_then(|builder| builder.kind::<toy::Choose>())
        .expect("the toy kinds' ids are their own");
    let (mut core, keeper) = toy::gated(builder, &watch);
    let fea_tally = tally::add::<Fea>(&mut core);
    let [call, k, m, n] = ["call", "k", "m", "n"].map(|name| toy::below("R", &[name]));

    let s1 = core.snapshot(a_call_after_a_box());
    let first = core.evaluate(&s1, toy::demand([&k]), Budget::unlimited());
    toy::run_through_gate(&mut core, &keeper);
    let told = told_i64(&core.take_events(), &first, std::slice::from_ref(&k));
    assert_eq!(told, [80], "k is the call: load 10 and its fea, 70");
    assert_eq!(fea_tally.sections(), 1, "S1 runs the call's fea child");

    let s2 = edited(
        &s1,
        [
            toy::named("side", 3_i64),
            toy::named("load", 20_i64),
            toy::named("f", false),
        ],
    );
    let second = core.evaluate(&s2, toy::demand([&k, &m]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the box, for m");
    let events = core.take_events();
    assert!(events.is_empty(), "nothing is answered yet: {events:?}");

    let third = core.evaluate(&s2, toy::demand([&n]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the box still");
    let mut events = core.take_events();
    let told = told_i64(&events, &third, std::slice::from_ref(&n));
    assert_eq!(told, [7], "k is answered again, and leaves the call");
    let calls_set_aside = |core: &Core| {
        let counters = core.counters();
        counters.bodies_dropped_for_want_of_a_demanded_path(Call::ID)
    };
    assert_eq!(calls_set_aside(&core), 0, "the call's check waits on x");

    toy::run_through_gate(&mut core, &keeper);
    events.extend(core.take_events());
    assert_eq!(told_i64(&events, &second, &[k, m]), [7, 0]);
    assert_eq!(
        fea_tally.sections(),
        1,
        "nobody waits for the call: its check starts no fea"
    );
    assert_eq!(
        calls_set_aside(&core),
        1,
        "the check went on after k left: the call ran as far as its fea"
    );

    let (fourth, answer) = rested_i64(&mut core, &s2, &call);
    assert_eq!(answer, value(160), "load 20 and its fea, 140");
    assert_eq!(fea_tally.sections(), 2, "the call asked for runs its fea");
    for request in [first, second, third, fourth] {
        core.end(request);
    }
}
