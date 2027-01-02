//! What may still change an inherited entry from above it (contract 4.4,
//! 7.1). An entry at or under a child that a run declared can lie below
//! that run's node in the order the walk of a new snapshot takes entries
//! in, so the node may be answered again, and declare the child otherwise,
//! when everything below the child is settled. Beside that, the other rules
//! that say when what a declarer read before its child is as it was: what
//! the walk is working on, and what an unfinished walk of the snapshot
//! edited from had found changed. And what a child's declarer costs to
//! confirm where they leave the child to it.

use std::slice;

use reify_eval_core::{
    Binding, Budget, Builder, Cx, Declaration, Input, InputKey, Kind, KindId, Outcome, Path,
    Produced, Ref, Step, Turn,
};

use crate::toy::{self, Calls, Cell, Got, Scope, Shape, Watch, Work};

type Inputs = Vec<(InputKey, Input)>;

/// The one child each call of these designs declares.
fn child_step() -> Step {
    toy::call_step(&[1], None)
}

/// A call's sites: one, declaring `callee` at `child_step`, given the
/// call's sum plus `offset` as its term "0".
fn one_child(offset: i64, callee: Declaration) -> Calls {
    Calls(vec![toy::site(&[1], false, offset, callee)])
}

/// What the declaration that declares a node binds at "k".
fn k_passed_on() -> Binding {
    Binding::Passed(Ref::binding("k"))
}

/// The child's callee: a cell over its argument, what its call binds at
/// "k", and the input v.
fn over_k_and_v() -> Declaration {
    toy::cell_over([toy::constant(0), k_passed_on(), toy::input("v")])
}

/// A binding, from a member of R, to the child of R's call `call`.
fn child_of(call: &str) -> Vec<Step> {
    vec![Step::named(call), child_step()]
}

/// A member of root scope R, by name.
fn member(name: &str) -> Path {
    toy::below("R", &[name])
}

/// The members of root scope R, in the making.
#[derive(Default)]
struct Members(Vec<(String, Declaration)>);

impl Members {
    fn add(&mut self, name: &str, declaration: Declaration) {
        self.0.push((name.to_owned(), declaration));
    }

    /// Adds a chain of `length` plain cells, the first over `first` and
    /// each other over the one before it, named `name` and its place; and
    /// gives a binding to the last, or `first` where there is none.
    fn chain(&mut self, name: &str, length: usize, first: Binding) -> Binding {
        (0..length).fold(first, |before, place| {
            let named = format!("{name}{place}");
            self.add(&named, toy::cell_over([before]));
            toy::sibling(&[&named])
        })
    }

    /// Adds caller, a call over what `read` names, which declares its child
    /// as a cell over the last of a chain of `low` cells and the input v:
    /// the caller's sum, and so what `read` answers, is a constant in that
    /// declaration, 100 less than the child's argument.
    fn caller_over(&mut self, read: Binding, low: usize) {
        let low = self.chain("k", low, toy::constant(0));
        let declares = Binding::Constant(toy::input_of(one_child(100, over_k_and_v())));
        self.add("caller", toy::call([read], declares).bind("k", low));
    }

    /// Root scope R with these members, beside `inputs`.
    fn with(self, inputs: impl IntoIterator<Item = (InputKey, Input)>) -> Inputs {
        let named = self.0.iter().map(|(name, d)| (name.as_str(), d.clone()));
        let root = toy::root_scope("R", toy::members(named));
        inputs.into_iter().chain(root).collect()
    }
}

/// How high the calls of a design stand, and how far apart.
#[derive(Debug, Clone, Copy)]
struct Heights {
    /// The cells in the chain the maker reads.
    tall: usize,
    /// The cells in the chain the last declared child reads at "k".
    low: usize,
    /// The cells in the chain from the maker's child to the caller, which
    /// reads the child itself where there are none.
    between: usize,
}

