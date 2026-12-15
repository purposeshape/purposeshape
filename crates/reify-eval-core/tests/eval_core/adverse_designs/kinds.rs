//! The toy kinds only the bench uses: the sectioned costly kinds, each
//! with a tally of its own, and the kinds a row of the designs file needs
//! where no toy kind does what the row asks. The bench's own core
//! constructor registers them (`Kinds::BENCH`); none is a toy kind of
//! `toy::TOY_KINDS`.

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Hash128, Kind, KindId, Outcome, OutsideFailure,
    Produced, Ref, Step, Wanted,
};

use crate::tally::{self, Tallied};
use crate::toy::{self, Call, Cell, Choose, Contented, Pair, Scope};

/// The i64 a read at `at` gives a body, or what the body answers instead.
async fn read_i64(cx: &Cx, at: &Ref) -> Result<i64, Outcome<i64>> {
    match cx.read::<i64>(at).await {
        Outcome::Value(value) => Ok(*value),
        Outcome::Absent => Err(Outcome::Absent),
        Outcome::Failure(failure) => Err(Outcome::Failure(failure)),
    }
}

/// A costly node: reads the i64 at "src" (its cheap part), then computes
/// in a section on its own tally (its costly part). With `ALIKE` false it
/// answers src * 1000, which changes whenever src does; with `ALIKE` true
/// it answers src / 100 * 1000, so that src 30 and 31 answer alike. Each
/// mode is a kind of its own, with a tally of its own.
pub struct Costly<const ALIKE: bool>;

