//! What the tests of an outside engine's version share: the resource
//! `Versioned`, whose outside engine computes one thing at version "1" and
//! another at any other, and the kind `EngineCell`, which takes the toy
//! cell's value and moves it to that engine in a section. Engine tests,
//! the fingerprint and the store-validity family use them.

use reify_eval_core::{
    Binding, Core, Cx, Declaration, Hash128, Kind, KindId, Outcome, OutsideEngine, Produced,
    Section,
};

use crate::toy::{self, Contented};

/// The name of the outside engine a `Versioned` resource states.
pub const ENGINE: &str = "toy.versioned";

/// A resource whose outside engine is at `version`.
pub struct Versioned {
    version: String,
}

impl Versioned {
    /// What the engine makes of `value`: the value at version "1", its
    /// negation at any other. Another version of the engine gives another
    /// meaning, as `toy::NegatedCell` does for the cell.
    fn compute(&self, value: i64) -> i64 {
        if self.version == "1" { value } else { -value }
    }
}

/// Adds a `Versioned` resource to `core`, its make stating the engine
/// `ENGINE` at `version`.
pub fn add_versioned(core: &mut Core, version: &str) {
    add_versioned_named(core, ENGINE, version);
}

/// Adds a `Versioned` resource to `core`, its make stating the engine
/// `name` at `version`.
pub fn add_versioned_named(core: &mut Core, name: &str, version: &str) {
    let (name, version) = (name.to_owned(), version.to_owned());
    core.add_resource(move || {
        let engine = OutsideEngine::new(name, version.as_str());
        (Versioned { version }, engine)
    });
}

/// The toy cell's value moved to the `Versioned` engine: a zero value
/// answered as is, with no section; any other answered with what the
/// engine makes of it, in a section on `Versioned`. A failure or an absent
/// cell passes through.
pub struct EngineCell;

impl Kind for EngineCell {
    type Out = i64;
    const ID: KindId = KindId("toy.engine_cell");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let value = match <toy::Cell as Kind>::run(cx).await {
            Produced::Deterministic(Outcome::Value(value)) => *value,
            other => return other,
        };
        if value == 0 {
            return Produced::Deterministic(Outcome::of(value));
        }
        let computed = cx
            .exclusive(move |engine: &mut Versioned, _: &Section<Versioned>| {
                engine.compute(value)
            })
            .await;
        Produced::Deterministic(Outcome::of(computed))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// An engine cell that adds what `terms` name, bound at "0", "1", … in
/// order, as `toy::cell_over` binds a cell's.
pub fn engine_cell_over(terms: impl IntoIterator<Item = Binding>) -> Declaration {
    terms
        .into_iter()
        .enumerate()
        .fold(Declaration::new(EngineCell::ID), |declaration, (index, term)| {
            declaration.bind(index.to_string(), term)
        })
}