/// Root scope R, whose call maker, over a chain of `tall` cells, declares
/// its child as the constant 1, and the caller over what that child answers
/// or the last of `between` cells over it, its own child over a chain of
/// `low` cells. top reads both calls. The maker's child reads nothing else,
/// so it stands lowest, whatever `tall` is.
fn two_calls(heights: Heights) -> Inputs {
    let mut members = Members::default();
    let tall = members.chain("t", heights.tall, toy::constant(0));
    members.add("maker", toy::call([tall], toy::input("made")));
    let made = Binding::Declarer(child_of("maker"));
    let made = members.chain("b", heights.between, made);
    members.caller_over(made, heights.low);
    let both = ["caller", "maker"].map(|call| toy::sibling(&[call]));
    members.add("top", toy::cell_over(both));
    members.with([made_child(1), toy::named("v", 0_i64)])
}

/// The input made, which has the maker declare its child as the constant
/// `value`.
fn made_child(value: i64) -> (InputKey, Input) {
    toy::named("made", one_child(value, toy::cell_over([])))
}

/// The edit of `two_calls` that has the maker declare its child as the
/// constant 0, and changes v, which the caller's child reads.
fn both_changed() -> Inputs {
    vec![made_child(0), toy::named("v", 1_i64)]
}

/// What a core did to answer after an edit: what `Work` counts, and its
/// bookkeeping steps.
struct Cost {
    work: Work,
    steps: u64,
}

/// What a core that answered `demand` on `inputs` tells at each path of it
/// once `edit` is made, what that cost it, and what a fresh core answers
/// there.
fn told_cost_and_fresh(
    inputs: &Inputs,
    edit: &Inputs,
    demand: &[Path],
) -> (Vec<i64>, Cost, Vec<i64>) {
    let mut core = with_handing_on().build();
    let demanded: Vec<&Path> = demand.iter().collect();
    let before = core.snapshot(inputs.clone());
    let (first, _) = toy::evaluate_to_idle(&mut core, &before, &demanded);
    let work = Work::of(&core, &[]);
    let steps = core.counters().bookkeeping_steps();
    let after = toy::edited(&before, edit.clone());
    let (second, events) = toy::evaluate_to_idle(&mut core, &after, &demanded);
    let cost = Cost {
        work: Work::of(&core, &[]).since(&work),
        steps: core.counters().bookkeeping_steps() - steps,
    };
    let told = toy::told_i64(&events, &second, demand);
    core.end(first);
    core.end(second);
    let edited = toy::with_changed(inputs, edit);
    let fresh = toy::fresh_i64(with_handing_on(), edited, demand);
    (told, cost, fresh)
}

/// What `told_cost_and_fresh` gives but the cost.
fn told_and_fresh(inputs: &Inputs, edit: &Inputs, demand: &[Path]) -> (Vec<i64>, Vec<i64>) {
    let (told, _, fresh) = told_cost_and_fresh(inputs, edit, demand);
    (told, fresh)
}

/// Contract 4.4, 7.1: an edit that changes what the maker declares its
/// child as, and v, which the caller's child reads. The caller's child is
/// dirty before the maker is answered again, and every entry the caller
/// read before it lies below it, among them the maker's child, which is
/// not as it was: the maker, above them all, is yet to declare it
/// otherwise. So the caller's child is not declared again as recorded, and
/// answers as the caller now declares it.
#[test]
fn a_child_is_settled_as_its_declarer_declares_it_now_where_what_decides_that_stands_higher() {
    let inputs = two_calls(Heights {
        tall: 2,
        low: 1,
        between: 0,
    });
    let demands = [vec!["top"], vec!["caller", "maker"]];
    let answers = demands.map(|demand| {
        let demand: Vec<Path> = demand.into_iter().map(member).collect();
        told_and_fresh(&inputs, &both_changed(), &demand)
    });
    let (told, fresh): (Vec<_>, Vec<_>) = answers.into_iter().unzip();
    assert_eq!(told, fresh, "told for each demand, and a fresh core's");
}

