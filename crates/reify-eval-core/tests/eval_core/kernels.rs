//! Three resources, one per `N`, and a kind that makes a value on each:
//! what the tests of children declared in one request, and of what such a
//! parent read, share.

use reify_eval_core::{Cx, Kind, KindId, Outcome, Produced, Ref};

/// A resource of its own for each `N`.
pub struct Kernel<const N: usize>;

/// Makes, on resource `Kernel<N>`, the i64 at "side" times `N + 1`.
pub struct Made<const N: usize>;

impl<const N: usize> Kind for Made<N> {
    type Out = i64;
    const ID: KindId = KindId(["test.made.0", "test.made.1", "test.made.2"][N]);
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let side = match cx.read::<i64>(&Ref::binding("side")).await {
            Outcome::Value(side) => *side,
            other => return Produced::Deterministic(other),
        };
        let factor = i64::try_from(N + 1).expect("a small factor");
        let made = cx
            .exclusive(move |_: &mut Kernel<N>, _| side * factor)
            .await;
        Produced::Deterministic(Outcome::of(made))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}
