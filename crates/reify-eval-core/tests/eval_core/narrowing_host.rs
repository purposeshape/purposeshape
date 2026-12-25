//! The host and the design that the narrowed-demand tests share
//! (`narrowing`, `narrowing_timing`, `fingerprint`): two totals over N
//! readers each, a source holding a live request for both, and siblings
//! of it, each a first request for less; a solve under a declaring run,
//! whose view opener back-reads what a narrowed demand lets go; with the
//! kinds those tests build their cores of, and what a fresh core answers. It holds no test, so no
//! test file imports from a test file.

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Event, Failure, Hash128, Input, InputKey, Kind,
    KindId, Path, Produced, Ref, Request, Snapshot, Step,
};

use crate::toy::{self, Contented, Got, Members, Part, got};

/// Reads the i64 at "u", then its run declares the toy cell "c" over the
/// constant twice u, and the toy scope "i" over the input "i.members",
/// whose binding "c" names c. It answers zero whatever its children
/// answer, so its answer stays the same while the children its run
/// declared do not (the declarer of inherited_view_openers.rs).
pub(crate) struct Declarer;

async fn declaring(cx: &Cx) -> Result<Option<i64>, Failure> {
    let Some(u) = toy::read_int(cx, "u").await? else {
        return Ok(None);
    };
    let c = toy::cell_over([toy::constant(2 * u)]);
    let _ = cx.child::<i64>(Step::named("c"), c).await;
    let i = toy::scope("i.members").bind("c", toy::sibling(&["c"]));
    let _ = cx.child::<Members>(Step::named("i"), i).await;
    Ok(Some(0))
}

impl Kind for Declarer {
    type Out = i64;
    const ID: KindId = KindId("narrowing.declarer");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        toy::produced_int(declaring(cx).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Every toy kind and this module's, in the debug mode.
pub(crate) fn builder() -> Builder {
    toy::with_every_kind()
        .kind::<Declarer>()
        .expect("the kinds of this module have ids of their own")
        .debug_mode()
}

/// Root's member e, a `Declarer` over the input "u", and the scope i its
/// run declares: a toy solve owning x, trying 0 to 10, solved in x, whose
/// one constraint is k = x + r - 10, r being the cell over i's binding
/// "c", which names e/c (inherited_view_openers.rs's
/// `under_a_run_declared_child`, i declared by e's run). The solve's
/// trials rest on r, and through it on the children e's run declared,
/// which they read back beside e itself: e's run declared the way down to
/// the solve, so neither read keeps e.
pub(crate) fn under_a_declaring_run(u: i64) -> Vec<(InputKey, Input)> {
    let e = Declaration::new(Declarer::ID).bind("u", toy::input("u"));
    let [members, root] = toy::root_scope("root", toy::members([("e", e)]));
    let i_members = toy::members([
        (
            "solve",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["x"])],
                [toy::sibling(&["k"])],
            ),
        ),
        ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
        ("r", toy::cell_over([Binding::Passed(Ref::binding("c"))])),
        (
            "k",
            toy::cell_over([
                toy::sibling(&["x"]),
                toy::sibling(&["r"]),
                toy::constant(-10),
            ]),
        ),
    ]);
    let candidates = (0..=10).map(|value| vec![Part::Int(value)]);
    vec![
        members,
        root,
        toy::named("i.members", i_members),
        toy::named("u", u),
        toy::named("problem", toy::problem(candidates, 1)),
    ]
}

/// What `paths` are told on a fresh core on a snapshot of `inputs`.
pub(crate) fn fresh(inputs: &[(InputKey, Input)], paths: &[&Path]) -> Vec<Got> {
    let mut core = builder().build();
    let snapshot = core.snapshot(inputs.iter().cloned());
    toy::answers_to(&mut core, &snapshot, paths)
        .into_iter()
        .map(got)
        .collect()
}

/// The path of R's member `name`.
pub(crate) fn r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// R's members: the totals A and B, A over the n readers x_i and B over
/// the n readers y_i, each reader a cell over an input of its own; C, a
/// cell over an input of its own that nothing reads; and the input
/// "unused", which no member reads, at 0.
pub(crate) fn two_totals(n: u64) -> Vec<(InputKey, Input)> {
    let c = toy::cell_over([toy::input("c.in")]);
    let mut members = vec![(Step::named("C"), c)];
    let mut inputs = vec![toy::named("unused", 0_i64), toy::named("c.in", 9999_i64)];
    for (total, prefix) in [("A", "x"), ("B", "y")] {
        for i in 0..n {
            let input = format!("{prefix}.in{i}");
            let cell = toy::cell_over([toy::input(&input)]);
            members.push((Step::named(format!("{prefix}{i}")), cell));
            inputs.push(toy::named(&input, i64::try_from(i).expect("small")));
        }
        let readers = (0..n).map(|i| toy::sibling(&[&format!("{prefix}{i}")]));
        members.push((Step::named(total), toy::cell_over(readers)));
    }
    inputs.extend(toy::root_scope("R", Members(members.into_iter().collect())));
    inputs
}

