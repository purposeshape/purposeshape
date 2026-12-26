//! The two-places test and the order check offered to every crate that
//! writes kinds (reify-eval-kind-checks) bite from outside the core crate:
//! test-local kinds that keep a number a test-local kernel mints are run
//! through them, a faulty kind is caught by each, and its honest twin
//! passes.
//!
//! The kinds must build their results through `core_seam` and their cores
//! come from `core_calls` (PRD 5.1 rule 8), both of which only this crate
//! reaches, so the tests are a module of the crate, as scenario G3 is.
//! The offered crate asks the cores itself; this file names the core's
//! answers only to build the values it expects.

use std::collections::BTreeSet;

use reify_eval_core::{
    Answer, Binding, Builder, Core, Cx, Declaration, Erased, Hash128, Held, Input, InputKey, Kind,
    KindId, Outcome, OutsideEngine, Path, Produced, Ref, Release, RequestError, Root, Section,
    Step, Value,
};
use reify_eval_kind_checks::{
    Answered, At, Entry, FreshMismatch, Mismatch, OnePerRequest, Place, PlaceMembers, Unrelated,
    check, order_check, place, same_as,
};

use crate::core_seam;
use crate::host::core_calls::{self, Registration};

/// A kernel that mints numbers, one more each time, and keeps a set of the
/// numbers marked.
#[derive(Default)]
struct Kernel {
    minted: u32,
    marked: BTreeSet<u32>,
}

impl Kernel {
    /// A new number, held, and the number.
    fn mint(&mut self, section: &Section<Kernel>) -> (Held<Kernel, Minted>, u32) {
        self.minted += 1;
        (section.hold(Minted(self.minted)), self.minted)
    }
}

/// A number the kernel minted, given back to it when its last holder drops
/// it.
#[derive(Debug, PartialEq)]
struct Minted(u32);

impl Release<Kernel> for Minted {
    fn release(self, kernel: &mut Kernel) {
        kernel.marked.remove(&self.0);
    }
}

/// What `Mints` answers: a minted number it holds, which its equality and
/// its reader see nothing of, and the side it read.
#[derive(Debug)]
struct Thing {
    held: Held<Kernel, Minted>,
    side: i64,
}

impl PartialEq for Thing {
    fn eq(&self, other: &Self) -> bool {
        self.side == other.side
    }
}

/// What `MintsIntoResult` answers: as `Thing`, with the minted number
/// copied in, which its equality compares: it contains where it was made.
#[derive(Debug)]
struct Leaky {
    _held: Held<Kernel, Minted>,
    minted: u32,
    side: i64,
}

impl PartialEq for Leaky {
    fn eq(&self, other: &Self) -> bool {
        (self.minted, self.side) == (other.minted, other.side)
    }
}

/// Reads an i64 at "side", mints a number and holds it.
struct Mints;

impl Kind for Mints {
    type Out = Thing;
    const ID: KindId = KindId("instances.test.mints");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Thing> {
        let side = match core_seam::need::<i64, Thing>(cx, &Ref::binding("side")).await {
            Ok(side) => *side,
            Err(instead) => return instead,
        };
        let (held, _) =
            core_seam::exclusive(cx, |kernel: &mut Kernel, section| kernel.mint(section)).await;
        core_seam::value(Thing { held, side })
    }

    fn size(_out: &Thing) -> u64 {
        1
    }
}

/// As `Mints`, the minted number copied into its result.
struct MintsIntoResult;

impl Kind for MintsIntoResult {
    type Out = Leaky;
    const ID: KindId = KindId("instances.test.mints-into-result");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Leaky> {
        let side = match core_seam::need::<i64, Leaky>(cx, &Ref::binding("side")).await {
            Ok(side) => *side,
            Err(instead) => return instead,
        };
        let (held, minted) =
            core_seam::exclusive(cx, |kernel: &mut Kernel, section| kernel.mint(section)).await;
        core_seam::value(Leaky {
            _held: held,
            minted,
            side,
        })
    }

    fn size(_out: &Leaky) -> u64 {
        1
    }
}

/// Marks, in the kernel, the number of the `Thing` it reads at "thing", and
/// answers 1: it changes what it read.
struct Marks;

impl Kind for Marks {
    type Out = i64;
    const ID: KindId = KindId("instances.test.marks");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let thing = match core_seam::need::<Thing, i64>(cx, &Ref::binding("thing")).await {
            Ok(thing) => thing,
            Err(instead) => return instead,
        };
        core_seam::exclusive(cx, move |kernel: &mut Kernel, _| {
            kernel.marked.insert(thing.held.0);
        })
        .await;
        core_seam::value(1)
    }

    fn size(_out: &i64) -> u64 {
        1
    }
}

/// 1 if the number of the `Thing` it reads at "thing" is marked in the
/// kernel, else 0.
struct Examines;

impl Kind for Examines {
    type Out = i64;
    const ID: KindId = KindId("instances.test.examines");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let thing = match core_seam::need::<Thing, i64>(cx, &Ref::binding("thing")).await {
            Ok(thing) => thing,
            Err(instead) => return instead,
        };
        let marked = core_seam::exclusive(cx, move |kernel: &mut Kernel, _| {
            kernel.marked.contains(&thing.held.0)
        })
        .await;
        core_seam::value(i64::from(marked))
    }

    fn size(_out: &i64) -> u64 {
        1
    }
}

