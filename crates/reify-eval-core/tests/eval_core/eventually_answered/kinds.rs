//! The kinds the walks' cores hold: every toy kind, the sectioned kinds of
//! held_sections.rs, and the kind here.

use reify_eval_core::{
    Binding, Builder, Cx, Declaration, Hash128, Kind, KindId, Outcome, Produced, Ref,
};

use super::held_sections::{Hundreds, PanicsInItsSection, Sectioned};
use crate::toy::{self, Choose, Contented, Pair};

/// Reads the i64 at "first" and ignores what it reads, a failure too; then
/// reads the i64 at "then" and answers it, absent where it is absent, and
/// -1 where it failed.
pub struct Onward;

impl Onward {
    pub fn of(first: Binding, then: Binding) -> Declaration {
        Declaration::new(Self::ID)
            .bind("first", first)
            .bind("then", then)
    }
}

impl Kind for Onward {
    type Out = i64;
    const ID: KindId = KindId("test.onward");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let _ignored = cx.read::<i64>(&Ref::binding("first")).await;
        Produced::Deterministic(match cx.read::<i64>(&Ref::binding("then")).await {
            Outcome::Failure(_) => Outcome::of(-1),
            answered => answered,
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A builder with every kind a family may use.
pub fn with_the_walks_kinds() -> Builder {
    toy::with_every_kind()
        .kind::<Pair>()
        .and_then(|builder| builder.kind::<Choose>())
        .and_then(|builder| builder.kind::<Onward>())
        .and_then(|builder| builder.kind::<Sectioned<0>>())
        .and_then(|builder| builder.kind::<Sectioned<1>>())
        .and_then(|builder| builder.kind::<Hundreds>())
        .and_then(|builder| builder.kind::<PanicsInItsSection>())
        .expect("kind ids are distinct")
}