/// Every `Heights` with both chains from one to four cells and `between`
/// any of `betweens`.
fn heights(betweens: std::ops::Range<usize>) -> Vec<Heights> {
    let talls = (1..=4).flat_map(|tall| (1..=4).map(move |low| (tall, low)));
    talls
        .flat_map(|(tall, low)| {
            betweens
                .clone()
                .map(move |between| Heights { tall, low, between })
        })
        .collect()
}

/// Contract 4.4, 7.1: the edit of the test above, whatever stands higher,
/// whether the caller reads the maker's child itself or a cell over it, at
/// any distance, and whichever of the two calls is demanded, in either
/// order, or a reader of both. A cell over the maker's child lies below the
/// maker too, and declares nothing of it by its path: the maker changes it
/// through the child.
#[test]
fn a_child_is_settled_as_declared_now_at_every_height_and_however_it_is_reached() {
    let demands = [
        vec!["top"],
        vec!["caller", "maker"],
        vec!["caller"],
        vec!["maker", "caller"],
    ];
    let mut wrong = Vec::new();
    for heights in heights(0..3) {
        let inputs = two_calls(heights);
        for demand in &demands {
            let paths: Vec<Path> = demand.iter().map(|name| member(name)).collect();
            let (told, fresh) = told_and_fresh(&inputs, &both_changed(), &paths);
            if told != fresh {
                wrong.push((heights, demand, told, fresh));
            }
        }
    }
    let count = wrong.len();
    assert!(
        wrong.is_empty(),
        "{count} designs, each with its demand, what was told there and a fresh core's answers, \
         differ: {wrong:#?}"
    );
}

/// Root scope R, whose call maker, over a chain of `tall` cells and with the
/// last of `low` cells at "k", declares a scope of one member p, as the
/// input made says: a call over nothing that declares its child as a cell
/// over `offset`, k and the input v. So a run of the maker declares the way
/// down to p and to p's child, which p's reads tell nothing of. w reads p.
fn a_call_under_a_made_scope(heights: Heights) -> Inputs {
    let mut members = Members::default();
    let tall = members.chain("t", heights.tall, toy::constant(0));
    let low = members.chain("k", heights.low, toy::constant(0));
    let maker = toy::call([tall], toy::input("made")).bind("k", low);
    members.add("maker", maker);
    let mut p = child_of("maker");
    p.push(Step::named("p"));
    members.add("w", toy::cell_over([Binding::Declarer(p)]));
    members.with([made_scope(100), toy::named("v", 0_i64)])
}

/// The input made of `a_call_under_a_made_scope`, which has p declare its
/// child over `offset`.
fn made_scope(offset: i64) -> (InputKey, Input) {
    let declares = Binding::Constant(toy::input_of(one_child(offset, over_k_and_v())));
    let p = toy::call([toy::constant(0)], declares).bind("k", k_passed_on());
    let held = Binding::Constant(toy::input_of(toy::members([("p", p)])));
    let scope = Declaration::new(Scope::ID)
        .bind("members", held)
        .bind("k", k_passed_on());
    toy::named("made", one_child(0, scope))
}