/// The test kinds and the kernel, as a registration; a test needing two
/// cores makes it twice.
fn registration() -> Registration {
    Registration::new()
        .kind::<Mints>()
        .kind::<MintsIntoResult>()
        .kind::<Marks>()
        .kind::<Examines>()
        .resource(|| (Kernel::default(), OutsideEngine::none()))
}

/// A builder of exactly the test kinds.
fn kinds() -> Builder {
    core_calls::builder_of(registration())
}

/// A builder of exactly the test kinds and the offered `Place`.
fn kinds_and_place() -> Builder {
    core_calls::builder_of(registration().kind::<Place>())
}

/// `builder` built, with a kernel of its own.
fn build(builder: Builder) -> Core {
    core_calls::core_of(builder, registration())
}

/// The host-named input `name`, an i64.
fn number(name: &str, value: i64) -> (InputKey, Input) {
    let content = Hash128::of_bytes(&value.to_le_bytes());
    (InputKey::named(name), Input::of(value, content))
}

/// The input that declares root `name`.
fn root(name: &str, declaration: Declaration) -> (InputKey, Input) {
    let content = declaration.content();
    (InputKey::root(name), Input::of(declaration, content))
}

/// A node of `kind` reading the input `side` at its binding "side".
fn minting(kind: KindId, side: &str) -> Declaration {
    Declaration::new(kind).bind("side", Binding::Input(InputKey::named(side)))
}

/// The entry of a minting `kind`, its answers compared as `T`.
fn minting_entry<T: Value + PartialEq>(kind: KindId) -> Entry {
    Entry {
        subject: minting(kind, "side"),
        siblings: Vec::new(),
        inputs: vec![number("side", 2)],
        same: same_as::<T>,
    }
}

/// Unrelated kernel work: a root that mints first.
fn mints_first() -> Unrelated {
    Unrelated {
        inputs: vec![
            number("other.side", 5),
            root("other", minting(Mints::ID, "other.side")),
        ],
        asked: vec![Path::root(Root::named("other"))],
    }
}

#[test]
fn the_offered_two_places_check_catches_a_kind_that_copies_a_minted_number() {
    let leaky = minting_entry::<Leaky>(MintsIntoResult::ID);
    let found = check(&leaky, kinds, build, &mints_first());
    assert!(
        matches!(found, Err(Mismatch::Differs { kind, .. }) if kind == MintsIntoResult::ID),
        "{found:?}"
    );
    let honest = minting_entry::<Thing>(Mints::ID);
    if let Err(mismatch) = check(&honest, kinds, build, &mints_first()) {
        panic!("{mismatch:?}");
    }
}

/// What a session saw at a path: a `Thing` at "m", else an i64.
#[derive(Debug, Clone, PartialEq)]
enum Seen {
    Thing(Answer<Thing>),
    Number(Answer<i64>),
}

fn seen(at: &At, answer: Answer<Erased>) -> Seen {
    if at.path == below_r("m") {
        Seen::Thing(answer.downcast())
    } else {
        Seen::Number(answer.downcast())
    }
}

/// The path of member `name` of root "R".
fn below_r(name: &str) -> Path {
    Path::root(Root::named("R")).child(Step::named(name))
}

/// The inputs of root "R", a place whose members are `members`: "m" mints
/// a thing of side 2, and each of `readers` reads it at "thing".
fn around_a_thing(readers: &[(&'static str, KindId)]) -> Vec<(InputKey, Input)> {
    let reads_m =
        |kind| Declaration::new(kind).bind("thing", Binding::Declarer(vec![Step::named("m")]));
    let members = PlaceMembers::named(
        [("m", minting(Mints::ID, "side"))]
            .into_iter()
            .chain(readers.iter().map(|(name, kind)| (*name, reads_m(*kind)))),
    );
    vec![
        number("side", 2),
        (InputKey::named("R.members"), members.input()),
        root("R", place("R.members")),
    ]
}

/// What a session over one core saw at each of `asked`, in order, and what
/// the order check, asking a fresh core, found.
fn order_checked(
    inputs: Vec<(InputKey, Input)>,
    asked: &[&str],
) -> Result<usize, Vec<FreshMismatch<At, Seen, Option<RequestError>>>> {
    let core = || build(kinds_and_place());
    let mut session = OnePerRequest::new(core(), [inputs.clone()]);
    let answered: Vec<Answered<At, Seen>> = asked
        .iter()
        .map(|name| {
            let at = At::new(0, below_r(name));
            let answer = session
                .ask(&at)
                .unwrap_or_else(|why| panic!("the session answers {name}: {why:?}"));
            Answered {
                seen: seen(&at, answer),
                at,
            }
        })
        .collect();
    session.finish();
    let mut fresh = OnePerRequest::new(core(), [inputs]);
    let found = order_check(&answered, |at| fresh.ask(at).map(|answer| seen(at, answer)));
    fresh.finish();
    found
}

#[test]
fn the_offered_order_check_catches_a_kind_that_marks_what_it_read() {
    let inputs = around_a_thing(&[("f", Marks::ID), ("e", Examines::ID)]);
    assert_eq!(
        order_checked(inputs, &["f", "e"]),
        Err(vec![FreshMismatch::Differs {
            at: At::new(0, below_r("e")),
            session: Seen::Number(Answer::Final(Outcome::of(1))),
            fresh: Seen::Number(Answer::Final(Outcome::of(0))),
        }]),
        "Examines answers what Marks did to the thing it read"
    );
    let honest = around_a_thing(&[("e", Examines::ID)]);
    assert_eq!(order_checked(honest, &["m", "e"]), Ok(2));
}
