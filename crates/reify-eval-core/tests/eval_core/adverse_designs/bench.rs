//! The harness of the adverse designs. A design has two snapshots: S1
//! evaluates its requests and leaves them live; S2 is S1 edited, and every
//! count is S2's (the protocol the designs file's figures came from). Each
//! answer told to S2's request is compared with a fresh core's before any
//! count is asserted. A count is then held to an expectation: the bound
//! the tree meets, or the figure main shows pinned with the task that owns
//! it (PRD decision D11).

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::{Binding, Builder, Core, Declaration, Event, Input, InputKey, Kind, KindId};
use reify_eval_core::{Path, Request, Step};

use super::kinds;
use crate::tally::Tallied;
use crate::toy::{self, Cell, Got, Members, Scope, Work};

/// One design at one size. S1 is the snapshot of `inputs`; each of
/// `first` is a request S1 makes, in order, run to rest and left live. S2
/// is S1 with `changed`, and `second` is what S2's request demands.
pub struct Design {
    pub inputs: Vec<(InputKey, Input)>,
    pub first: Vec<Vec<Path>>,
    pub changed: Vec<(InputKey, Input)>,
    pub second: Vec<Path>,
}

/// What adds a sectioned kind's tally to a core, and gives what reads it.
pub type AddTally = fn(&mut Core) -> Tallied;

/// How a core for a design is built: the kinds `builder` registers, and a
/// tally for each sectioned kind of `tallied`, added by its function. The
/// body runs of `counted` are counted.
#[derive(Clone, Copy)]
pub struct Kinds {
    pub builder: fn() -> Builder,
    pub tallied: &'static [(KindId, AddTally)],
    pub counted: &'static [KindId],
}

impl Kinds {
    /// Cells and scopes alone: nothing costly.
    pub const CELLS: Kinds = Kinds {
        builder: toy::with_scope,
        tallied: &[],
        counted: &[Cell::ID, Scope::ID],
    };

    /// Cells, scopes, calls and the bench's own kinds, with a tally for
    /// each sectioned one.
    pub const BENCH: Kinds = Kinds {
        builder: kinds::builder,
        tallied: &kinds::TALLIED,
        counted: &kinds::COUNTED,
    };

    /// A core of these kinds, and what reads each of its tallies.
    pub fn core(&self) -> (Core, Vec<(KindId, Tallied)>) {
        let mut core = (self.builder)().build();
        let tallies = self.tallied.iter();
        let tallies = tallies.map(|(kind, add)| (*kind, add(&mut core))).collect();
        (core, tallies)
    }
}

/// A size: N alone, or a pair such as (N, M); each test's doc comment
/// names its parameters.
#[derive(Clone, Copy)]
pub struct Point {
    pub n: u64,
    second: Option<u64>,
}

impl Point {
    /// The second parameter of a pair.
    pub fn m(self) -> u64 {
        self.second.expect("a point of two parameters")
    }
}

impl fmt::Debug for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.second {
            None => write!(f, "{}", self.n),
            Some(m) => write!(f, "({}, {m})", self.n),
        }
    }
}

/// The point N alone.
pub const fn at(n: u64) -> Point {
    Point { n, second: None }
}

/// The point (N, M).
pub const fn pair(n: u64, m: u64) -> Point {
    Point { n, second: Some(m) }
}

/// The sizes most designs run at, a factor of ten apart: the designs
/// file's 100 / 1,000 / 10,000 lowered tenfold, so that no test takes much
/// more than ten seconds alone in the dev profile.
pub const SIZES: [Point; 3] = [at(10), at(100), at(1000)];

/// What S2 cost: the work since S1 came to rest, and the sections run on
/// each tally since then.
#[derive(Debug)]
pub struct Cost {
    pub work: Work,
    tallies: BTreeMap<KindId, u64>,
}

impl Cost {
    /// The sections run on `kind`'s tally, one of the kinds tallied.
    pub fn tally(&self, kind: KindId) -> u64 {
        let tally = self.tallies.get(&kind).copied();
        tally.unwrap_or_else(|| panic!("{kind:?} has no tally on this core"))
    }
}