/// R's members: the readers w_i, i < `n`, each a cell over the input "g"
/// and an input of its own, w.in_i = i; and the input "unused", which no
/// member reads, at 0. An edit of "g" makes every reader dirty.
pub(crate) fn readers_of_one_input(n: u64) -> Vec<(InputKey, Input)> {
    let mut members = Vec::new();
    let mut inputs = vec![toy::named("unused", 0_i64), toy::named("g", 30_i64)];
    for i in 0..n {
        let input = format!("w.in{i}");
        let cell = toy::cell_over([toy::input("g"), toy::input(&input)]);
        members.push((Step::named(format!("w{i}")), cell));
        inputs.push(toy::named(&input, i64::try_from(i).expect("small")));
    }
    inputs.extend(toy::root_scope("R", Members(members.into_iter().collect())));
    inputs
}

/// What a first request cost: index entries touched and bookkeeping
/// steps, from its opening until it came to rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cost {
    pub touched: u64,
    pub bookkeeping: u64,
}

/// A host of two totals over `n` readers each (`two_totals`), on a core
/// in the debug mode: the source S, with a live request for A and B run
/// to rest, and the edits made from it so far.
pub(crate) struct Host {
    pub core: Core,
    pub inputs: Vec<(InputKey, Input)>,
    pub source: Snapshot,
    pub live: Request,
    edits: i64,
}

impl Host {
    pub fn new(n: u64) -> Self {
        let inputs = two_totals(n);
        let mut core = builder().build();
        let source = core.snapshot(inputs.iter().cloned());
        let (live, events) = toy::evaluate_to_rest(&mut core, &source, &[&r("A"), &r("B")]);
        no_disagreement(&events);
        Host {
            core,
            inputs,
            source,
            live,
            edits: 0,
        }
    }

    /// A sibling: S with the unused input set anew, a first request on it
    /// for `paths` opened, run to rest and ended, and the sibling let go.
    /// Its answers are a fresh core's and no answer disagrees with the
    /// debug mode's re-derivation. What it cost.
    pub fn sibling(&mut self, paths: &[Path]) -> Cost {
        self.edits += 1;
        let changed = [toy::named("unused", self.edits)];
        let sibling = toy::edited(&self.source, changed.iter().cloned());
        let refs: Vec<&Path> = paths.iter().collect();
        let before = self.cost();
        let (request, events) = toy::evaluate_to_rest(&mut self.core, &sibling, &refs);
        let cost = self.cost().since(before);
        no_disagreement(&events);
        let told: Vec<Got> = refs
            .iter()
            .map(|path| got(toy::answer_at(&events, &request, path)))
            .collect();
        self.core.end(request);
        let inputs = toy::with_changed(&self.inputs, &changed);
        assert_eq!(
            told,
            fresh(&inputs, &refs),
            "a sibling's answers are a fresh core's"
        );
        cost
    }

    /// A write to S that keeps what it keeps alike: a request on S for C,
    /// a cell over an input of its own that nothing else reads, run to
    /// rest and ended, so that S's kept set gains C and loses it again.
    pub fn write_to_source(&mut self) {
        let c = r("C");
        let (request, events) = toy::evaluate_to_rest(&mut self.core, &self.source, &[&c]);
        no_disagreement(&events);
        self.core.end(request);
    }

    fn cost(&self) -> Cost {
        Cost::of(&self.core)
    }
}

impl Cost {
    /// The index entries `core` has touched and the bookkeeping steps it
    /// has taken so far.
    pub(crate) fn of(core: &Core) -> Cost {
        let counters = core.counters();
        Cost {
            touched: counters.index_entries_touched(),
            bookkeeping: counters.bookkeeping_steps(),
        }
    }

    /// What was counted since `before`.
    pub(crate) fn since(self, before: Cost) -> Cost {
        Cost {
            touched: self.touched - before.touched,
            bookkeeping: self.bookkeeping - before.bookkeeping,
        }
    }
}

/// No event of `events` is a disagreement of the debug mode.
pub(crate) fn no_disagreement(events: &[Event]) {
    let disagreed: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Disagreed { .. }))
        .collect();
    assert!(disagreed.is_empty(), "{disagreed:?}");
}