impl<const ALIKE: bool> Kind for Costly<ALIKE> {
    type Out = i64;
    const ID: KindId = if ALIKE {
        KindId("adverse_designs.costly.alike")
    } else {
        KindId("adverse_designs.costly")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let src = match read_i64(cx, &Ref::binding("src")).await {
            Ok(src) => src,
            Err(answer) => return Produced::Deterministic(answer),
        };
        let costly = move || if ALIKE { src / 100 * 1000 } else { src * 1000 };
        Produced::Deterministic(Outcome::of(tally::computed::<Self, _>(cx, costly).await))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The costly kind whose answer changes with its source.
pub type Changing = Costly<false>;

/// The costly kind whose answer the edits of the designs leave alike.
pub type Alike = Costly<true>;

/// A costly node over `src`, whose answer changes with it.
pub fn costly(src: Binding) -> Declaration {
    Declaration::new(Changing::ID).bind("src", src)
}

/// A costly node over `src`, whose answer the edit leaves alike.
pub fn costly_alike(src: Binding) -> Declaration {
    Declaration::new(Alike::ID).bind("src", src)
}

/// An element: answers the i64 at "0" plus one, with a kind of its own so
/// that its body runs are counted apart.
pub struct Element;

impl Kind for Element {
    type Out = i64;
    const ID: KindId = KindId("adverse_designs.element");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(match read_i64(cx, &Ref::binding("0")).await {
            Ok(value) => Outcome::of(value + 1),
            Err(answer) => answer,
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// An element over `of`.
pub fn element(of: Binding) -> Declaration {
    Declaration::new(Element::ID).bind("0", of)
}

/// Reads the i64 count at "count", then declares and reads, one at a time,
/// the element e{i} over the constant 1,000,000 + i for each i below the
/// count, and answers their sum. Elements at distinct indices read
/// distinct constants, so none is found in the store under another's key.
pub struct Elements;

impl Kind for Elements {
    type Out = i64;
    const ID: KindId = KindId("adverse_designs.elements");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let count = match read_i64(cx, &Ref::binding("count")).await {
            Ok(count) => count,
            Err(answer) => return Produced::Deterministic(answer),
        };
        let mut sum = 0;
        for i in 0..count {
            let child = element(toy::constant(1_000_000 + i));
            match cx.child::<i64>(Step::named(format!("e{i}")), child).await {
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

/// Elements as many as the i64 `count` reads.
pub fn elements(count: Binding) -> Declaration {
    Declaration::new(Elements::ID).bind("count", count)
}

/// Reads the i64s at "which" and at "count", then, for each i below the
/// count, the i64 at "from"/A{i} where which is 0 and at "from"/B{i}
/// otherwise; then declares and reads the child "costly", a costly node
/// over the constant sum * 10 + which, and answers it.
pub struct Gather;

impl Kind for Gather {
    type Out = i64;
    const ID: KindId = KindId("adverse_designs.gather");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let which = match read_i64(cx, &Ref::binding("which")).await {
            Ok(which) => which,
            Err(answer) => return Produced::Deterministic(answer),
        };
        let count = match read_i64(cx, &Ref::binding("count")).await {
            Ok(count) => count,
            Err(answer) => return Produced::Deterministic(answer),
        };
        let set = if which == 0 { "A" } else { "B" };
        let mut sum = 0;
        for i in 0..count {
            let at = Ref::binding("from").step(Step::named(format!("{set}{i}")));
            match read_i64(cx, &at).await {
                Ok(value) => sum += value,
                Err(answer) => return Produced::Deterministic(answer),
            }
        }
        let child = costly(toy::constant(sum * 10 + which));
        Produced::Deterministic(cx.child::<i64>(Step::named("costly"), child).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A gather over `which` and `count`, reading from the scope `from`.
pub fn gather(which: Binding, count: Binding, from: Binding) -> Declaration {
    Declaration::new(Gather::ID)
        .bind("which", which)
        .bind("count", count)
        .bind("from", from)
}

/// Reads the i64 at "sel", then the i64s at "0" and "1" in one read
/// (`toy::Pair` reads only the two, with no read before them), and answers
/// the sum of those two.
pub struct ReadThenBoth;

impl Kind for ReadThenBoth {
    type Out = i64;
    const ID: KindId = KindId("adverse_designs.read_then_both");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        if let Err(answer) = read_i64(cx, &Ref::binding("sel")).await {
            return Produced::Deterministic(answer);
        }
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

/// A node that reads `sel`, then `zero` and `one` in one read.
pub fn read_then_both(sel: Binding, zero: Binding, one: Binding) -> Declaration {
    Declaration::new(ReadThenBoth::ID)
        .bind("sel", sel)
        .bind("0", zero)
        .bind("1", one)
}

/// Reads the i64 at "src", computes src * 1000 in a section on its own
/// tally, then reads the i64 at "then", and answers the sum of the two:
/// the shape of task #11524 (`BoxThenRead` in joining.rs, on a tally of
/// its own instead of the toy kernel).
pub struct SectionThenRead;

impl Kind for SectionThenRead {
    type Out = i64;
    const ID: KindId = KindId("adverse_designs.section_then_read");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let src = match read_i64(cx, &Ref::binding("src")).await {
            Ok(src) => src,
            Err(answer) => return Produced::Deterministic(answer),
        };
        let made = tally::computed::<Self, _>(cx, move || src * 1000).await;
        Produced::Deterministic(match read_i64(cx, &Ref::binding("then")).await {
            Ok(then) => Outcome::of(made + then),
            Err(answer) => answer,
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A node over `src` that runs a section and then reads `then`.
pub fn section_then_read(src: Binding, then: Binding) -> Declaration {
    Declaration::new(SectionThenRead::ID)
        .bind("src", src)
        .bind("then", then)
}

/// What `FailsAfterOneRead` fails with, outside the inputs (as outside.rs's
/// `Spent`).
pub const SPENT: OutsideFailure = OutsideFailure::OutOfMemory { resource: "toy" };

/// Reads the i64 at "0", then fails in its own work, outside the inputs.
pub struct FailsAfterOneRead;

impl Kind for FailsAfterOneRead {
    type Out = i64;
    const ID: KindId = KindId("adverse_designs.fails_after_one_read");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let _ = cx.read::<i64>(&Ref::binding("0")).await;
        Produced::Outside(SPENT)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A node that reads `of`, then fails outside the inputs.
pub fn fails_after_one_read(of: Binding) -> Declaration {
    Declaration::new(FailsAfterOneRead::ID).bind("0", of)
}

/// Reads the i64 at "which" and answers 0 where it is 0; otherwise reads
/// the i64 count at "count", then the i64 at each binding "0", "1", …
/// below the count in one read, and answers their sum.
pub struct Fan;

impl Kind for Fan {
    type Out = i64;
    const ID: KindId = KindId("adverse_designs.fan");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let count = match read_i64(cx, &Ref::binding("which")).await {
            Ok(0) => return Produced::Deterministic(Outcome::of(0)),
            Ok(_) => read_i64(cx, &Ref::binding("count")).await,
            Err(answer) => Err(answer),
        };
        let count = match count {
            Ok(count) => count,
            Err(answer) => return Produced::Deterministic(answer),
        };
        let refs: Vec<Wanted> = (0..count)
            .map(|i| Wanted::from(Ref::binding(i.to_string())))
            .collect();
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

/// A fan over `which` and `count`, reading `terms` at "0", "1", ….
pub fn fan(
    which: Binding,
    count: Binding,
    terms: impl IntoIterator<Item = Binding>,
) -> Declaration {
    let fan = Declaration::new(Fan::ID)
        .bind("which", which)
        .bind("count", count);
    (terms.into_iter().enumerate()).fold(fan, |fan, (i, term)| fan.bind(i.to_string(), term))
}

/// Cells, scopes, calls, `toy::Choose`, `toy::Pair` and every kind of this
/// module.
pub fn builder() -> Builder {
    toy::with_calls()
        .kind::<Choose>()
        .and_then(|builder| builder.kind::<Pair>())
        .and_then(|builder| builder.kind::<Changing>())
        .and_then(|builder| builder.kind::<Alike>())
        .and_then(|builder| builder.kind::<Element>())
        .and_then(|builder| builder.kind::<Elements>())
        .and_then(|builder| builder.kind::<Gather>())
        .and_then(|builder| builder.kind::<ReadThenBoth>())
        .and_then(|builder| builder.kind::<SectionThenRead>())
        .and_then(|builder| builder.kind::<FailsAfterOneRead>())
        .and_then(|builder| builder.kind::<Fan>())
        .expect("the bench's kind ids are its own")
}

/// The kinds whose body runs the bench counts: those `builder` registers.
pub const COUNTED: [KindId; 14] = [
    Cell::ID,
    Scope::ID,
    Call::ID,
    Choose::ID,
    Pair::ID,
    Changing::ID,
    Alike::ID,
    Element::ID,
    Elements::ID,
    Gather::ID,
    ReadThenBoth::ID,
    SectionThenRead::ID,
    FailsAfterOneRead::ID,
    Fan::ID,
];

/// The sectioned kinds of this module, each with what adds its tally.
pub const TALLIED: [(KindId, fn(&mut Core) -> Tallied); 3] = [
    (Changing::ID, tally::add::<Changing>),
    (Alike::ID, tally::add::<Alike>),
    (SectionThenRead::ID, tally::add::<SectionThenRead>),
];