/// Index entries touched for S2.
pub fn touched(cost: &Cost) -> u64 {
    cost.work.touched
}

/// Sections started for S2.
pub fn sections(cost: &Cost) -> u64 {
    cost.work.sections
}

/// Store lookups for S2.
pub fn lookups(cost: &Cost) -> u64 {
    cost.work.lookups
}

/// `paths`, borrowed.
pub fn refs(paths: &[Path]) -> Vec<&Path> {
    paths.iter().collect()
}

/// The answer told to `request` at each of `paths`, in order, each told
/// once, rendered by `toy::got`. Found through one map of what was told,
/// so that reading N answers costs no more than N lookups.
pub fn told(events: &[Event], request: &Request, paths: &[Path]) -> Vec<Got> {
    let mut told: BTreeMap<Path, Vec<Got>> = BTreeMap::new();
    for (path, answer) in toy::answers(events, request.id()) {
        told.entry(path).or_default().push(toy::got(answer));
    }
    paths
        .iter()
        .map(|path| match told.remove(path).as_deref() {
            Some([answer]) => answer.clone(),
            other => panic!("one answer at {path:?}, not {other:?}"),
        })
        .collect()
}

/// What a fresh core of `kinds` tells at `paths` on a snapshot of
/// `inputs`, its request run to rest.
pub fn fresh_at(kinds: &Kinds, inputs: Vec<(InputKey, Input)>, paths: &[Path]) -> Vec<Got> {
    let (mut core, _) = kinds.core();
    let snapshot = core.snapshot(inputs);
    let (request, events) = toy::evaluate_to_rest(&mut core, &snapshot, &refs(paths));
    let told = told(&events, &request, paths);
    core.end(request);
    told
}

/// What a fresh core of `kinds` tells at S2's demand on a snapshot of S1's
/// inputs with the edit made.
fn fresh(kinds: &Kinds, design: &Design) -> Vec<Got> {
    let inputs = toy::with_changed(&design.inputs, &design.changed);
    fresh_at(kinds, inputs, &design.second)
}

/// Every answer `told` at `paths` is the one `fresh` holds for that path,
/// at `point`.
pub fn assert_as_fresh(point: Point, paths: &[Path], told: &[Got], fresh: &[Got]) {
    let differing =
        (paths.iter().zip(told.iter().zip(fresh))).find(|(_, (told, fresh))| told != fresh);
    assert!(
        differing.is_none(),
        "every answer told is a fresh core's, at {point:?}: (path, (told, fresh)) {differing:?}"
    );
}

/// `design` at `point`, measured on a core of `kinds`: S1's requests run to
/// rest and left live, then S2's request to rest; the cost is S2's. Every
/// answer told to S2's request must be a fresh core's.
pub fn measure(kinds: &Kinds, point: Point, design: &Design) -> Cost {
    let (mut core, tallies) = kinds.core();
    let s1 = core.snapshot(design.inputs.clone());
    let kept: Vec<Request> = (design.first.iter())
        .map(|paths| toy::evaluate_to_rest(&mut core, &s1, &refs(paths)).0)
        .collect();
    let before = Work::of(&core, kinds.counted);
    let tallied: Vec<u64> = tallies.iter().map(|(_, tally)| tally.sections()).collect();
    let s2 = toy::edited(&s1, design.changed.iter().cloned());
    let (request, events) = toy::evaluate_to_rest(&mut core, &s2, &refs(&design.second));
    let work = Work::of(&core, kinds.counted).since(&before);
    let tallies = (tallies.iter().zip(tallied))
        .map(|((kind, tally), before)| (*kind, tally.sections() - before))
        .collect();
    let told = told(&events, &request, &design.second);
    core.end(request);
    kept.into_iter().for_each(|request| core.end(request));
    assert_as_fresh(point, &design.second, &told, &fresh(kinds, design));
    Cost { work, tallies }
}

/// A design measured at each of its points.
pub struct Measured {
    points: Vec<Point>,
    costs: Vec<Cost>,
}

