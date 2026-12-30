//! What the tests share: the toy kinds, the toy kernel with the gate that
//! holds its sections, and host-side helpers for building a core, making
//! snapshot inputs and reading the answers a request received.

use std::any::{Any, type_name};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, ThreadId};

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Demand, Description, DuplicateKind,
    Erased, Event, Failure, Hash128, Input, InputKey, Kind, KindId, Limit, Link, Outcome,
    OutsideEngine, OutsideFailure, Path, Produced, Ref, Release, Request, RequestError, RequestId,
    ResourceReach, Root, Section, Snapshot, Space, Step, StepKey, Store, Substitution, Turn, Value,
    Wanted,
};

use crate::held_record::{Locked, Reading, Record, Thing, Witnessed};

/// The content a test gives the core for one of its values: a hash of
/// everything a reader can see of it (O7). The core tags it with the
/// value's type, so two types may hash the same bytes.
pub trait Contented {
    fn content(&self) -> Hash128;
}

impl Contented for i64 {
    fn content(&self) -> Hash128 {
        Hash128::of_bytes(&self.to_le_bytes())
    }
}

impl Contented for bool {
    fn content(&self) -> Hash128 {
        Hash128::of_bytes(&[u8::from(*self)])
    }
}

impl Contented for u64 {
    fn content(&self) -> Hash128 {
        Hash128::of_bytes(&self.to_le_bytes())
    }
}

impl Contented for String {
    fn content(&self) -> Hash128 {
        Hash128::of_bytes(self.as_bytes())
    }
}

impl Contented for Declaration {
    fn content(&self) -> Hash128 {
        Declaration::content(self)
    }
}

/// A test's own encoding of a step: its space, then a tag and the name,
/// the index or the chain's links.
pub fn step_bytes(step: &Step) -> Vec<u8> {
    let space = match step.space() {
        Space::Default => b"d".to_vec(),
        Space::Named(name) => [b"s", &name.len().to_le_bytes()[..], name.as_bytes()].concat(),
    };
    let key = match step.key() {
        StepKey::Name(name) => [b"n", &name.len().to_le_bytes()[..], name.as_bytes()].concat(),
        StepKey::Index(index) => [b"i", &index.to_le_bytes()[..]].concat(),
        StepKey::Chain(links) => {
            let mut bytes = [&b"c"[..], &links.len().to_le_bytes()].concat();
            for link in links.iter() {
                let (tag, number) = match link {
                    Link::Site(site) => (b's', site.to_le_bytes().to_vec()),
                    Link::Iteration(index) => (b't', index.to_le_bytes().to_vec()),
                    Link::Element(key) => (b'e', key.to_le_bytes().to_vec()),
                };
                bytes.push(tag);
                bytes.extend_from_slice(&number);
            }
            bytes
        }
    };
    [space, key].concat()
}

impl Contented for Members {
    fn content(&self) -> Hash128 {
        let bytes: Vec<u8> = self
            .0
            .iter()
            .flat_map(|(step, declaration)| {
                [
                    step_bytes(step),
                    declaration.content().as_u128().to_le_bytes().to_vec(),
                ]
                .concat()
            })
            .collect();
        Hash128::of_bytes(&bytes)
    }
}

impl Contented for Elements {
    fn content(&self) -> Hash128 {
        let count = self.count.to_le_bytes();
        let element = self.element.content().as_u128().to_le_bytes();
        Hash128::of_bytes(&[&count[..], &element[..]].concat())
    }
}

/// `value` as a snapshot input, with its content.
pub fn input_of<T: Value + Contented>(value: T) -> Input {
    let content = value.content();
    Input::of(value, content)
}

/// Adds the i64s bound at "0", "1", … until a binding reads absent. Then,
/// if "pick" reads an i64 i, adds the i64 at "from"/[i], a ref computed
/// from an answer; absent there, or at a negative i, the cell is absent.
/// Then, if "divisor" reads an i64, divides the sum by it, truncating; zero
/// is the cell's own failure, `DIVISION_BY_ZERO`. A read that fails ends
/// the body: a wrong type is its answer, whether its own read found the
/// wrong type or what it read had (a body cannot tell the two apart), and
/// any other failure makes it blocked by the ref it read.
pub struct Cell;

/// What a cell's read of an i64 at `r` gives it: the value, or none where
/// it reads absent; a failure is the cell's answer.
async fn read_term(cx: &Cx, r: &Ref) -> Result<Option<i64>, Failure> {
    term_of(cx.read::<i64>(r).await, r)
}

/// The term `outcome`, already read at `r`, gives a cell, by `read_term`'s
/// rule; it reads nothing itself.
fn term_of(outcome: Outcome<i64>, r: &Ref) -> Result<Option<i64>, Failure> {
    match outcome {
        Outcome::Value(value) => Ok(Some(*value)),
        Outcome::Absent => Ok(None),
        Outcome::Failure(wrong @ Failure::WrongType { .. }) => Err(wrong),
        Outcome::Failure(_) => Err(Failure::BlockedBy { at: r.clone() }),
    }
}

/// The i64s bound at "0", "1", … until a binding reads absent; a failure
/// is the reader's answer, as `read_term` gives it.
async fn terms(cx: &Cx) -> Result<Vec<i64>, Failure> {
    let mut terms = Vec::new();
    for index in 0_u32.. {
        match read_term(cx, &Ref::binding(index.to_string())).await? {
            Some(value) => terms.push(value),
            None => break,
        }
    }
    Ok(terms)
}

/// A cell's sum, with the picked element; none where the cell is absent.
async fn sum(cx: &Cx) -> Result<Option<i64>, Failure> {
    let sum: i64 = terms(cx).await?.into_iter().sum();
    let Some(pick) = read_term(cx, &Ref::binding("pick")).await? else {
        return Ok(Some(sum));
    };
    let Ok(pick) = u64::try_from(pick) else {
        return Ok(None);
    };
    let from = Ref::binding("from").step(Step::index(pick));
    Ok(read_term(cx, &from).await?.map(|value| sum + value))
}

