//! The fold several tests share: a kind that reads a count, then the
//! i64 of each element below it in ONE `read_all`, and answers their sum.

use std::marker::PhantomData;

use reify_eval_core::{Cx, Hash128, Kind, KindId, Outcome, Produced, Ref, Step, Wanted};

use crate::toy::Contented;

/// Where a `Total` finds the i64 of each element it folds over, and the
/// fold's kind id for that shape.
pub trait Element: 'static {
    const ID: KindId;
    /// The steps after "over"/[i] that reach the element's i64.
    const AFTER: &'static [&'static str];
}

/// Reads the i64 count n at "count", then, in one read, the i64 at
/// "over"/[i] followed by `E::AFTER` for each i below n, and answers their
/// sum: the first outcome that is not a value is its answer.
pub struct Total<E>(PhantomData<E>);

impl<E: Element> Kind for Total<E> {
    type Out = i64;
    const ID: KindId = E::ID;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let count = match cx.read::<i64>(&Ref::binding("count")).await {
            Outcome::Value(count) => u64::try_from(*count).expect("a non-negative count"),
            other => return Produced::Deterministic(other),
        };
        let elements: Vec<Wanted> = (0..count).map(|i| Wanted::from(element::<E>(i))).collect();
        let mut sum = 0;
        for read in cx.read_all::<i64>(&elements).await {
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

/// The i64 of element `index`: "over"/[index], then `E::AFTER`.
fn element<E: Element>(index: u64) -> Ref {
    let at = Ref::binding("over").step(Step::index(index));
    E::AFTER
        .iter()
        .fold(at, |at, name| at.step(Step::named(*name)))
}