/// The design `design` gives at each of `points`, measured on a core of
/// `kinds`, its answers a fresh core's at every point.
pub fn measured(kinds: &Kinds, points: &[Point], design: impl Fn(Point) -> Design) -> Measured {
    let costs = (points.iter())
        .map(|point| measure(kinds, *point, &design(*point)))
        .collect();
    Measured {
        points: points.to_vec(),
        costs,
    }
}

/// `design` at each of `points`, measured on the bench's own core
/// (`Kinds::BENCH`).
pub fn on_bench(points: &[Point], design: impl Fn(Point) -> Design) -> Measured {
    measured(&Kinds::BENCH, points, design)
}

/// One costly run.
pub const ONCE: Growth = growth("1", |_| 1);

/// What γ brings a costly count to where no later column of the designs
/// file gives a figure for it: it re-pins what main shows.
pub const GAMMA_REPINS: &str = "as main shows; γ re-pins";

/// The sections started, and the sections on the tally of `kind`, the
/// costly kind, where main runs the costly part `runs` times: both pinned
/// as main shows them to `owner`, which brings them to `then`.
pub fn costly_runs(
    measured: &Measured,
    kind: KindId,
    runs: Growth,
    owner: Owner,
    then: &'static str,
) {
    let pinned = Expect::Pinned {
        shown: Figure::Is(runs),
        owner,
        then,
    };
    measured.expect("sections started", sections, pinned);
    let tally = |cost: &Cost| cost.tally(kind);
    measured.expect("sections of the costly kind", tally, pinned);
}

impl Measured {
    /// The count `what`, read from each cost by `count`, holds `expect`.
    pub fn expect(&self, what: &str, count: impl Fn(&Cost) -> u64, expect: Expect) {
        let counts: Vec<u64> = self.costs.iter().map(count).collect();
        eprintln!("{what}: {counts:?} at {:?}", self.points);
        match expect {
            Expect::Meets(figure) => figure.assert(&self.points, &counts, what, ""),
            Expect::Pinned { shown, owner, then } => {
                let pinned = format!(
                    " (the figure main shows, pinned to {owner}, which brings it to: {then})"
                );
                shown.assert(&self.points, &counts, what, &pinned);
            }
        }
    }
}

/// A function of the size, with the name the messages give it.
#[derive(Clone, Copy)]
pub struct Growth {
    pub name: &'static str,
    pub of: fn(Point) -> u64,
}

/// No growth at all.
pub const NONE: Growth = Growth {
    name: "0",
    of: |_| 0,
};

/// The growth `of`, named `name`.
pub const fn growth(name: &'static str, of: fn(Point) -> u64) -> Growth {
    Growth { name, of }
}

/// What a count is at each size.
#[derive(Clone, Copy)]
pub enum Figure {
    /// The count less the growth is one constant at every size: the
    /// house form (`toy::assert_same_figure`) over the residual.
    Grows(Growth),
    /// The count is exactly the growth at every size.
    Is(Growth),
}

impl Figure {
    fn assert(self, points: &[Point], counts: &[u64], what: &str, pinned: &str) {
        match self {
            Figure::Grows(growth) => {
                let residuals: Vec<u64> = (points.iter().zip(counts))
                    .map(|(point, count)| {
                        let grown = (growth.of)(*point);
                        count.checked_sub(grown).unwrap_or_else(|| {
                            panic!(
                                "{what} {count} at {point:?} is less than {} = {grown}{pinned}",
                                growth.name
                            )
                        })
                    })
                    .collect();
                let what = format!("{what} {counts:?} less {}{pinned}", growth.name);
                toy::assert_same_figure(points, &residuals, &what);
            }
            Figure::Is(growth) => {
                let expected: Vec<u64> = points.iter().map(|point| (growth.of)(*point)).collect();
                assert!(
                    counts == expected,
                    "{what} is {counts:?}, not {} = {expected:?}, at {points:?}{pinned}",
                    growth.name
                );
            }
        }
    }
}