/// Contract 4.4, 7.1: what a run above a call declared decides the call
/// itself, and none of the call's reads before its child covers that. The
/// edit has the maker declare the scope otherwise, and with it what p
/// declares its child as, and changes v, which that child reads. The child
/// is settled as p, declared anew, declares it. The maker sums its children
/// and its one child is a scope, so it answers a failure, the same in both
/// cores.
#[test]
fn a_call_under_a_scope_a_run_declared_is_settled_as_that_run_declares_it_now() {
    let demand = [member("w"), member("maker")];
    let demanded: Vec<&Path> = demand.iter().collect();
    let edit = vec![made_scope(200), toy::named("v", 1_i64)];
    let mut wrong: Vec<(Heights, Vec<Got>, Vec<Got>)> = Vec::new();
    for heights in heights(0..1) {
        let inputs = a_call_under_a_made_scope(heights);
        let mut core = toy::with_every_kind().build();
        let before = core.snapshot(inputs.clone());
        let (first, _) = toy::evaluate_to_idle(&mut core, &before, &demanded);
        let after = toy::edited(&before, edit.clone());
        let told = toy::answers_to(&mut core, &after, &demanded);
        core.end(first);
        let mut fresh = toy::with_every_kind().build();
        let edited = fresh.snapshot(toy::with_changed(&inputs, &edit));
        let answers = toy::answers_to(&mut fresh, &edited, &demanded);
        let [told, answers] =
            [told, answers].map(|answers| answers.into_iter().map(toy::got).collect::<Vec<_>>());
        if told != answers {
            wrong.push((heights, told, answers));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of the heights, each with what was told and a fresh core's answers, differ: \
         {wrong:#?}",
        wrong.len()
    );
}

/// Declares the child its binding "first" holds at `child_step`, and then the
/// one "then" holds at `then_step`, given what the first answers as its term
/// "0"; and answers what the second does.
struct HandsOn;

/// The step of the second child of `HandsOn`.
fn then_step() -> Step {
    toy::call_step(&[2], None)
}

impl Kind for HandsOn {
    type Out = i64;
    const ID: KindId = KindId("test.hands_on");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let first = cx.read::<Declaration>(&Ref::binding("first")).await;
        let then = cx.read::<Declaration>(&Ref::binding("then")).await;
        let (Outcome::Value(first), Outcome::Value(then)) = (first, then) else {
            return Produced::Deterministic(Outcome::Absent);
        };
        let given = match cx.child::<i64>(child_step(), (*first).clone()).await {
            Outcome::Value(given) => Binding::Constant(toy::input_of(*given)),
            other => return Produced::Deterministic(other),
        };
        let then = (*then).clone().bind("0", given);
        Produced::Deterministic(cx.child::<i64>(then_step(), then).await)
    }

    fn size(_out: &i64) -> u64 {
        1
    }
}

/// Every toy kind, and `HandsOn`.
fn with_handing_on() -> Builder {
    toy::with_every_kind()
        .kind::<HandsOn>()
        .expect("a kind of these tests' own")
}

