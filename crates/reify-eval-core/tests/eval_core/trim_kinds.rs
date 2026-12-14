//! What the tests of trimming and of the store's memory budget share
//! (contract 5.5, 7.6): a shape made from another, and the census of what
//! a store holds beside what the toy kernel holds.

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Input, InputKey, Kind, KindId, Outcome, Produced, Ref,
};

use crate::toy::{self, BoxShape, Filed, ToyKernel, Watch};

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

/// Every toy kind, and the shape made from another.
pub fn with_shapes_from() -> Builder {
    toy::with_every_kind()
        .kind::<ShapeFrom>()
        .expect("trim kind ids are distinct from the toy kinds'")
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

/// What `core`'s store holds now in units of a request's store budget:
/// each result at the size `sizes` gives its kind, one unit for a kind it
/// does not name. A failure or absent outcome costs one unit whatever its
/// kind, so the count is exact only where every result of a kind `sizes`
/// names is a value.
pub fn units(core: &Core, sizes: &[(KindId, u64)]) -> u64 {
    let mut units = 0;
    let _ = core.selected_store(|result| {
        let sized = sizes.iter().find(|(kind, _)| *kind == result.kind());
        units += sized.map_or(1, |(_, size)| *size);
        false
    });
    units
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