/// The task that owns a pinned figure: the leaf that flips it.
#[derive(Debug, Clone, Copy)]
pub enum Owner {
    /// Leaf β, the counter of bookkeeping steps.
    Beta,
    /// Leaf γ, a costly step waits for a demanded path.
    Gamma,
    /// Leaf δ, the second look.
    Delta,
    /// Leaf ε, the repair of task #10926.
    Epsilon,
    /// Narrowed demand.
    NarrowedDemand,
    /// The test of a declarer.
    DeclarerTest,
}

impl Owner {
    /// The number of the owning task.
    pub fn task(self) -> u32 {
        match self {
            Owner::Beta => 11524,
            Owner::Gamma => 11515,
            Owner::Delta => 12118,
            Owner::Epsilon => 10926,
            Owner::NarrowedDemand => 12070,
            Owner::DeclarerTest => 11140,
        }
    }
}

/// Names, in the test's output, `owner` as the owner of `what`: a bound a
/// later leaf adds, or a figure it flips, that this test does not yet
/// assert.
pub fn owned_by(owner: Owner, what: &str) {
    eprintln!("{what}: owned by {owner}");
}

impl fmt::Display for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Owner::Beta => "leaf β",
            Owner::Gamma => "leaf γ",
            Owner::Delta => "leaf δ",
            Owner::Epsilon => "leaf ε",
            Owner::NarrowedDemand => "narrowed demand",
            Owner::DeclarerTest => "the declarer test",
        };
        write!(f, "{name}, task #{}", self.task())
    }
}

/// What a count of a design is held to.
#[derive(Clone, Copy)]
pub enum Expect {
    /// The bound the tree meets.
    Meets(Figure),
    /// The figure main shows, the task that owns it, and what that task
    /// brings it to, quoted from the designs file. The owner flips it to
    /// `Meets`.
    Pinned {
        shown: Figure,
        owner: Owner,
        then: &'static str,
    },
}

/// The path of member `name` of root scope "R", where every design keeps
/// its members.
pub fn r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// The paths of R's members `{prefix}0` … `{prefix}{n - 1}`.
pub fn r_each(prefix: &str, n: u64) -> Vec<Path> {
    (0..n).map(|i| r(&format!("{prefix}{i}"))).collect()
}

/// The inputs of root scope "R" with `members`, each at its named step.
pub fn r_inputs(members: Vec<(String, Declaration)>) -> [(InputKey, Input); 2] {
    let members = members
        .into_iter()
        .map(|(name, at)| (Step::named(name), at));
    toy::root_scope("R", Members(members.collect()))
}

/// A binding to R's member `name`, from another member of R.
pub fn sib(name: &str) -> Binding {
    toy::sibling(&[name])
}

/// `i` as the i64 an input holds.
pub fn int(i: u64) -> i64 {
    i64::try_from(i).expect("sizes are small")
}

/// The inputs `{prefix}0` … `{prefix}{n - 1}`, input i holding `value(i)`.
pub fn inputs_each(prefix: &str, n: u64, value: impl Fn(u64) -> i64) -> Vec<(InputKey, Input)> {
    (0..n)
        .map(|i| toy::named(&format!("{prefix}{i}"), value(i)))
        .collect()
}

/// Members `{prefix}1` … `{prefix}{length}`: the first `bottom`, each
/// other a cell over the one below it.
pub fn chain(prefix: &str, length: u64, bottom: Declaration) -> Vec<(String, Declaration)> {
    let mut members = vec![(format!("{prefix}1"), bottom)];
    for at in 2..=length {
        let below = sib(&format!("{prefix}{}", at - 1));
        members.push((format!("{prefix}{at}"), toy::cell_over([below])));
    }
    members
}

/// The cell `the input name / 100`: 0 for 30 and for 31, so that the edit
/// of every row leaves its content alike.
pub fn hundredth(name: &str) -> Declaration {
    toy::divided(toy::cell(&[name]), toy::input("hundred"))
}

/// The cell `the input name / 200`.
pub fn two_hundredth(name: &str) -> Declaration {
    toy::divided(toy::cell(&[name]), toy::input("two hundred"))
}

/// The divisors `hundredth` and `two_hundredth` read.
pub fn divisors() -> [(InputKey, Input); 2] {
    [
        toy::named("hundred", 100_i64),
        toy::named("two hundred", 200_i64),
    ]
}
