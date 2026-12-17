//! The root of a place in the two-places test: a harness kind that
//! declares the members it reads, so a subject can be put at two places.
//! It is no kind under test, so no subject's body count includes it. A
//! crate's own test may put members under a root with it too.

use std::collections::BTreeMap;

use reify_eval_core::{
    Binding, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId, Link, Produced, Ref, Space,
    Step, StepKey,
};

/// What a place declares: a declaration at each step.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaceMembers(pub BTreeMap<Step, Declaration>);

impl PlaceMembers {
    /// Members, each at a named step.
    pub fn named<'a>(named: impl IntoIterator<Item = (&'a str, Declaration)>) -> Self {
        Self(
            named
                .into_iter()
                .map(|(step, declaration)| (Step::named(step), declaration))
                .collect(),
        )
    }

    /// A hash of every step and declaration.
    pub fn content(&self) -> Hash128 {
        let bytes: Vec<u8> = self
            .0
            .iter()
            .flat_map(|(step, declaration)| {
                [
                    step_bytes(step),
                    declaration.content().as_u128().to_le_bytes().to_vec(),
                ]
                .concat()
            })
            .collect();
        Hash128::of_bytes(&bytes)
    }

    /// These members as a snapshot input, with their content.
    pub fn input(self) -> Input {
        let content = self.content();
        Input::of(self, content)
    }
}

/// An encoding of `step`: its space, then a tag and the name, the index or
/// the chain's links.
fn step_bytes(step: &Step) -> Vec<u8> {
    let space = match step.space() {
        Space::Default => b"d".to_vec(),
        Space::Named(name) => [b"s", &name.len().to_le_bytes()[..], name.as_bytes()].concat(),
    };
    let key = match step.key() {
        StepKey::Name(name) => [b"n", &name.len().to_le_bytes()[..], name.as_bytes()].concat(),
        StepKey::Index(index) => [b"i", &index.to_le_bytes()[..]].concat(),
        StepKey::Chain(links) => {
            let mut bytes = [&b"c"[..], &links.len().to_le_bytes()].concat();
            for link in links.iter() {
                let (tag, number) = match link {
                    Link::Site(site) => (b's', site.to_le_bytes().to_vec()),
                    Link::Iteration(index) => (b't', index.to_le_bytes().to_vec()),
                    Link::Element(key) => (b'e', key.to_le_bytes().to_vec()),
                };
                bytes.push(tag);
                bytes.extend_from_slice(&number);
            }
            bytes
        }
    };
    [space, key].concat()
}

/// Declares the members its binding "members" reads.
pub struct Place;

impl Kind for Place {
    type Out = PlaceMembers;
    const ID: KindId = KindId("test.place");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<PlaceMembers> {
        Produced::Deterministic(cx.read::<PlaceMembers>(&Ref::binding("members")).await)
    }

    fn declares(out: &PlaceMembers, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &PlaceMembers) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A place whose members are the input named `members`.
pub fn place(members: &str) -> Declaration {
    Declaration::new(Place::ID).bind("members", Binding::Input(InputKey::named(members)))
}