impl Kind for Cell {
    type Out = i64;
    const ID: KindId = KindId("toy.cell");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let sum = match sum(cx).await {
            Ok(Some(sum)) => sum,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        Produced::Deterministic(match read_term(cx, &Ref::binding("divisor")).await {
            Ok(None) => Outcome::of(sum),
            Ok(Some(0)) => Outcome::Failure(Failure::OfKind {
                kind: Self::ID,
                code: DIVISION_BY_ZERO,
            }),
            Ok(Some(divisor)) => Outcome::of(sum / divisor),
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The toy cell one version on, with another meaning: the cell's body,
/// its value negated. It shares the cell's id, so it is in no list of toy
/// kinds: a core registers it in place of the cell.
pub struct NegatedCell;

impl Kind for NegatedCell {
    type Out = i64;
    const ID: KindId = Cell::ID;
    const VERSION: u32 = Cell::VERSION + 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        match <Cell as Kind>::run(cx).await {
            Produced::Deterministic(Outcome::Value(value)) => {
                Produced::Deterministic(Outcome::of(-*value))
            }
            other => other,
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Adds the i64s at "0" and "1", read in one read.
pub struct Pair;

impl Kind for Pair {
    type Out = i64;
    const ID: KindId = KindId("toy.pair");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let refs = [Ref::binding("0"), Ref::binding("1")].map(Wanted::from);
        let mut sum = 0;
        for read in cx.read_all::<i64>(&refs).await {
            match read {
                Outcome::Value(value) => sum += *value,
                other => return Produced::Deterministic(other),
            }
        }
        Produced::Deterministic(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A cell that adds what `terms` name, bound at "0", "1", … in order.
pub fn cell_over(terms: impl IntoIterator<Item = Binding>) -> Declaration {
    terms
        .into_iter()
        .enumerate()
        .fold(Declaration::new(Cell::ID), |declaration, (index, term)| {
            declaration.bind(index.to_string(), term)
        })
}

/// The space the steps of a call's children are in.
pub const CALL_SPACE: Space = Space::Named("toy.call");

/// The code of a call's failure when a child it declared failed: it is
/// blocked by its child, whose step its description holds.
pub const CHILD_FAILED: &str = "blocked by its child";

/// The call's binding a site with `beside` reads in the request that
/// declares each of its children.
pub const BESIDE: &str = "beside";

/// One site of a call: where it declares children, and what each is.
#[derive(Debug, Clone, PartialEq)]
pub struct CallSite {
    /// The call sites from the call's own expression to this one.
    pub sites: Vec<u64>,
    /// Whether the site declares a child per term, at the term's index,
    /// or one child.
    pub each: bool,
    /// What the site's one child is given beside the call's sum.
    pub offset: i64,
    /// The callee's binding the argument is bound at.
    pub argument: String,
    pub callee: Declaration,
    /// Whether each request that declares one of the site's children first
    /// reads the call's binding `BESIDE`, in that same request: the call
    /// adds what it reads there once per such request.
    pub beside: bool,
}

/// A call's sites, in the order it declares their children.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Calls(pub Vec<CallSite>);

impl Contented for Calls {
    fn content(&self) -> Hash128 {
        let mut bytes = self.0.len().to_le_bytes().to_vec();
        for site in &self.0 {
            bytes.extend_from_slice(&site.sites.len().to_le_bytes());
            for number in &site.sites {
                bytes.extend_from_slice(&number.to_le_bytes());
            }
            bytes.push(u8::from(site.each));
            bytes.extend_from_slice(&site.offset.to_le_bytes());
            bytes.extend_from_slice(&site.argument.len().to_le_bytes());
            bytes.extend_from_slice(site.argument.as_bytes());
            bytes.extend_from_slice(&site.callee.content().as_u128().to_le_bytes());
            bytes.push(u8::from(site.beside));
        }
        Hash128::of_bytes(&bytes)
    }
}

impl CallSite {
    /// The site, each request that declares one of its children first
    /// reading the call's binding `BESIDE`.
    pub fn reading_beside(mut self) -> Self {
        self.beside = true;
        self
    }

    /// The step and the argument of each child the site declares, for a
    /// call whose terms are `terms` and whose sum is `sum`.
    fn children(&self, terms: &[i64], sum: i64) -> Vec<(Step, i64)> {
        let sites = self.sites.iter().copied().map(Link::Site);
        if !self.each {
            return vec![(Step::chain(CALL_SPACE, sites), sum + self.offset)];
        }
        (0_u64..)
            .zip(terms)
            .map(|(index, term)| {
                let links = sites.clone().chain([Link::Iteration(index)]);
                (Step::chain(CALL_SPACE, links), *term)
            })
            .collect()
    }

    /// The declaration of a child given `argument`: the callee, with the
    /// argument bound as a constant.
    fn child(&self, argument: i64) -> Declaration {
        let constant = Binding::Constant(input_of(argument));
        self.callee.clone().bind(self.argument.as_str(), constant)
    }
}

/// Reads its terms "0", "1", … as i64 until one reads absent, with the
/// cell's rule for a read that fails. Then "when", if bound: false declares
/// nothing and answers the sum; absent counts as true; any other outcome
/// is its answer. Then "calls": absent declares nothing and answers the
/// sum; any other outcome but `Calls` is its answer. Then, for each site
/// in order, it declares the site's children with `cx.child`, one request
/// at a time: with `each` false one child at the chain of the site's
/// numbers as `Link::Site`, given the sum plus `offset`; with `each` true
/// one child per term i at that chain then `Link::Iteration(i)`, given
/// term i. A child is the callee with `argument` bound to what it is given,
/// as a constant. A site with `beside` asks each child in a request with
/// `cx.read_all` that first reads the i64 at `BESIDE`, by the cell's rule
/// for a read: so the read is in the request that declares the child, and
/// each such request adds what it read there before the child's i64. It
/// answers the sum plus each child's i64: a child that answers absent adds
/// nothing, a child's wrong type is its answer, and any other failure of a
/// child makes it blocked by that child (`blocked_by_child`).
pub struct Call;

impl Kind for Call {
    type Out = i64;
    const ID: KindId = KindId("toy.call");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(match called(cx).await {
            Ok(total) => Outcome::of(total),
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A call's sum with what its children add, or its failure.
async fn called(cx: &Cx) -> Result<i64, Failure> {
    let terms = terms(cx).await?;
    let sum: i64 = terms.iter().sum();
    match cx.read::<bool>(&Ref::binding("when")).await {
        Outcome::Value(holds) if !*holds => return Ok(sum),
        Outcome::Value(_) | Outcome::Absent => {}
        Outcome::Failure(failure) => return Err(failure),
    }
    let calls = match cx.read::<Calls>(&Ref::binding("calls")).await {
        Outcome::Value(calls) => calls,
        Outcome::Absent => return Ok(sum),
        Outcome::Failure(failure) => return Err(failure),
    };
    let mut total = sum;
    for site in &calls.0 {
        for (step, argument) in site.children(&terms, sum) {
            let declaration = site.child(argument);
            let child = if site.beside {
                let beside = Ref::binding(BESIDE);
                let wanted = [
                    Wanted::from(beside.clone()),
                    Wanted::child(step.clone(), declaration),
                ];
                let [read, child]: [Outcome<i64>; 2] = cx
                    .read_all::<i64>(&wanted)
                    .await
                    .try_into()
                    .expect("an outcome per item asked");
                total += term_of(read, &beside)?.unwrap_or(0);
                child
            } else {
                cx.child::<i64>(step.clone(), declaration).await
            };
            match child {
                Outcome::Value(value) => total += *value,
                Outcome::Absent => {}
                Outcome::Failure(wrong @ Failure::WrongType { .. }) => return Err(wrong),
                Outcome::Failure(_) => return Err(blocked_by_child(step)),
            }
        }
    }
    Ok(total)
}

/// A call's failure when its child at `step` failed.
pub fn blocked_by_child(step: Step) -> Failure {
    let content = Hash128::of_bytes(&step_bytes(&step));
    Failure::Described {
        kind: Call::ID,
        code: CHILD_FAILED,
        description: Description::of(step, content),
    }
}

/// A call adding what `terms` name, bound at "0", "1", … in order, whose
/// sites are what `calls` names.
pub fn call(terms: impl IntoIterator<Item = Binding>, calls: Binding) -> Declaration {
    let call = Declaration::new(Call::ID).bind("calls", calls);
    terms
        .into_iter()
        .enumerate()
        .fold(call, |call, (index, term)| {
            call.bind(index.to_string(), term)
        })
}

/// A call site at the chain `sites` declaring `callee`, its argument bound
/// at "0".
pub fn site(sites: &[u64], each: bool, offset: i64, callee: Declaration) -> CallSite {
    CallSite {
        sites: sites.to_vec(),
        each,
        offset,
        argument: String::from("0"),
        callee,
        beside: false,
    }
}

/// The step of a call's child: the chain of `sites`, then the iteration
/// index `each` if the site loops.
pub fn call_step(sites: &[u64], each: Option<u64>) -> Step {
    let sites = sites.iter().copied().map(Link::Site);
    Step::chain(CALL_SPACE, sites.chain(each.map(Link::Iteration)))
}

/// A cell over the host-named inputs `names`, bound at "0", "1", … in order.
pub fn cell(names: &[&str]) -> Declaration {
    cell_over(names.iter().map(|name| input(name)))
}

/// The code of the toy cell's failure when its divisor is zero.
pub const DIVISION_BY_ZERO: &str = "division by zero";

/// `cell`, its sum divided by what `divisor` names.
pub fn divided(cell: Declaration, divisor: Binding) -> Declaration {
    cell.bind("divisor", divisor)
}

/// A binding to the host-named input `name`.
pub fn input(name: &str) -> Binding {
    Binding::Input(InputKey::named(name))
}

/// A cell whose only term is the element at "from"/[the i64 at "pick"].
pub fn picker(pick: Binding, from: Binding) -> Declaration {
    Declaration::new(Cell::ID)
        .bind("pick", pick)
        .bind("from", from)
}

/// A binding to the place `steps` down from the bound node's declarer:
/// `sibling(&["b"])` names the declarer's member `b`.
pub fn sibling(steps: &[&str]) -> Binding {
    Binding::Declarer(steps.iter().map(|step| Step::named(*step)).collect())
}

pub fn with_cell() -> Builder {
    Builder::new()
        .kind::<Cell>()
        .expect("a fresh builder has no kinds")
}

/// What a scope declares: a declaration at each step.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Members(pub BTreeMap<Step, Declaration>);

/// Members, each at a named step.
pub fn members<'a>(named: impl IntoIterator<Item = (&'a str, Declaration)>) -> Members {
    Members(
        named
            .into_iter()
            .map(|(step, declaration)| (Step::named(step), declaration))
            .collect(),
    )
}

/// The members at binding "members".
async fn read_members(cx: &Cx) -> Outcome<Members> {
    cx.read::<Members>(&Ref::binding("members")).await
}

/// Declares the members it reads at binding "members", and nothing else
/// (PRD 5.4); its value is those members.
pub struct Scope;

impl Kind for Scope {
    type Out = Members;
    const ID: KindId = KindId("toy.scope");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        Produced::Deterministic(read_members(cx).await)
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A scope whose members are the host-named input `members`, and nothing
/// else.
pub fn scope(members: &str) -> Declaration {
    Declaration::new(Scope::ID).bind("members", input(members))
}

/// A scope whose run also declares a child (contract 7.1): it reads the
/// i64 at "u" and, unless u is zero, declares the toy cell "c" over the
/// constant twice u; then it answers the members it reads at binding
/// "members", which its result declares as a scope's does. Its answer is
/// the same whatever u is, while the children its run declared are not.
/// Absent at "u" is its answer, and a failure there makes it blocked by
/// the ref. It is in no list of toy kinds: a core that needs it registers
/// it.
pub struct ScopeDeclaringByRun;

impl Kind for ScopeDeclaringByRun {
    type Out = Members;
    const ID: KindId = KindId("toy.scope_declaring_by_run");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        let u = match read_term(cx, &Ref::binding("u")).await {
            Ok(Some(u)) => u,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        if u != 0 {
            let c = cell_over([constant(2 * u)]);
            let _ = cx.child::<i64>(Step::named("c"), c).await;
        }
        Produced::Deterministic(read_members(cx).await)
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A `ScopeDeclaringByRun` over `u`, whose members are the host-named
/// input `members`.
pub fn scope_declaring_by_run(u: Binding, members: &str) -> Declaration {
    Declaration::new(ScopeDeclaringByRun::ID)
        .bind("u", u)
        .bind("members", input(members))
}

/// Reads the bool at "condition" first: false makes it absent, true makes
/// it declare as a scope does; any other outcome is its answer.
pub struct Guard;

impl Kind for Guard {
    type Out = Members;
    const ID: KindId = KindId("toy.guard");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        match cx.read::<bool>(&Ref::binding("condition")).await {
            Outcome::Value(holds) if *holds => Produced::Deterministic(read_members(cx).await),
            Outcome::Value(_) => Produced::Deterministic(Outcome::Absent),
            Outcome::Absent => Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => Produced::Deterministic(Outcome::Failure(failure)),
        }
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A guard on `condition` over the host-named input `members`.
pub fn guard(condition: Binding, members: &str) -> Declaration {
    Declaration::new(Guard::ID)
        .bind("condition", condition)
        .bind("members", input(members))
}

/// How many elements a collection has, and what each is.
#[derive(Debug, PartialEq)]
pub struct Elements {
    pub count: u64,
    pub element: Declaration,
}

/// Reads the i64 count at "count" and the declaration at "element", and
/// declares that element at each index below the count.
pub struct Collection;

impl Kind for Collection {
    type Out = Elements;
    const ID: KindId = KindId("toy.collection");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Elements> {
        let count = match cx.read::<i64>(&Ref::binding("count")).await {
            Outcome::Value(count) => u64::try_from(*count).unwrap_or(0),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        match cx.read::<Declaration>(&Ref::binding("element")).await {
            Outcome::Value(element) => Produced::Deterministic(Outcome::of(Elements {
                count,
                element: (*element).clone(),
            })),
            Outcome::Absent => Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => Produced::Deterministic(Outcome::Failure(failure)),
        }
    }

    fn content(out: &Elements) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Elements, step: &Step) -> Option<Declaration> {
        match (step.space(), step.key()) {
            (Space::Default, StepKey::Index(index)) if *index < out.count => {
                Some(out.element.clone())
            }
            _ => None,
        }
    }

    fn steps(out: &Elements) -> impl Iterator<Item = Step> {
        (0..out.count).map(Step::index)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A collection of `count` elements, each declared as `element` reads.
pub fn collection(count: Binding, element: Binding) -> Declaration {
    Declaration::new(Collection::ID)
        .bind("count", count)
        .bind("element", element)
}

/// The inputs of root scope `name` with `members`: the members under the
/// host-named input "`name`.members", and the root's declaration.
pub fn root_scope(name: &str, members: Members) -> [(InputKey, Input); 2] {
    let input = format!("{name}.members");
    [
        (InputKey::named(input.as_str()), input_of(members)),
        root(name, scope(&input)),
    ]
}

pub fn with_scope() -> Builder {
    with_cell()
        .kind::<Scope>()
        .expect("toy kind ids are distinct")
}

/// A builder with cells, scopes and calls.
pub fn with_calls() -> Builder {
    with_scope()
        .kind::<Call>()
        .expect("toy kind ids are distinct")
}

/// A builder with every toy kind of structure: cells, scopes, guards and
/// collections.
pub fn with_structure() -> Builder {
    with_scope()
        .kind::<Guard>()
        .and_then(|builder| builder.kind::<Collection>())
        .expect("toy kind ids are distinct")
}

/// One part of a candidate a toy solve tries, what it leaves its unknown
/// as: an int or a flag; absent; or unassigned, which a view supposes as
/// the failure `unassigned()`, as a solver supposes an unknown it left
/// unassigned (contract 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Int(i64),
    Flag(bool),
    Absent,
    Unassigned,
}

/// The code of the toy solve's failure for an unknown a candidate leaves
/// unassigned.
pub const UNASSIGNED: &str = "unassigned";

/// The failure a candidate's unassigned part is: the one home of it, which
/// the core under test, the reference and the trial-truth counts share.
pub fn unassigned() -> Failure {
    Failure::OfKind {
        kind: Solve::ID,
        code: UNASSIGNED,
    }
}

impl Part {
    /// The part as an outcome a view supposes: a value with its content,
    /// that of the value a solved node reads it as; absent; or the failure
    /// `unassigned()`.
    pub fn outcome(self) -> Outcome<Input> {
        match self {
            Part::Int(value) => Outcome::of(input_of(value)),
            Part::Flag(value) => Outcome::of(input_of(value)),
            Part::Absent => Outcome::Absent,
            Part::Unassigned => Outcome::Failure(unassigned()),
        }
    }

    /// The name of the Rust type a solved node reads a value part as. A
    /// part left absent or unassigned is no value, so it has no such type:
    /// `part_as` answers it before any type check, and asking for one
    /// panics, naming the part.
    pub fn value_type_name(self) -> &'static str {
        match self {
            Part::Int(_) => type_name::<i64>(),
            Part::Flag(_) => type_name::<bool>(),
            Part::Absent | Part::Unassigned => {
                unreachable!("the part {self:?} is no value, so it has no value type")
            }
        }
    }

    /// The part's own bytes: a tag, then its value. The int and flag
    /// encodings are those the content hashes have always used.
    fn bytes(self) -> Vec<u8> {
        match self {
            Part::Int(value) => [&b"i"[..], &value.to_le_bytes()].concat(),
            Part::Flag(value) => vec![b'f', u8::from(value)],
            Part::Absent => vec![b'a'],
            Part::Unassigned => vec![b'u'],
        }
    }
}

/// A test's own encoding of a list of parts: its length, then each part.
fn parts_bytes(parts: &[Part]) -> Vec<u8> {
    let mut bytes = parts.len().to_le_bytes().to_vec();
    for part in parts {
        bytes.extend(part.bytes());
    }
    bytes
}

/// What a toy solve solves: the candidates it tries, in order, each a part
/// per unknown, and how many constraints it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub candidates: Vec<Vec<Part>>,
    pub constraints: u64,
}

impl Contented for Problem {
    fn content(&self) -> Hash128 {
        let mut bytes = self.constraints.to_le_bytes().to_vec();
        bytes.extend_from_slice(&self.candidates.len().to_le_bytes());
        for candidate in &self.candidates {
            bytes.extend(parts_bytes(candidate));
        }
        Hash128::of_bytes(&bytes)
    }
}

/// A problem whose candidates are `candidates`, with `constraints`
/// constraints.
pub fn problem(candidates: impl IntoIterator<Item = Vec<Part>>, constraints: u64) -> Problem {
    Problem {
        candidates: candidates.into_iter().collect(),
        constraints,
    }
}

/// The candidate a toy solve found: a part per unknown.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution(pub Vec<Part>);

impl Contented for Solution {
    fn content(&self) -> Hash128 {
        Hash128::of_bytes(&parts_bytes(&self.0))
    }
}

/// The code of the toy solve's failure when no candidate holds.
pub const NO_CANDIDATE_HOLDS: &str = "no candidate holds";

/// Reads the problem at "problem": absent or a failure is its answer. Then
/// tries each candidate in order: it opens a view that supposes the
/// unknowns "u0", "u1", … to be the candidate's parts, one each, and reads
/// the constraints "c0", "c1", … through it as i64, one at a time, up to
/// the problem's number, stopping at the first that does not hold. A part
/// that leaves its unknown absent or unassigned is supposed as absent or
/// the failure `unassigned()` (contract 8). A constraint holds if it reads
/// absent or a value of zero or more. It answers the first candidate whose
/// constraints all hold, or else its own failure `NO_CANDIDATE_HOLDS`.
pub struct Solve;

impl Kind for Solve {
    type Out = Solution;
    const ID: KindId = KindId("toy.solve");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        for candidate in &problem.candidates {
            if holds(cx, candidate, problem.constraints).await {
                return Produced::Deterministic(Outcome::of(Solution(candidate.clone())));
            }
        }
        Produced::Deterministic(Outcome::Failure(Failure::OfKind {
            kind: Self::ID,
            code: NO_CANDIDATE_HOLDS,
        }))
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// What a toy solve's view supposes for `candidate`: the unknowns "u0",
/// "u1", … to be its parts' outcomes, one each, absent or the failure
/// `unassigned()` where a part leaves its unknown so.
pub fn supposing(candidate: &[Part]) -> Substitution {
    Substitution::of(candidate.iter().enumerate().map(|(index, part)| {
        let unknown = Ref::binding(format!("u{index}"));
        (unknown, part.outcome())
    }))
}

/// Whether each of a solve's `constraints` holds under a view supposing
/// its unknowns to be `candidate`'s parts: the trial a toy solve runs.
pub async fn holds(cx: &Cx, candidate: &[Part], constraints: u64) -> bool {
    let view = cx.suppose(supposing(candidate));
    for index in 0..constraints {
        let constraint = Ref::binding(format!("c{index}"));
        let held = match view.read::<i64>(&constraint).await.outcome {
            Outcome::Value(value) => *value >= 0,
            Outcome::Absent => true,
            Outcome::Failure(_) => false,
        };
        if !held {
            return false;
        }
    }
    true
}

/// A toy solve of the problem `problem` names, whose unknowns "u0", "u1",
/// … are what `unknowns` name and whose constraints "c0", "c1", … are what
/// `constraints` name, in order.
pub fn solve(
    problem: Binding,
    unknowns: impl IntoIterator<Item = Binding>,
    constraints: impl IntoIterator<Item = Binding>,
) -> Declaration {
    solve_shaped(Solve::ID, problem, unknowns, constraints)
}

/// A toy solve of the problem at input "problem" over the unknown at
/// sibling `unknown`, whose constraints are the siblings `constraints`.
pub fn solve_over(unknown: &[&str], constraints: &[&[&str]]) -> Declaration {
    solve(
        input("problem"),
        [sibling(unknown)],
        constraints.iter().map(|steps| sibling(steps)),
    )
}

/// A declaration of `kind` bound as a toy solve is: "problem", the unknowns
/// "u0", "u1", … and the constraints "c0", "c1", … in order.
pub fn solve_shaped(
    kind: KindId,
    problem: Binding,
    unknowns: impl IntoIterator<Item = Binding>,
    constraints: impl IntoIterator<Item = Binding>,
) -> Declaration {
    let solve = Declaration::new(kind).bind("problem", problem);
    let solve = (0..)
        .zip(unknowns)
        .fold(solve, |solve, (index, unknown): (u32, _)| {
            solve.bind(format!("u{index}"), unknown)
        });
    (0..)
        .zip(constraints)
        .fold(solve, |solve, (index, constraint): (u32, _)| {
            solve.bind(format!("c{index}"), constraint)
        })
}

/// A type a part of a solution can be read as, with the id of the solved
/// kind that reads it so.
pub trait SolvedPart: Value + Contented + Sized {
    const SOLVED: KindId;

    /// The part as this type, if it is of it.
    fn of(part: Part) -> Option<Self>;
}

impl SolvedPart for i64 {
    const SOLVED: KindId = KindId("toy.solved.int");

    fn of(part: Part) -> Option<i64> {
        match part {
            Part::Int(value) => Some(value),
            Part::Flag(_) | Part::Absent | Part::Unassigned => None,
        }
    }
}

impl SolvedPart for bool {
    const SOLVED: KindId = KindId("toy.solved.flag");

    fn of(part: Part) -> Option<bool> {
        match part {
            Part::Flag(value) => Some(value),
            Part::Int(_) | Part::Absent | Part::Unassigned => None,
        }
    }
}

/// Reads the solution at "solve": absent is its answer, and a failure
/// makes it blocked by the solve. Then reads the i64 at "part" and answers
/// that part of the solution as `T`: past the end, it is absent; a part
/// left absent or unassigned answers absent or the failure `unassigned()`
/// (contract 8); and a value of the other type is a wrong type naming
/// both.
pub struct Solved<T>(PhantomData<fn() -> T>);

impl<T: SolvedPart> Kind for Solved<T> {
    type Out = T;
    const ID: KindId = T::SOLVED;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<T> {
        let solve = Ref::binding("solve");
        let solution = match cx.read::<Solution>(&solve).await {
            Outcome::Value(solution) => solution,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(_) => {
                return Produced::Deterministic(Outcome::Failure(Failure::BlockedBy { at: solve }));
            }
        };
        let index = match cx.read::<i64>(&Ref::binding("part")).await {
            Outcome::Value(index) => *index,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        Produced::Deterministic(part_as(&solution.0, index))
    }

    fn content(out: &T) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Part `index` of `parts` as `T`, as a solved kind answers it: past the
/// end, absent; an absent or unassigned part, absent or the failure
/// `unassigned()`, whatever `T` is; a value of the other type, a wrong
/// type naming both.
pub fn part_as<T: SolvedPart>(parts: &[Part], index: i64) -> Outcome<T> {
    let part = usize::try_from(index).ok().and_then(|at| parts.get(at));
    match part.copied() {
        None | Some(Part::Absent) => Outcome::Absent,
        Some(Part::Unassigned) => Outcome::Failure(unassigned()),
        Some(value @ (Part::Int(_) | Part::Flag(_))) => T::of(value).map_or_else(
            || {
                Outcome::Failure(Failure::WrongType {
                    expected: type_name::<T>(),
                    found: value.value_type_name(),
                })
            },
            Outcome::of,
        ),
    }
}

fn solved<T: SolvedPart>(solve: Binding, part: i64) -> Declaration {
    Declaration::new(Solved::<T>::ID)
        .bind("solve", solve)
        .bind("part", Binding::Constant(input_of(part)))
}

/// Part `part` of the solution `solve` names, read as an int.
pub fn solved_int(solve: Binding, part: i64) -> Declaration {
    solved::<i64>(solve, part)
}

/// Part `part` of the solution `solve` names, read as a flag.
pub fn solved_flag(solve: Binding, part: i64) -> Declaration {
    solved::<bool>(solve, part)
}

/// A builder with every toy kind of structure, the toy solve and both
/// solved kinds.
pub fn with_solve() -> Builder {
    with_structure()
        .kind::<Solve>()
        .and_then(|builder| builder.kind::<Solved<i64>>())
        .and_then(|builder| builder.kind::<Solved<bool>>())
        .expect("toy kind ids are distinct")
}

/// What a kind's read of the i64 at `name` gives it: the value, or none
/// where it reads absent; a failure makes it blocked by the ref.
pub async fn read_int(cx: &Cx, name: &str) -> Result<Option<i64>, Failure> {
    let r = Ref::binding(name);
    match cx.read::<i64>(&r).await {
        Outcome::Value(value) => Ok(Some(*value)),
        Outcome::Absent => Ok(None),
        Outcome::Failure(_) => Err(Failure::BlockedBy { at: r }),
    }
}

/// An i64 answer as a kind gives it: none is absent.
pub fn produced_int(read: Result<Option<i64>, Failure>) -> Produced<i64> {
    Produced::Deterministic(match read {
        Ok(Some(value)) => Outcome::of(value),
        Ok(None) => Outcome::Absent,
        Err(failure) => Outcome::Failure(failure),
    })
}

/// Reads the bool at "flag", then the i64 at "then" where it holds and at
/// "else" where it does not, and answers what that read gave. Absent at
/// "flag" is its answer, and a failed read makes it blocked by its ref.
pub struct Choose;

async fn chosen(cx: &Cx) -> Result<Option<i64>, Failure> {
    let flag = Ref::binding("flag");
    let holds = match cx.read::<bool>(&flag).await {
        Outcome::Value(holds) => *holds,
        Outcome::Absent => return Ok(None),
        Outcome::Failure(_) => return Err(Failure::BlockedBy { at: flag }),
    };
    read_int(cx, if holds { "then" } else { "else" }).await
}

impl Kind for Choose {
    type Out = i64;
    const ID: KindId = KindId("toy.choose");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        produced_int(chosen(cx).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// `if flag then then_ else else_`.
pub fn choose(flag: Binding, then_: Binding, else_: Binding) -> Declaration {
    Declaration::new(Choose::ID)
        .bind("flag", flag)
        .bind("then", then_)
        .bind("else", else_)
}

/// A box the toy kernel made, by the number it handed out.
#[derive(Debug, PartialEq)]
pub struct BoxHandle(pub u32);

impl Release<ToyKernel> for BoxHandle {
    fn release(self, kernel: &mut ToyKernel) {
        if let Some(point) = &kernel.holds_releases {
            point.pass();
        }
        let mut boxes = kernel.world.boxes();
        boxes.volumes.remove(&self.0);
        boxes.marked.remove(&self.0);
        boxes.note_released(Thing(self.0));
        kernel.watch.live_boxes.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A box held, witnessed in its world's record.
pub type HeldBox = Witnessed<ToyKernel, BoxHandle>;

#[derive(Debug)]
pub struct BoxShape {
    pub handle: HeldBox,
    pub volume: i64,
    pub built_on: ThreadId,
}

/// A box is its description: the handle and the thread are where it
/// lives (contract 5.4).
impl PartialEq for BoxShape {
    fn eq(&self, other: &Self) -> bool {
        self.volume == other.volume
    }
}

/// Makes a box on the toy kernel from the side length bound at "side"
/// (PRD 5.4), with the claim `DETERMINISTIC`: the toy shape claims its
/// result deterministic, and its non-deterministic mode does not, as a
/// mesher whose output may differ from run to run. Each mode is a kind of
/// its own, with one body.
pub struct ShapeIn<const DETERMINISTIC: bool>;

pub type Shape = ShapeIn<true>;
pub type NondetShape = ShapeIn<false>;

impl<const DETERMINISTIC: bool> ShapeIn<DETERMINISTIC> {
    fn claimed(outcome: Outcome<BoxShape>) -> Produced<BoxShape> {
        if DETERMINISTIC {
            Produced::Deterministic(outcome)
        } else {
            Produced::NotDeterministic(outcome)
        }
    }
}

impl<const DETERMINISTIC: bool> Kind for ShapeIn<DETERMINISTIC> {
    type Out = BoxShape;
    const ID: KindId = if DETERMINISTIC {
        KindId("toy.shape")
    } else {
        KindId("toy.shape.nondeterministic")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<BoxShape> {
        let side = match cx.read::<i64>(&Ref::binding("side")).await {
            Outcome::Value(side) => *side,
            Outcome::Failure(failure) => return Self::claimed(Outcome::Failure(failure)),
            Outcome::Absent => return Self::claimed(Outcome::Absent),
        };
        let (handle, built_on) = cx
            .exclusive(move |kernel: &mut ToyKernel, section| kernel.make_box(side, section))
            .await;
        Self::claimed(Outcome::of(BoxShape {
            handle,
            volume: side * side * side,
            built_on,
        }))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A shape whose side is the host-named input `side`.
pub fn shape(side: &str) -> Declaration {
    Declaration::new(Shape::ID).bind("side", Binding::Input(InputKey::named(side)))
}

/// The members s1 and s2 of R, each a shape of the side the input side
/// holds, side = 1: the family "two shapes of one side" of the
/// snapshot-function check.
pub fn two_shapes_of_one_side() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![named("side", 1_i64)];
    inputs.extend(root_scope(
        "R",
        members([("s1", shape("side")), ("s2", shape("side"))]),
    ));
    inputs
}

/// A shape in its non-deterministic mode whose side is the host-named
/// input `side`.
pub fn nondet_shape(side: &str) -> Declaration {
    Declaration::new(NondetShape::ID).bind("side", Binding::Input(InputKey::named(side)))
}

/// Reads the box at "shape" and measures it in a section on the toy
/// kernel: its volume as the kernel keeps it.
pub struct Measure;

impl Kind for Measure {
    type Out = i64;
    const ID: KindId = KindId("toy.measure");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let shape = match cx.read::<BoxShape>(&Ref::binding("shape")).await {
            Outcome::Value(shape) => shape,
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
        };
        let volume = cx
            .exclusive(move |kernel: &mut ToyKernel, _| kernel.measure(shape.handle.0))
            .await;
        Produced::Deterministic(Outcome::of(volume))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A measure of the box `shape` names.
pub fn measure(shape: Binding) -> Declaration {
    Declaration::new(Measure::ID).bind("shape", shape)
}

/// Kills the toy kernel in its section, once the section passes the gate
/// where the kernel is gated.
pub struct Dies;

impl Kind for Dies {
    type Out = i64;
    const ID: KindId = KindId("toy.dies");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let never = cx
            .exclusive(|kernel: &mut ToyKernel, _| -> i64 {
                kernel.pass_gate();
                kernel.die()
            })
            .await;
        Produced::Deterministic(Outcome::of(never))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

pub fn with_toys() -> Builder {
    with_cell()
        .kind::<Shape>()
        .and_then(|builder| builder.kind::<Measure>())
        .expect("toy kind ids are distinct")
}

/// How a kind is registered on a builder.
pub type Register = fn(Builder) -> Result<Builder, DuplicateKind>;

/// A way of registering a kind: as `Of<K>`, a kind in its place.
pub trait Wrap {
    type Of<K: Kind>: Kind;
}

/// Each kind registered as itself.
pub struct Plain;

impl Wrap for Plain {
    type Of<K: Kind> = K;
}

/// Every PRD toy kind built so far (PRD 5.4), with its registration: the
/// one list `with_every_kind` registers and the two-places table must
/// cover. A kind added here needs a two-places entry.
pub const TOY_KINDS: [(KindId, Register); 11] = toy_kinds::<Plain>();

/// Every PRD toy kind, each registered as `W` wraps it, under the id it
/// is registered with.
const fn toy_kinds<W: Wrap>() -> [(KindId, Register); 11] {
    [
        registered::<W::Of<Cell>>(),
        registered::<W::Of<Scope>>(),
        registered::<W::Of<Guard>>(),
        registered::<W::Of<Collection>>(),
        registered::<W::Of<Shape>>(),
        registered::<W::Of<NondetShape>>(),
        registered::<W::Of<Measure>>(),
        registered::<W::Of<Call>>(),
        registered::<W::Of<Solve>>(),
        registered::<W::Of<Solved<i64>>>(),
        registered::<W::Of<Solved<bool>>>(),
    ]
}

const fn registered<K: Kind>() -> (KindId, Register) {
    (K::ID, Builder::kind::<K>)
}

pub fn with_every_kind() -> Builder {
    with_every_kind_as::<Plain>()
}

/// Every toy kind, each registered as `W` wraps it.
pub fn with_every_kind_as<W: Wrap>() -> Builder {
    with_registered(toy_kinds::<W>().map(|(_, register)| register))
}

/// Every toy kind, but the kind under `id` registered by `register`.
pub fn with_every_kind_but(id: KindId, register: Register) -> Builder {
    with_registered(TOY_KINDS.map(|(kind, toy)| if kind == id { register } else { toy }))
}

fn with_registered(registers: impl IntoIterator<Item = Register>) -> Builder {
    registers
        .into_iter()
        .try_fold(Builder::new(), |builder, register| register(builder))
        .expect("toy kind ids are distinct")
}

/// What a test can see of the toy kernel from outside its thread.
#[derive(Clone, Default)]
pub struct Watch {
    live_boxes: Arc<AtomicUsize>,
    sides_in_order: Arc<Mutex<Vec<i64>>>,
    saw_cancelled: Arc<AtomicBool>,
    home: Arc<OnceLock<ThreadId>>,
}

impl Watch {
    pub fn live_boxes(&self) -> usize {
        self.live_boxes.load(Ordering::SeqCst)
    }

    /// The side of each box made, in the order the kernel made them.
    pub fn sides_in_order(&self) -> Vec<i64> {
        self.sides_in_order
            .lock()
            .expect("no holder panics")
            .clone()
    }

    /// Whether a section read `cancelled` as true.
    pub fn saw_cancelled(&self) -> bool {
        self.saw_cancelled.load(Ordering::SeqCst)
    }

    /// The thread the kernel runs on, once its core has made it there.
    pub fn home(&self) -> Option<ThreadId> {
        self.home.get().copied()
    }
}

/// Where a section is held until the test lets it through. A closed
/// channel counts as open, so a test that fails and drops its keeper never
/// leaves a section blocked, and dropping the core never hangs.
struct Point {
    reached: Sender<()>,
    open: Receiver<()>,
}

impl Point {
    fn pass(&self) {
        let _ = self.reached.send(());
        let _ = self.open.recv();
    }
}

struct PointKeeper {
    reached: Receiver<()>,
    open: Sender<()>,
    /// What the kernel holds at the point: a section, or a release.
    holds: &'static str,
}

impl PointKeeper {
    fn reached(&self) {
        let holds = self.holds;
        self.reached.recv().unwrap_or_else(|_| {
            panic!("the kernel's thread ended while the test expected a {holds} at its point")
        });
    }

    fn open(&self) {
        let holds = self.holds;
        self.open.send(()).unwrap_or_else(|_| {
            panic!("the kernel's thread ended while the test meant to let a {holds} through")
        });
    }
}

/// A point where the kernel holds what `holds` names.
fn point(holds: &'static str) -> (Point, PointKeeper) {
    let (reached_in, reached) = channel();
    let (open, open_out) = channel();
    (
        Point {
            reached: reached_in,
            open: open_out,
        },
        PointKeeper {
            reached,
            open,
            holds,
        },
    )
}

/// Holds each section on entry, and, if built so, again after it has sent
/// its progress note and before it reads `cancelled`.
pub struct Gate {
    entry: Point,
    after_progress: Option<Point>,
}

pub struct GateKeeper {
    entry: PointKeeper,
    after_progress: Option<PointKeeper>,
}

impl GateKeeper {
    /// Blocks until a section has reached the gate.
    pub fn entered(&self) {
        self.entry.reached();
    }

    /// Lets one section that reached the gate through.
    pub fn open(&self) {
        self.entry.open();
    }

    pub fn let_one_through(&self) {
        self.entered();
        self.open();
    }

    /// Blocks until a section has sent its progress note and is held after it.
    pub fn progressed(&self) {
        self.second_point().reached();
    }

    pub fn open_after_progress(&self) {
        self.second_point().open();
    }

    fn second_point(&self) -> &PointKeeper {
        self.after_progress
            .as_ref()
            .expect("the gate was built to hold sections after progress")
    }
}

/// Holds each release of a box at a point until the test lets it through,
/// so that the kernel is busy in it while the test looks.
pub struct ReleaseKeeper(PointKeeper);

impl ReleaseKeeper {
    /// Blocks until a release has reached the point.
    pub fn reached(&self) {
        self.0.reached();
    }

    /// Lets one release that reached the point through.
    pub fn open(&self) {
        self.0.open();
    }
}

pub struct ToyKernel {
    world: World,
    watch: Watch,
    gate: Option<Gate>,
    holds_releases: Option<Point>,
    faults: Faults,
    home: ThreadId,
}

impl Drop for ToyKernel {
    fn drop(&mut self) {
        self.world.boxes().note_torn_down(self.home);
    }
}

/// The switch of one core's toy kernel for transient faults: armed for a
/// number of faults, each spent by the section that asks for one, which
/// then fails outside the inputs. A core built without handing it out
/// never fails so, so every fresh core is disarmed.
#[derive(Clone, Default)]
pub struct Faults(Arc<AtomicUsize>);

impl Faults {
    /// Arms the switch for the next `faults` sections that ask for one.
    pub fn arm(&self, faults: usize) {
        self.0.store(faults, Ordering::SeqCst);
    }

    /// How many faults the switch is still armed for: those armed less
    /// those the sections that asked have spent.
    pub fn left(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }

    /// Spends one fault, if the switch is armed for any.
    fn spend(&self) -> bool {
        let spent = self
            .0
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            });
        spent.is_ok()
    }
}

/// Where the toy kernel keeps its boxes: every kernel made in one world
/// reaches every box made in it, and hands out handles unique in it, so a
/// core handed a shape another core made can measure it. Every kernel made
/// in one world is added in one reach, so the core lets each use the
/// others' boxes. The world keeps its boxes in its record of what happens
/// to them (`held_record`).
#[derive(Clone, Default)]
pub struct World {
    record: Record<Boxes>,
    reach: ResourceReach,
}

impl World {
    fn boxes(&self) -> Locked<'_, Boxes> {
        self.record.lock()
    }

    /// The boxes alive in the world, whichever of its kernels made them.
    pub fn live_boxes(&self) -> usize {
        self.boxes().volumes.len()
    }

    pub fn record(&self) -> Reading {
        self.record.reading()
    }

    /// Blocks until a reading of the record satisfies `done`.
    pub fn wait_until(&self, done: impl Fn(&Reading) -> bool) -> Reading {
        self.record.wait_until(done)
    }
}

#[derive(Default)]
struct Boxes {
    /// The volume of each live box, by handle.
    volumes: BTreeMap<u32, i64>,
    marked: BTreeSet<u32>,
    made: u32,
}

impl ToyKernel {
    pub fn make_box(&mut self, side: i64, section: &Section<ToyKernel>) -> (HeldBox, ThreadId) {
        if let Some(gate) = &self.gate {
            gate.entry.pass();
        }
        section.progress(side);
        if let Some(point) = self
            .gate
            .as_ref()
            .and_then(|gate| gate.after_progress.as_ref())
        {
            point.pass();
        }
        if section.cancelled() {
            self.watch.saw_cancelled.store(true, Ordering::SeqCst);
        }
        self.watch.live_boxes.fetch_add(1, Ordering::SeqCst);
        self.watch
            .sides_in_order
            .lock()
            .expect("no holder panics")
            .push(side);
        let mut boxes = self.world.boxes();
        boxes.made += 1;
        let made = boxes.made;
        boxes.volumes.insert(made, side * side * side);
        let held = section.hold(BoxHandle(made));
        let handle = boxes.note_made(Thing(made), Some(side), held);
        (handle, thread::current().id())
    }

    /// The volume of the live box `handle`.
    pub fn measure(&self, handle: u32) -> i64 {
        let volume = self.used(handle).volumes.get(&handle).copied();
        volume.expect("a held box is live")
    }

    pub fn mark(&mut self, handle: u32) {
        self.used(handle).marked.insert(handle);
    }

    pub fn is_marked(&self, handle: u32) -> bool {
        self.used(handle).marked.contains(&handle)
    }

    /// The world's boxes, locked, once the use of `handle` is noted.
    fn used(&self, handle: u32) -> Locked<'_, Boxes> {
        let mut boxes = self.world.boxes();
        boxes.note_used(Thing(handle));
        boxes
    }

    /// Notes that the kernel dies, then panics in its section, which kills
    /// it.
    pub fn die(&self) -> ! {
        self.world.boxes().note_died(self.home);
        panic!("the toy kernel dies")
    }

    /// Holds the section on the gate's entry, where the kernel is gated, as
    /// `make_box` is held.
    pub fn pass_gate(&self) {
        if let Some(gate) = &self.gate {
            gate.entry.pass();
        }
    }

    /// Whether `section` reads `cancelled` as true, which the watch then
    /// shows.
    pub fn cancelled(&self, section: &Section<ToyKernel>) -> bool {
        let cancelled = section.cancelled();
        if cancelled {
            self.watch.saw_cancelled.store(true, Ordering::SeqCst);
        }
        cancelled
    }

    /// Whether the work of this section meets a transient fault: true while
    /// the core's switch is armed, spending one fault.
    pub fn transient_fault(&self) -> bool {
        self.faults.spend()
    }
}

fn with_kernel(
    builder: Builder,
    watch: &Watch,
    world: &World,
    gate: Option<Gate>,
    holds_releases: Option<Point>,
    faults: &Faults,
) -> Core {
    let mut core = builder.build();
    let (reach, world, watch) = (world.reach, world.clone(), watch.clone());
    let faults = faults.clone();
    core.add_resource_in(&reach, move || {
        let home = thread::current().id();
        watch.home.get_or_init(|| home);
        let kernel = ToyKernel {
            world,
            watch,
            gate,
            holds_releases,
            faults,
            home,
        };
        (kernel, OutsideEngine::new("toy.kernel", "1"))
    });
    core
}

/// A core whose toy kernel, in a world of its own, makes boxes without
/// waiting.
pub fn ungated(builder: Builder, watch: &Watch) -> Core {
    ungated_in(builder, watch, &World::default())
}

/// A core whose toy kernel is in `world` and makes boxes without waiting.
pub fn ungated_in(builder: Builder, watch: &Watch, world: &World) -> Core {
    with_kernel(builder, watch, world, None, None, &Faults::default())
}

/// As `ungated_in`, and each release of a box waits at a point until the
/// keeper lets it through, so that the test, not the scheduler, orders it.
pub fn ungated_holding_releases_in(
    builder: Builder,
    watch: &Watch,
    world: &World,
) -> (Core, ReleaseKeeper) {
    let (point, keeper) = point("release");
    let core = with_kernel(builder, watch, world, None, Some(point), &Faults::default());
    (core, ReleaseKeeper(keeper))
}

/// As `ungated_in`, its kernel's switch of transient faults `faults`.
pub fn ungated_in_with_faults(
    builder: Builder,
    watch: &Watch,
    world: &World,
    faults: &Faults,
) -> Core {
    with_kernel(builder, watch, world, None, None, faults)
}

/// As `ungated`, with the switch of its kernel's transient faults,
/// disarmed.
pub fn ungated_with_faults(builder: Builder, watch: &Watch) -> (Core, Faults) {
    let faults = Faults::default();
    let core = with_kernel(builder, watch, &World::default(), None, None, &faults);
    (core, faults)
}

/// As `gated`, with the switch of its kernel's transient faults, disarmed.
/// The keeper and the switch come after the core, so they are dropped
/// first.
pub fn gated_with_faults(builder: Builder, watch: &Watch) -> (Core, GateKeeper, Faults) {
    let (entry, entry_keeper) = point("section");
    let gate = Gate {
        entry,
        after_progress: None,
    };
    let faults = Faults::default();
    let core = with_kernel(builder, watch, &World::default(), Some(gate), None, &faults);
    let keeper = GateKeeper {
        entry: entry_keeper,
        after_progress: None,
    };
    (core, keeper, faults)
}

/// A core whose toy kernel holds each section on entry. The keeper comes
/// second so that, bound as `let (core, keeper)`, it is dropped first.
pub fn gated(builder: Builder, watch: &Watch) -> (Core, GateKeeper) {
    gated_in(builder, watch, &World::default())
}

/// As `gated`, its kernel in `world`.
pub fn gated_in(builder: Builder, watch: &Watch, world: &World) -> (Core, GateKeeper) {
    let (entry, entry_keeper) = point("section");
    let gate = Gate {
        entry,
        after_progress: None,
    };
    (
        with_kernel(builder, watch, world, Some(gate), None, &Faults::default()),
        GateKeeper {
            entry: entry_keeper,
            after_progress: None,
        },
    )
}

/// Runs `core` to rest, letting each section it starts through the gate
/// `keeper` keeps, one for each `wait`, so that no `wait` is left blocked on
/// a section the gate holds.
pub fn run_through_gate(core: &mut Core, keeper: &GateKeeper) {
    let mut turn = core.turn();
    while turn != Turn::Idle {
        keeper.open();
        turn = core.wait();
    }
}

/// As `gated`, and each section is held again after its progress note.
pub fn gated_after_progress(builder: Builder, watch: &Watch) -> (Core, GateKeeper) {
    gated_after_progress_in(builder, watch, &World::default())
}

/// As `gated_after_progress`, its kernel in `world`.
pub fn gated_after_progress_in(
    builder: Builder,
    watch: &Watch,
    world: &World,
) -> (Core, GateKeeper) {
    let ((entry, entry_keeper), (after, after_keeper)) = (point("section"), point("section"));
    let gate = Gate {
        entry,
        after_progress: Some(after),
    };
    let keeper = GateKeeper {
        entry: entry_keeper,
        after_progress: Some(after_keeper),
    };
    (
        with_kernel(builder, watch, world, Some(gate), None, &Faults::default()),
        keeper,
    )
}

pub fn core() -> Core {
    Builder::new().build()
}

/// The input that declares root `name`.
pub fn root<T: Value + Contented>(name: &str, declaration: T) -> (InputKey, Input) {
    (InputKey::root(name), input_of(declaration))
}

/// The host-named input `name`.
pub fn named<T: Value + Contented>(name: &str, value: T) -> (InputKey, Input) {
    (InputKey::named(name), input_of(value))
}

/// The snapshot's setting of `limit` (contract 7.6).
pub fn limit(limit: Limit, value: u64) -> (InputKey, Input) {
    (InputKey::Limit(limit), input_of(value))
}

/// The path of root `name`.
pub fn at(name: &str) -> Path {
    Path::root(Root::named(name))
}

/// The path `steps` down from root `name`, each step named.
pub fn below(name: &str, steps: &[&str]) -> Path {
    steps
        .iter()
        .fold(at(name), |path, step| path.child(Step::named(*step)))
}

/// A demand for `paths`.
pub fn demand<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Demand {
    Demand::of(paths.into_iter().cloned())
}

/// A demand for the roots named `names`.
pub fn roots(names: &[&str]) -> Demand {
    Demand::of(names.iter().map(|name| at(name)))
}

/// A fresh request for `paths` on `snapshot`, and the events of the turn
/// it is given, which must leave nothing running.
pub fn evaluate_to_idle(
    core: &mut Core,
    snapshot: &Snapshot,
    paths: &[&Path],
) -> (Request, Vec<Event>) {
    evaluate_within(core, snapshot, paths, Budget::unlimited())
}

/// A fresh request for `paths` on `snapshot`, run until no section is
/// running (`Core::run`), and the events given meanwhile.
pub fn evaluate_to_rest(
    core: &mut Core,
    snapshot: &Snapshot,
    paths: &[&Path],
) -> (Request, Vec<Event>) {
    let request = core.evaluate(snapshot, demand(paths.iter().copied()), Budget::unlimited());
    core.run();
    (request, core.take_events())
}

/// A fresh request for `paths` on `snapshot` under `budget`, run to idle,
/// and the events of that turn.
pub fn evaluate_within(
    core: &mut Core,
    snapshot: &Snapshot,
    paths: &[&Path],
    budget: Budget,
) -> (Request, Vec<Event>) {
    let request = core.evaluate(snapshot, demand(paths.iter().copied()), budget);
    assert_eq!(core.turn(), Turn::Idle);
    (request, core.take_events())
}

/// `snapshot` with each input of `changed` set.
pub fn edited(
    snapshot: &Snapshot,
    changed: impl IntoIterator<Item = (InputKey, Input)>,
) -> Snapshot {
    snapshot.edit(changed.into_iter().map(|(key, input)| (key, Some(input))))
}

/// `inputs` with each of `changed` set, as an edit sets it.
pub fn with_changed(
    inputs: &[(InputKey, Input)],
    changed: &[(InputKey, Input)],
) -> Vec<(InputKey, Input)> {
    let mut merged: Vec<_> = inputs
        .iter()
        .filter(|(key, _)| changed.iter().all(|(set, _)| set != key))
        .cloned()
        .collect();
    merged.extend(changed.iter().cloned());
    merged
}

/// A request for `at` alone on `snapshot`, run to idle and left live for
/// the caller to end, with the i64 answer it was told.
pub fn live_i64(core: &mut Core, snapshot: &Snapshot, at: &Path) -> (Request, Answer<i64>) {
    let request = core.evaluate(snapshot, demand([at]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);
    let answer = the_answer(&core.take_events(), &request, at);
    (request, answer.downcast())
}

/// A request for `at` alone on `snapshot`, run to rest (`Core::run`) and
/// left live for the caller to end, with the i64 answer it was told.
pub fn rested_i64(core: &mut Core, snapshot: &Snapshot, at: &Path) -> (Request, Answer<i64>) {
    let (request, events) = evaluate_to_rest(core, snapshot, &[at]);
    let answer = the_answer(&events, &request, at);
    (request, answer.downcast())
}

/// The i64 told to `request` at each of `paths`, in order, each told
/// once. Found through one map of what was told, so that reading N answers
/// costs no more than N lookups.
pub fn told_i64(events: &[Event], request: &Request, paths: &[Path]) -> Vec<i64> {
    let mut told: BTreeMap<Path, Vec<Answer<Erased>>> = BTreeMap::new();
    for (path, answer) in answers(events, request.id()) {
        told.entry(path).or_default().push(answer);
    }
    paths
        .iter()
        .map(|path| match told.remove(path).as_deref() {
            Some([answer]) => value_of::<i64>(answer.clone()),
            other => panic!("one answer at {path:?}, not {other:?}"),
        })
        .collect()
}

/// The i64 answers a fresh core built by `builder` gives at `paths` on a
/// snapshot of `inputs`.
pub fn fresh_i64(builder: Builder, inputs: Vec<(InputKey, Input)>, paths: &[Path]) -> Vec<i64> {
    let mut fresh = builder.build();
    let snapshot = fresh.snapshot(inputs);
    let demanded: Vec<&Path> = paths.iter().collect();
    let (request, events) = evaluate_to_idle(&mut fresh, &snapshot, &demanded);
    told_i64(&events, &request, paths)
}

/// How many paths a fresh core built by `builder` resolves answering
/// `paths` on a snapshot of `inputs`.
pub fn fresh_resolved(builder: Builder, inputs: Vec<(InputKey, Input)>, paths: &[Path]) -> u64 {
    let mut fresh = builder.build();
    let snapshot = fresh.snapshot(inputs);
    let demanded: Vec<&Path> = paths.iter().collect();
    answers_to(&mut fresh, &snapshot, &demanded);
    fresh.counters().paths_resolved()
}

/// The i64 answers a fresh core built by `builder`, on an ungated toy
/// kernel, gives at `paths` on a snapshot of `inputs`, and how many paths
/// it resolved.
pub fn fresh_on_kernel(
    builder: Builder,
    inputs: Vec<(InputKey, Input)>,
    paths: &[Path],
) -> (Vec<i64>, u64) {
    let mut fresh = ungated(builder, &Watch::default());
    let snapshot = fresh.snapshot(inputs);
    let request = fresh.evaluate(&snapshot, demand(paths), Budget::unlimited());
    fresh.run();
    let told = told_i64(&fresh.take_events(), &request, paths);
    fresh.end(request);
    fresh.drain();
    (told, fresh.counters().paths_resolved())
}

/// Every disagreement the debug mode found among `events`.
pub fn disagreements(events: &[Event]) -> Vec<&Event> {
    let disagreed = |event: &&Event| matches!(event, Event::Disagreed { .. });
    events.iter().filter(disagreed).collect()
}

/// An answer of an i64 or a toy solution, rendered so that two cores'
/// answers compare.
#[derive(Debug, Clone, PartialEq)]
pub enum Got {
    Int(i64),
    Solved(Vec<Part>),
    Absent,
    Failed(Failure),
    Pending(OutsideFailure),
}

impl Got {
    /// A solution of one int, `value`.
    pub fn solution(value: i64) -> Got {
        Got::Solved(vec![Part::Int(value)])
    }
}

/// `answer` rendered as a `Got`.
pub fn got(answer: Answer<Erased>) -> Got {
    let value = match answer {
        Answer::Pending { failure, .. } => return Got::Pending(failure),
        Answer::Intermediate(outcome) => panic!("a final or pending answer, not {outcome:?}"),
        Answer::Final(Outcome::Absent) => return Got::Absent,
        Answer::Final(Outcome::Failure(failure)) => return Got::Failed(failure),
        Answer::Final(value) => value,
    };
    if let Outcome::Value(int) = value.clone().downcast::<i64>() {
        return Got::Int(*int);
    }
    match value.downcast::<Solution>() {
        Outcome::Value(solution) => Got::Solved(solution.0.clone()),
        other => panic!("an int or a solution, not {other:?}"),
    }
}

/// The counters G1 asserts on (contract 11), at one moment or between
/// two: the body runs of each kind counted, store lookups, index entries
/// touched, paths resolved and sections started. The bookkeeping steps
/// are not among them: only the bench's bounds read those
/// (`adverse_designs::bench::Cost`). Beside the body runs, the bodies of
/// each kind counted that were dropped for want of a demanded path
/// (`Counters::bodies_dropped_for_want_of_a_demanded_path`), which the
/// run checks excuse and G1 does not read; and the two counters of
/// contract 2.4 that say what became of a body a confirmation started for
/// a node no demanded path waited on (`Counters::cheap_parts_run_twice`,
/// `Counters::cheap_parts_nobody_came_for`), counted once the matter is
/// settled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    runs: BTreeMap<KindId, u64>,
    set_aside: BTreeMap<KindId, u64>,
    pub lookups: u64,
    pub touched: u64,
    pub resolved: u64,
    pub sections: u64,
    pub run_twice: u64,
    pub nobody_came_for: u64,
}

impl Work {
    /// What `core` has done so far, counting the body runs of `kinds`.
    pub fn of(core: &Core, kinds: &[KindId]) -> Self {
        let counters = core.counters();
        Self {
            runs: kinds
                .iter()
                .map(|kind| (*kind, counters.body_runs(*kind)))
                .collect(),
            set_aside: kinds
                .iter()
                .map(|kind| {
                    let dropped = counters.bodies_dropped_for_want_of_a_demanded_path(*kind);
                    (*kind, dropped)
                })
                .collect(),
            lookups: counters.store_lookups(),
            touched: counters.index_entries_touched(),
            resolved: counters.paths_resolved(),
            sections: counters.sections(),
            run_twice: counters.cheap_parts_run_twice(),
            nobody_came_for: counters.cheap_parts_nobody_came_for(),
        }
    }

    /// The work done since `before`, which counted the same kinds.
    pub fn since(&self, before: &Work) -> Work {
        let runs = self
            .runs
            .iter()
            .map(|(kind, runs)| (*kind, runs - before.runs_of(*kind)))
            .collect();
        let set_aside = self
            .set_aside
            .iter()
            .map(|(kind, dropped)| (*kind, dropped - before.set_aside_of(*kind)))
            .collect();
        Work {
            runs,
            set_aside,
            lookups: self.lookups - before.lookups,
            touched: self.touched - before.touched,
            resolved: self.resolved - before.resolved,
            sections: self.sections - before.sections,
            run_twice: self.run_twice - before.run_twice,
            nobody_came_for: self.nobody_came_for - before.nobody_came_for,
        }
    }

    /// The body runs of `kind`, one of the kinds counted.
    pub fn runs_of(&self, kind: KindId) -> u64 {
        let runs = self.runs.get(&kind).copied();
        runs.unwrap_or_else(|| panic!("{kind:?} is not among the kinds counted"))
    }

    /// The bodies of `kind`, one of the kinds counted, dropped for want of
    /// a demanded path.
    pub fn set_aside_of(&self, kind: KindId) -> u64 {
        let dropped = self.set_aside.get(&kind).copied();
        dropped.unwrap_or_else(|| panic!("{kind:?} is not among the kinds counted"))
    }

    /// The body runs of every kind counted.
    pub fn runs(&self) -> u64 {
        self.runs.values().sum()
    }

    /// The bodies of every kind counted dropped for want of a demanded
    /// path: the instant count.
    pub fn set_aside(&self) -> u64 {
        self.set_aside.values().sum()
    }

    /// No work but `set_aside` bodies of `kind` dropped for want of a
    /// demanded path, for a check's own unit tests.
    pub fn set_aside_alone(kind: KindId, set_aside: u64) -> Work {
        Work {
            set_aside: BTreeMap::from([(kind, set_aside)]),
            ..Work::default()
        }
    }
}

/// How many results of each kind a core's store holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filed {
    by_kind: BTreeMap<KindId, u64>,
}

impl Filed {
    /// What `core`'s store holds now; the core is left as it was.
    pub fn in_store(core: &Core) -> Filed {
        let mut by_kind = BTreeMap::new();
        let _ = core.selected_store(|result| {
            *by_kind.entry(result.kind()).or_default() += 1;
            false
        });
        Filed { by_kind }
    }

    /// The results of `kind`; none where the store holds none.
    pub fn of(&self, kind: KindId) -> u64 {
        self.by_kind.get(&kind).copied().unwrap_or(0)
    }

    /// These results and `more`, kind by kind.
    pub fn and(&self, more: &Filed) -> Filed {
        let mut by_kind = self.by_kind.clone();
        for (kind, count) in &more.by_kind {
            *by_kind.entry(*kind).or_default() += count;
        }
        Filed { by_kind }
    }

    /// What `before` held of each kind that these results no longer do.
    pub fn gone_since(&self, before: &Filed) -> Filed {
        let gone = before.by_kind.iter().map(|(kind, count)| {
            let gone = count.saturating_sub(self.of(*kind));
            (*kind, gone)
        });
        Filed {
            by_kind: gone.filter(|(_, gone)| *gone > 0).collect(),
        }
    }
}

/// A copy of `core`'s store to build another core on: every result but
/// the toy shapes, whose boxes live in `core`'s own kernel.
pub fn store_without_shapes(core: &Core) -> Store {
    core.selected_store(|result| result.kind() != Shape::ID)
}

/// The sizes of model G1 is asserted at.
pub const SIZES: [usize; 3] = [100, 1000, 10_000];

/// Each of `works`, one at each of `sizes`, but the first, compared with
/// the first by `part`: the part must not grow with N.
pub fn assert_same_at_every_size(
    sizes: &[usize],
    works: &[Work],
    part: fn(&Work) -> u64,
    what: &str,
) {
    let at_each: Vec<_> = works.iter().map(part).collect();
    assert_same_figure(sizes, &at_each, what);
}

/// The figure `at_each`, one at each of `sizes`, must be the same at
/// every size: it must not grow with N.
pub fn assert_same_figure<S: Debug>(sizes: &[S], at_each: &[u64], what: &str) {
    assert!(
        at_each.iter().all(|at| *at == at_each[0]),
        "{what} grows with N: {at_each:?} at N = {sizes:?}"
    );
}

/// The work of the first request on S2 demanding `demand`, on a core
/// built by `builder` that first answered `demand` on S1, counting the
/// body runs of `kinds`; and the answer that request was told at each path
/// of `demand`, in order. S1 is the snapshot of `inputs` with the input
/// "unrelated", which they must leave unread, set to 1; S2 is S1 with it
/// set to 2. With `keep`, S1's request is still live when S2's is made, so
/// S2 inherits what is kept; otherwise it was ended first, and S2 inherits
/// nothing. Both ways the store holds what S1's request filed.
pub fn after_an_unrelated_edit(
    builder: Builder,
    mut inputs: Vec<(InputKey, Input)>,
    kinds: &[KindId],
    demand: &[Path],
    keep: bool,
) -> (Work, Vec<Answer<Erased>>) {
    let mut core = builder.build();
    let demanded: Vec<&Path> = demand.iter().collect();
    inputs.push(named("unrelated", 1_i64));
    let s1 = core.snapshot(inputs);
    let (first, _) = evaluate_to_idle(&mut core, &s1, &demanded);
    let first = if keep {
        Some(first)
    } else {
        core.end(first);
        None
    };
    let before = Work::of(&core, kinds);
    let s2 = edited(&s1, [named("unrelated", 2_i64)]);
    let (second, events) = evaluate_to_idle(&mut core, &s2, &demanded);
    let work = Work::of(&core, kinds).since(&before);
    let told = demand
        .iter()
        .map(|path| answer_at(&events, &second, path))
        .collect();
    core.end(second);
    if let Some(first) = first {
        core.end(first);
    }
    (work, told)
}

/// The body runs of the toy solve, and the answer told at `solve`, on S2
/// of `after_an_unrelated_edit` of `inputs` with every toy kind, S1's
/// request ended first: none where S1 filed the solve and S2 found it.
pub fn solve_after_an_unrelated_edit(
    inputs: Vec<(InputKey, Input)>,
    solve: &Path,
) -> (u64, Answer<Erased>) {
    let demand = [solve.clone()];
    let (work, mut told) =
        after_an_unrelated_edit(with_every_kind(), inputs, &[Solve::ID], &demand, false);
    (work.runs_of(Solve::ID), told.remove(0))
}

/// The problem of one int unknown, tried at each of `values` in order,
/// with `constraints` constraints.
pub fn ints(values: impl IntoIterator<Item = i64>, constraints: u64) -> Problem {
    problem(
        values.into_iter().map(|value| vec![Part::Int(value)]),
        constraints,
    )
}

/// The answer at `at` to a fresh request for it alone on `snapshot`.
pub fn answer_alone(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Answer<Erased> {
    let (request, events) = evaluate_to_idle(core, snapshot, &[at]);
    the_answer(&events, &request, at)
}

/// The answer at `at` to a fresh request for it alone on `snapshot`, the
/// request ended once at rest.
pub fn answer_alone_and_end(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Answer<Erased> {
    let (request, events) = evaluate_to_idle(core, snapshot, &[at]);
    let answer = the_answer(&events, &request, at);
    core.end(request);
    answer
}

/// The answers to a fresh request for `paths` on `snapshot`, one for each
/// path in order.
pub fn answers_to(core: &mut Core, snapshot: &Snapshot, paths: &[&Path]) -> Vec<Answer<Erased>> {
    let (request, events) = evaluate_to_idle(core, snapshot, paths);
    paths
        .iter()
        .map(|path| answer_at(&events, &request, path))
        .collect()
}

/// The errors among `events` that ended `request`.
pub fn endings(events: &[Event], request: RequestId) -> Vec<RequestError> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Ended {
                request: to, error, ..
            } if *to == request => Some(error.clone()),
            _ => None,
        })
        .collect()
}

/// Every final or pending answer among `events` that went to `request`, in
/// the order given: what the request was told for good at each path. An
/// intermediate answer told before one is left out.
pub fn answers(events: &[Event], request: RequestId) -> Vec<(Path, Answer<Erased>)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Answered {
                answer: Answer::Intermediate(_),
                ..
            } => None,
            Event::Answered {
                request: to,
                path,
                answer,
                ..
            } if *to == request => Some((path.clone(), answer.clone())),
            _ => None,
        })
        .collect()
}

/// Every intermediate answer among `events` that went to `request`, in the
/// order given, with the outcome it showed.
pub fn intermediates(events: &[Event], request: RequestId) -> Vec<(Path, Outcome<Erased>)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Answered {
                request: to,
                path,
                answer: Answer::Intermediate(outcome),
                ..
            } if *to == request => Some((path.clone(), outcome.clone())),
            _ => None,
        })
        .collect()
}

/// Every progress note among `events` that went to `request`, in order.
pub fn notes(events: &[Event], request: RequestId) -> Vec<(Path, Arc<dyn Any + Send + Sync>)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Progress {
                request: to,
                path,
                note,
                ..
            } if *to == request => Some((path.clone(), Arc::clone(note))),
            _ => None,
        })
        .collect()
}

/// The one answer `request` received, which must be for `at`.
pub fn the_answer(events: &[Event], request: &Request, at: &Path) -> Answer<Erased> {
    let mut answers = answers(events, request.id());
    assert_eq!(answers.len(), 1, "one answer to the request: {answers:?}");
    let (path, answer) = answers.remove(0);
    assert_eq!(path, *at);
    answer
}

/// The one answer `request` received for `at`, among others.
pub fn answer_at(events: &[Event], request: &Request, at: &Path) -> Answer<Erased> {
    let mut answers: Vec<_> = answers(events, request.id())
        .into_iter()
        .filter(|(path, _)| path == at)
        .collect();
    assert_eq!(answers.len(), 1, "one answer for {at:?}: {answers:?}");
    answers.remove(0).1
}

/// The value of the one answer `request` received, for `at`.
pub fn the_value<T: Value + Debug>(events: &[Event], request: &Request, at: &Path) -> Arc<T> {
    match the_answer(events, request, at).downcast::<T>() {
        Answer::Final(Outcome::Value(value)) => value,
        other => panic!("expected a value of {}, got {other:?}", type_name::<T>()),
    }
}

/// The value of `answer`, which must be a final value of `T`.
pub fn value_of<T: Value + Clone + Debug>(answer: Answer<Erased>) -> T {
    match answer.downcast::<T>() {
        Answer::Final(Outcome::Value(value)) => (*value).clone(),
        other => panic!("expected a final value, got {other:?}"),
    }
}

/// The path of member `name` of root scope "root".
pub fn member(name: &str) -> Path {
    below("root", &[name])
}

/// A binding to the i64 `value`, held in the declaration itself.
pub fn constant(value: i64) -> Binding {
    Binding::Constant(input_of(value))
}

/// The i64 `value`, as an outcome a view supposes.
pub fn supposed(value: i64) -> Outcome<Input> {
    Outcome::of(input_of(value))
}

/// The failure a final answer holds.
pub fn failed(answer: Answer<Erased>) -> Failure {
    match answer {
        Answer::Final(Outcome::Failure(failure)) => failure,
        other => panic!("expected a final failure, got {other:?}"),
    }
}

/// The failure outside the inputs a pending answer carries.
pub fn pending(answer: Answer<Erased>) -> OutsideFailure {
    match answer {
        Answer::Pending { failure, .. } => failure,
        other => panic!("expected a pending answer, got {other:?}"),
    }
}
