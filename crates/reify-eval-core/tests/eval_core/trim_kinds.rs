//! What the tests of trimming, of the store's memory budget and of what
//! the store charges share (contract 5.5, 7.6): a shape made from another;
//! the kinds whose results state their bytes, one passing on the value it
//! read and one keeping a state of stated bytes; a kind whose value refers
//! to the box it read; and the census of what a store holds beside what
//! the toy kernel holds.

use std::sync::Arc;

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId, Outcome,
    Produced, Ref,
};

use crate::toy::{self, BoxShape, Contented, Filed, ToyKernel, Watch};

/// A shape made from the box it reads at "shape": in a section on the toy
/// kernel it measures that box and makes a box whose side is its volume,
/// claimed deterministic. Its value is not hashed by value, so its content
/// is made of its key, which holds the content of the box it read. A
/// failure or absent read is its answer.
pub struct ShapeFrom;

impl Kind for ShapeFrom {
    type Out = BoxShape;
    const ID: KindId = KindId("trim.shape_from");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<BoxShape> {
        box_from(cx, |volume| volume).await
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A box made from the box read at "shape": in a section on the toy
/// kernel, a box whose side is `side_of` the read box's volume as the
/// kernel keeps it, claimed deterministic. A failure or absent read is the
/// answer.
pub async fn box_from(cx: &Cx, side_of: fn(i64) -> i64) -> Produced<BoxShape> {
    let from = match cx.read::<BoxShape>(&Ref::binding("shape")).await {
        Outcome::Value(from) => from,
        Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
    };
    let (handle, built_on, side) = cx
        .exclusive(move |kernel: &mut ToyKernel, section| {
            let side = side_of(kernel.measure(from.handle.0));
            let (handle, built_on) = kernel.make_box(side, section);
            (handle, built_on, side)
        })
        .await;
    Produced::Deterministic(Outcome::of(BoxShape {
        handle,
        volume: side * side * side,
        built_on,
    }))
}

/// A shape made from the box `shape` names.
pub fn shape_from(shape: Binding) -> Declaration {
    Declaration::new(ShapeFrom::ID).bind("shape", shape)
}

/// Reads the i64 at "n", n: absent is its answer, and a failure makes it
/// blocked by the ref. Its value is n, hashed by value, and it states that
/// the value costs the store |n| bytes.
pub struct Weighed;

impl Kind for Weighed {
    type Out = i64;
    const ID: KindId = KindId("trim.weighed");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        toy::produced_int(toy::read_int(cx, "n").await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &i64) -> u64 {
        out.unsigned_abs()
    }
}

/// A `Weighed` of what `n` names.
pub fn weighed(n: Binding) -> Declaration {
    Declaration::new(Weighed::ID).bind("n", n)
}

/// Reads the i64 at "from" and answers what it read, claimed
/// deterministic: a value is the very allocation it read, so that the
/// store holds one value at two keys. Hashed by value, and sized as
/// `Weighed` sizes its values.
pub struct Passing;

impl Kind for Passing {
    type Out = i64;
    const ID: KindId = KindId("trim.passing");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(cx.read::<i64>(&Ref::binding("from")).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &i64) -> u64 {
        out.unsigned_abs()
    }
}

/// A `Passing` of what `from` names.
pub fn passing(from: Binding) -> Declaration {
    Declaration::new(Passing::ID).bind("from", from)
}

/// The bytes `Keeping` states the state it keeps beside its result costs.
pub const KEPT_BYTES: u64 = 1000;

/// Reads the i64 at "n", n, as `Weighed` does; then the i64 at "salt",
/// which it does not use, so that a new salt puts its run at a new key.
/// Given last time's value equal to n, it returns that value again and
/// keeps nothing, so the state it was handed goes on beside it (contract
/// 5.6, 5.7). Otherwise it keeps n, stating `KEPT_BYTES`, and answers n,
/// claimed deterministic where `previous` gave nothing. Hashed by value,
/// and sized as `Weighed` sizes its values.
pub struct Keeping;

impl Kind for Keeping {
    type Out = i64;
    const ID: KindId = KindId("trim.keeping");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            unweighed => return toy::produced_int(unweighed),
        };
        let _salt = toy::read_int(cx, "salt").await;
        let last = cx.previous::<i64, i64>().map(|previous| previous.outcome);
        match last {
            Some(Outcome::Value(last)) if *last == n => {
                Produced::NotDeterministic(Outcome::Value(last))
            }
            None => {
                cx.keep(n, KEPT_BYTES);
                Produced::Deterministic(Outcome::of(n))
            }
            Some(_) => {
                cx.keep(n, KEPT_BYTES);
                Produced::NotDeterministic(Outcome::of(n))
            }
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &i64) -> u64 {
        out.unsigned_abs()
    }
}

/// A `Keeping` of what `n` names, salted by what `salt` names.
pub fn keeping(n: Binding, salt: Binding) -> Declaration {
    Declaration::new(Keeping::ID)
        .bind("n", n)
        .bind("salt", salt)
}

/// What a `Refers` answers: the box it read, by the very allocation the
/// store holds it in.
#[derive(Debug)]
pub struct Referring(pub Arc<BoxShape>);

/// Reads the box at "shape" and holds it: its value shares the read
/// value's allocation, as another stored result that refers to it does
/// (contract 5.5), so the box's result is held while this one is stored.
/// A failure or absent read is its answer. Claimed deterministic, not
/// hashed by value, and stated to cost the store 1 byte.
pub struct Refers;

impl Kind for Refers {
    type Out = Referring;
    const ID: KindId = KindId("trim.refers");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Referring> {
        Produced::Deterministic(match cx.read::<BoxShape>(&Ref::binding("shape")).await {
            Outcome::Value(shape) => Outcome::of(Referring(shape)),
            Outcome::Failure(failure) => Outcome::Failure(failure),
            Outcome::Absent => Outcome::Absent,
        })
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A `Refers` of the box `shape` names.
pub fn refers(shape: Binding) -> Declaration {
    Declaration::new(Refers::ID).bind("shape", shape)
}

/// Every toy kind, the shape made from another, and `Refers`.
pub fn with_shapes_from() -> Builder {
    toy::with_every_kind()
        .kind::<ShapeFrom>()
        .and_then(|builder| builder.kind::<Refers>())
        .expect("trim kind ids are distinct from the toy kinds'")
}

/// A builder with the cell and `Weighed`.
pub fn with_weighed() -> Builder {
    toy::with_cell().kind::<Weighed>().expect("distinct kinds")
}

/// How many results of `kinds` `core`'s store holds now.
pub fn stored(core: &Core, kinds: &[KindId]) -> u64 {
    let filed = Filed::in_store(core);
    kinds.iter().map(|kind| filed.of(*kind)).sum()
}

/// Root scope "root" with m, a shape of side 2 that `m` declares; f, a
/// shape made from m; and g, a measure of f.
pub fn made_from(m: Declaration) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("side", 2_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("m", m),
            ("f", shape_from(toy::sibling(&["m"]))),
            ("g", toy::measure(toy::sibling(&["f"]))),
        ]),
    ));
    inputs
}

/// Asserts, after a drain, that the toy kernel `watch` sees holds a box
/// for each result of the shape kinds `shapes` that `core`'s store holds,
/// and no other: each such result holds one box of its own, and every
/// other box made was released, once, since a second release of a box
/// would take the kernel's count below the store's.
pub fn assert_kernel_holds_what_is_stored(core: &Core, watch: &Watch, shapes: &[KindId]) {
    let made = watch.sides_in_order().len();
    let live = watch.live_boxes();
    assert_eq!(
        u64::try_from(live).expect("a count of boxes fits a u64"),
        stored(core, shapes),
        "of {made} boxes made, the kernel holds {live}: one for each shape the store holds"
    );
}