/// Contract 4.4, 7.1: what a run declared can read what another run
/// declared, and its own declarer's reads cover nothing of that other run.
/// The caller is a `HandsOn`: its first child, a cell over the maker's
/// child, is an argument in the declaration of its second, which reads v.
/// The edit has the maker, above both, declare its child otherwise, and
/// changes v. So the caller's first child is clean, lies below the second,
/// and is not as it was when the walk decides on the second, though no run
/// but the caller's own declared the way down to it.
#[test]
fn a_child_is_settled_as_declared_now_where_its_sibling_read_what_another_run_declared() {
    let demand = ["caller", "maker"].map(member);
    let mut wrong = Vec::new();
    for heights in heights(0..1) {
        let mut members = Members::default();
        let tall = members.chain("t", heights.tall, toy::constant(0));
        let low = members.chain("k", heights.low, toy::constant(0));
        members.add("maker", toy::call([tall], toy::input("made")));
        let over_made = toy::cell_over([Binding::Passed(Ref::binding("made"))]);
        let held = |declaration| Binding::Constant(toy::input_of::<Declaration>(declaration));
        let caller = Declaration::new(HandsOn::ID)
            .bind("first", held(over_made))
            .bind("then", held(over_k_and_v()))
            .bind("made", Binding::Declarer(child_of("maker")))
            .bind("k", low);
        members.add("caller", caller);
        let inputs = members.with([made_child(1), toy::named("v", 0_i64)]);
        let (told, fresh) = told_and_fresh(&inputs, &both_changed(), &demand);
        if told != fresh {
            wrong.push((heights, told, fresh));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of the heights, each with what was told and a fresh core's answers, differ: \
         {wrong:#?}",
        wrong.len()
    );
}

/// Root scope R with `members`, the caller over what `read` names, its
/// child over a chain of `low` cells, and top over the caller, beside
/// `inputs`.
fn top_over_a_caller(
    mut members: Members,
    read: Binding,
    low: usize,
    inputs: impl IntoIterator<Item = (InputKey, Input)>,
) -> Inputs {
    members.caller_over(read, low);
    members.add("top", toy::cell_over([toy::sibling(&["caller"])]));
    members.with(inputs)
}

/// One core answers top on `inputs`, whose gate is let through; then `edit`
/// is made, and f, which nothing asked for before, is demanded beside top:
/// the box is made again for f, and its section held until the walk has
/// gone as far as it can. Let through, top answers as a fresh core does.
fn assert_settled_beside_a_held_box(inputs: &Inputs, edit: &[(InputKey, Input)]) {
    let [top, f] = ["top", "f"].map(member);

    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_every_kind(), &watch);
    let before = core.snapshot(inputs.clone());
    let first = core.evaluate(&before, toy::demand([&top]), Budget::unlimited());
    toy::run_through_gate(&mut core, &keeper);
    core.take_events();

    let after = toy::edited(&before, edit.to_vec());
    let second = core.evaluate(&after, toy::demand([&f, &top]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the box, for f");
    toy::run_through_gate(&mut core, &keeper);
    let told = toy::told_i64(&core.take_events(), &second, slice::from_ref(&top));
    for request in [first, second] {
        core.end(request);
    }

    let edited = toy::with_changed(inputs, edit);
    let (fresh, _) = toy::fresh_on_kernel(toy::with_every_kind(), edited, &[top]);
    assert_eq!(told, fresh);
}

/// Contract 4.4: an entry that reads what is being worked on may yet change,
/// though nothing has made it dirty. The caller reads m, a measure of box.
/// One edit changes the box's side, and v, which the caller's child reads;
/// and f, a second measure of the box that nothing asked for before, is
/// demanded beside top, so the box is answered again for f and waits on its
/// section while the walk decides on the caller's child. m, above the box
/// and below that child, is clean then, and is not as it was: the child is
/// settled as the caller declares it over the new box.
#[test]
fn a_child_is_not_settled_while_what_its_declarer_read_rests_on_a_node_being_answered_again() {
    let mut members = Members::default();
    members.add("box", toy::shape("side"));
    for measure in ["m", "f"] {
        members.add(measure, toy::measure(toy::sibling(&["box"])));
    }
    let named = [toy::named("side", 2_i64), toy::named("v", 0_i64)];
    let inputs = top_over_a_caller(members, toy::sibling(&["m"]), 5, named);
    let edit = [toy::named("side", 3_i64), toy::named("v", 1_i64)];
    assert_settled_beside_a_held_box(&inputs, &edit);
}

/// Contract 4.4, 7.1: a run being worked on may yet declare its child
/// otherwise, though nothing is dirty any more. The maker sums a measure of
/// a box, whose side stands two cells above its input, and declares its
/// child as that sum; the caller reads the child, and top reads both calls,
/// so the maker is inherited with its child. One edit changes the side and
/// v, which the caller's child reads; and f, a reader of the maker that
/// nothing asked for before, is demanded beside top, so the maker is
/// answered again for f, and waits on the box's section while the walk
/// decides on the caller's child. The maker's child reads nothing else, so
/// it lies below all of them, clean, and is not as it was.
#[test]
fn a_child_is_not_settled_while_a_run_above_what_its_declarer_read_is_being_answered_again() {
    let mut members = Members::default();
    let side = members.chain("s", 2, toy::input("side"));
    members.add("box", Declaration::new(Shape::ID).bind("side", side));
    members.add("m", toy::measure(toy::sibling(&["box"])));
    let maker = toy::call([toy::sibling(&["m"])], toy::input("made"));
    members.add("maker", maker);
    members.add("f", toy::cell_over([toy::sibling(&["maker"])]));
    members.caller_over(Binding::Declarer(child_of("maker")), 5);
    let both = ["caller", "maker"].map(|call| toy::sibling(&[call]));
    members.add("top", toy::cell_over(both));
    let inputs = members.with([
        made_child(0),
        toy::named("side", 2_i64),
        toy::named("v", 0_i64),
    ]);
    let edit = [toy::named("side", 3_i64), toy::named("v", 1_i64)];
    assert_settled_beside_a_held_box(&inputs, &edit);
}

/// Contract 4.4, third bullet: the inputs an unfinished walk had still to
/// follow count as changed for the walk of a snapshot edited from its own.
/// The caller reads u. S1 edits u, and its request is never given a turn;
/// S2, edited from S1, changes v, which the caller's child reads. So the
/// caller is not as it was before its child, which the edit of S2 alone
/// does not show.
#[test]
fn a_child_is_settled_as_declared_over_an_input_an_unfinished_walk_had_found_changed() {
    let named = [toy::named("u", 1_i64), toy::named("v", 0_i64)];
    let inputs = top_over_a_caller(Members::default(), toy::input("u"), 3, named);
    let top = member("top");

    let mut core = toy::with_every_kind().build();
    let s0 = core.snapshot(inputs.clone());
    let (on_s0, _) = toy::evaluate_to_idle(&mut core, &s0, &[&top]);
    let s1 = toy::edited(&s0, [toy::named("u", 2_i64)]);
    let on_s1 = core.evaluate(&s1, toy::demand([&top]), Budget::unlimited());
    let s2 = toy::edited(&s1, [toy::named("v", 1_i64)]);
    let (on_s2, events) = toy::evaluate_to_idle(&mut core, &s2, &[&top]);
    let told = toy::told_i64(&events, &on_s2, slice::from_ref(&top));
    for request in [on_s0, on_s1, on_s2] {
        core.end(request);
    }

    let edit = [toy::named("u", 2_i64), toy::named("v", 1_i64)];
    let edited = toy::with_changed(&inputs, &edit);
    let fresh = toy::fresh_i64(toy::with_every_kind(), edited, &[top]);
    assert_eq!(told, fresh);
}

/// Contract 4.4, third bullet: the nodes an unfinished walk had found
/// changed count as changed for the walk of a snapshot edited from its own.
/// The caller reads x, a cell over u. S1 edits u and the side of a box; its
/// one turn answers x again and then waits on the box's section, the caller
/// not yet re-checked. S2, edited from S1, changes v, which the caller's
/// child reads. It inherits x as S1 answered it, so nothing in S2 makes x
/// dirty, and x is not what the caller read.
#[test]
fn a_child_is_settled_as_declared_over_a_node_an_unfinished_walk_had_found_changed() {
    let mut members = Members::default();
    members.add("x", toy::cell(&["u"]));
    members.add("box", toy::shape("side"));
    members.add("m", toy::measure(toy::sibling(&["box"])));
    let named = [("u", 1_i64), ("v", 0), ("side", 2)].map(|(name, at)| toy::named(name, at));
    let inputs = top_over_a_caller(members, toy::sibling(&["x"]), 3, named);
    let [top, m] = ["top", "m"].map(member);

    let watch = Watch::default();
    let (mut core, keeper) = toy::gated(toy::with_every_kind(), &watch);
    let s0 = core.snapshot(inputs.clone());
    let on_s0 = core.evaluate(&s0, toy::demand([&top, &m]), Budget::unlimited());
    toy::run_through_gate(&mut core, &keeper);

    let first_edit = [toy::named("u", 2_i64), toy::named("side", 3_i64)];
    let s1 = toy::edited(&s0, first_edit.clone());
    let cells_run = core.counters().body_runs(Cell::ID);
    let on_s1 = core.evaluate(&s1, toy::demand([&top, &m]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "the box of S1");
    let cells_run = core.counters().body_runs(Cell::ID) - cells_run;
    assert_eq!(cells_run, 1, "x is answered again, and nothing over it yet");
    core.take_events();

    let second_edit = [toy::named("v", 1_i64)];
    let s2 = toy::edited(&s1, second_edit.clone());
    let on_s2 = core.evaluate(&s2, toy::demand([&top]), Budget::unlimited());
    toy::run_through_gate(&mut core, &keeper);
    let told = toy::told_i64(&core.take_events(), &on_s2, slice::from_ref(&top));
    for request in [on_s0, on_s1, on_s2] {
        core.end(request);
    }

    let edited = toy::with_changed(&inputs, &[&first_edit[..], &second_edit].concat());
    let (fresh, _) = toy::fresh_on_kernel(toy::with_every_kind(), edited, &[top]);
    assert_eq!(told, fresh);
}

/// Root scope R, whose caller reads x, a cell over b, its child over a chain
/// of four cells. t is a chain of seven cells over the input w, 1, and the
/// maker, over the last of them, declares its child as that sum. b is a cell
/// over what `over` names: each such place answers 1 while w does. top reads
/// the caller and the maker.
fn a_caller_over_x_over_b(over: &Binding) -> Inputs {
    let mut members = Members::default();
    let t = members.chain("t", 7, toy::input("w"));
    members.add("maker", toy::call([t], toy::input("made")));
    members.add("one", toy::cell_over([toy::constant(1)]));
    members.add("b", toy::cell_over([over.clone()]));
    members.add("x", toy::cell_over([toy::sibling(&["b"])]));
    members.caller_over(toy::sibling(&["x"]), 4);
    let both = ["caller", "maker"].map(|call| toy::sibling(&[call]));
    members.add("top", toy::cell_over(both));
    members.with([
        made_child(0),
        toy::named("w", 1_i64),
        toy::named("v", 0_i64),
    ])
}

/// Contract 4.4, 7.1: an entry confirmed over a new answer stands where that
/// answer puts it, though it is not filed again. S1 has b read another place
/// than one, a plain cell low in the design, and answer alike, so x is
/// confirmed. Where b reads the maker's child, the maker, above them all,
/// may now change x; where it reads the last of t, x stands above all of t.
/// S2 changes w and v, which the caller's child reads, and the walk decides
/// on that child with part of t, and the maker, still dirty. x is clean
/// then, and is not as it was.
#[test]
fn a_child_is_settled_as_declared_now_where_what_its_declarer_read_was_confirmed_over_a_new_answer()
{
    let one = toy::sibling(&["one"]);
    let moved = [Binding::Declarer(child_of("maker")), toy::sibling(&["t6"])];
    let top = member("top");
    let answers = moved.map(|to| {
        let mut core = toy::with_every_kind().build();
        let s0 = core.snapshot(a_caller_over_x_over_b(&one));
        let (on_s0, _) = toy::evaluate_to_idle(&mut core, &s0, &[&top]);
        let inputs = a_caller_over_x_over_b(&to);
        let s1 = toy::edited(&s0, inputs.clone());
        let (on_s1, _) = toy::evaluate_to_idle(&mut core, &s1, &[&top]);
        let edit = [toy::named("w", 0_i64), toy::named("v", 1_i64)];
        let s2 = toy::edited(&s1, edit.clone());
        let (on_s2, events) = toy::evaluate_to_idle(&mut core, &s2, &[&top]);
        let told = toy::told_i64(&events, &on_s2, slice::from_ref(&top));
        for request in [on_s0, on_s1, on_s2] {
            core.end(request);
        }
        let edited = toy::with_changed(&inputs, &edit);
        let fresh = toy::fresh_i64(toy::with_every_kind(), edited, slice::from_ref(&top));
        (told, fresh)
    });
    let (told, fresh): (Vec<_>, Vec<_>) = answers.into_iter().unzip();
    assert_eq!(
        told, fresh,
        "b over the maker's child, then over the last of t; and a fresh core's"
    );
}

/// The sizes of caller the growth test is asserted at.
const CHILDREN: [u64; 3] = [10, 100, 1000];

/// Root scope R, whose call maker, over a chain of three cells, declares
/// its child as the constant 1, and whose call caller, over a cell over
/// that child, declares `children` children, each over an input and the
/// last of six cells. Each child is a sum far below 1000 divided by 1000,
/// so it answers 0 whatever its input holds: v for the first, and w for the
/// others. beside is a cell over the maker's chain and v too, or w where
/// `beside_changes` is not set. top reads the maker, the caller and beside.
fn a_caller_of(children: u64, beside_changes: bool) -> Inputs {
    let mut members = Members::default();
    let t = members.chain("t", 3, toy::constant(0));
    let k = members.chain("k", 6, toy::constant(0));
    members.add("maker", toy::call([t.clone()], toy::input("made")));
    let made = Binding::Declarer(child_of("maker"));
    let made = members.chain("b", 1, made);
    let declares = (0..children).map(|site| {
        let read = if site == 0 { "v" } else { "w" };
        let sum = toy::cell_over([toy::constant(0), toy::input(read), k_passed_on()]);
        let callee = toy::divided(sum, toy::constant(1000));
        toy::site(&[site], false, 0, callee)
    });
    let declares = Binding::Constant(toy::input_of(Calls(declares.collect())));
    members.add("caller", toy::call([made], declares).bind("k", k));
    let read = if beside_changes { "v" } else { "w" };
    members.add("beside", toy::cell_over([t, toy::input(read)]));
    let all = ["maker", "caller", "beside"].map(|member| toy::sibling(&[member]));
    members.add("top", toy::cell_over(all));
    members.with([
        made_child(1),
        toy::named("v", 1_i64),
        toy::named("w", 1_i64),
    ])
}

/// What an edit of v costs on `a_caller_of` each size of `CHILDREN`, the
/// answer being a fresh core's.
fn cost_at_each_size(beside_changes: bool) -> [Cost; 3] {
    CHILDREN.map(|children| {
        let inputs = a_caller_of(children, beside_changes);
        let edit = vec![toy::named("v", 2_i64)];
        let (told, cost, fresh) = told_cost_and_fresh(&inputs, &edit, &[member("top")]);
        assert_eq!(told, fresh, "N = {children}");
        cost
    })
}

/// Contract 11 (G1): an edit inside one of a call's N children, each
/// answering alike, where the call read another call's child first, which a
/// run above it may declare otherwise. With nothing else changed, that
/// child is as it was, and the edit costs work that does not grow with N.
/// With another node changed beside it, the call's own re-check settles it,
/// and reads its other children on the way: each is an entry touched and a
/// few steps, and none is looked up or resolved.
#[test]
fn an_edit_inside_one_of_n_children_never_looks_the_others_up_whatever_their_call_read_first() {
    type Part = (&'static str, fn(&Cost) -> u64);
    let lookups: Part = ("store lookups", |cost| cost.work.lookups);
    let resolved: Part = ("paths resolved", |cost| cost.work.resolved);
    let touched: Part = ("index entries touched", |cost| cost.work.touched);
    let steps: Part = ("bookkeeping steps", |cost| cost.steps);

    let alone = cost_at_each_size(false);
    for (what, of) in [lookups, resolved, touched, steps] {
        let at_each = alone.each_ref().map(of);
        toy::assert_same_figure(&CHILDREN, &at_each, what);
    }

    let with_another = cost_at_each_size(true);
    for (what, of) in [lookups, resolved] {
        let at_each = with_another.each_ref().map(of);
        toy::assert_same_figure(&CHILDREN, &at_each, what);
    }
    for (what, of) in [touched, steps] {
        let at_each = with_another.each_ref().map(of);
        assert!(
            at_each[2] - at_each[1] <= 10 * (at_each[1] - at_each[0]),
            "{what} grow linearly in N: the step from 100 to 1,000 adds at most ten times what \
             the step from 10 to 100 does: {at_each:?} at N = {CHILDREN:?}"
        );
    }
}
