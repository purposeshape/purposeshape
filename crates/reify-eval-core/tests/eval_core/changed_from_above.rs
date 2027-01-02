//! What may still change an inherited entry from above it (contract 4.4,
//! 7.1). An entry at or under a child that a run declared can lie below
//! that run's node in the order the walk of a new snapshot takes entries
//! in, so the node may be answered again, and declare the child otherwise,
//! when everything below the child is settled.

use reify_eval_core::{Binding, Declaration, Input, InputKey, Kind, Path, Ref, Step};

use crate::toy::{self, Calls, Got, Scope};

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
/// its child as the constant 1, and whose call caller, over what that child
/// answers or the last of `between` cells over it, declares its own as a
/// cell over the last of `low` cells and the input v: the caller's sum, and
/// so what the maker's child answers, is a constant in that declaration.
/// top reads both calls. The maker's child reads nothing else, so it stands
/// lowest, whatever `tall` is.
fn two_calls(heights: Heights) -> Inputs {
    let mut members = Members::default();
    let tall = members.chain("t", heights.tall, toy::constant(0));
    let low = members.chain("k", heights.low, toy::constant(0));
    members.add("maker", toy::call([tall], toy::input("made")));
    let made = Binding::Declarer(child_of("maker"));
    let made = members.chain("b", heights.between, made);
    let declares = Binding::Constant(toy::input_of(one_child(100, over_k_and_v())));
    members.add("caller", toy::call([made], declares).bind("k", low));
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

/// What a core that answered `demand` on `inputs` tells at each path of it
/// once `edit` is made, and what a fresh core answers there.
fn told_and_fresh(inputs: &Inputs, edit: &Inputs, demand: &[Path]) -> (Vec<i64>, Vec<i64>) {
    let mut core = toy::with_every_kind().build();
    let demanded: Vec<&Path> = demand.iter().collect();
    let before = core.snapshot(inputs.clone());
    let (first, _) = toy::evaluate_to_idle(&mut core, &before, &demanded);
    let after = toy::edited(&before, edit.clone());
    let (second, events) = toy::evaluate_to_idle(&mut core, &after, &demanded);
    let told = toy::told_i64(&events, &second, demand);
    core.end(first);
    core.end(second);
    let edited = toy::with_changed(inputs, edit);
    (told, toy::fresh_i64(toy::with_every_kind(), edited, demand))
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
