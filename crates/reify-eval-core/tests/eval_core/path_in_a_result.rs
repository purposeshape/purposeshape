//! O3's "its result contains no path" (contract 2.2, 5.4; record row R05
//! of docs/evaluation-core-contract.requirements.md): with O1 kept, a body
//! knows its place only from what it read, so two places that hand their
//! node its own path have different keys and share nothing; a wrong answer
//! needs O7 broken as well. Each place is asked in a request of its own, so
//! that a result one place filed is there to be found at the other.

use reify_eval_core::{
    Binding, Builder, Core, Cx, Declaration, Hash128, Input, InputKey, Kind, KindId, Outcome, Path,
    Produced, Ref,
};

use crate::toy::{self, Contented};

/// A place's path, as a value its declarer hands it.
#[derive(Debug, Clone, PartialEq)]
struct Here(Path);

impl Contented for Here {
    fn content(&self) -> Hash128 {
        let root = self.0.root_name().name();
        let mut bytes = [&root.len().to_le_bytes()[..], root.as_bytes()].concat();
        for step in self.0.steps() {
            bytes.extend(toy::step_bytes(step));
        }
        Hash128::of_bytes(&bytes)
    }
}

/// What the placed kind answers: the path it was handed, and the i64 it
/// read.
#[derive(Debug, Clone, PartialEq)]
struct Located {
    here: Path,
    v: i64,
}

impl Located {
    /// The content of `here` and `v` together.
    fn whole_content(&self) -> Hash128 {
        let here = Here(self.here.clone()).content().as_u128().to_le_bytes();
        let v = self.v.content().as_u128().to_le_bytes();
        Hash128::of_bytes(&[&here[..], &v[..]].concat())
    }
}

/// Reads the `Here` at binding "here" and the i64 at "v", and answers both
/// as a `Located`: a result that contains a path, the breach of O3. Absent
/// or a failure at either is its answer. Its content covers the path where
/// `COVERS_PATH` holds; its other mode hashes v alone, breaking O7 as well.
/// Each mode is a kind of its own.
struct Placed<const COVERS_PATH: bool>;

impl<const COVERS_PATH: bool> Kind for Placed<COVERS_PATH> {
    type Out = Located;
    const ID: KindId = if COVERS_PATH {
        KindId("path_in_a_result.placed")
    } else {
        KindId("path_in_a_result.placed_content_without_path")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Located> {
        let here = match cx.read::<Here>(&Ref::binding("here")).await {
            Outcome::Value(here) => here.0.clone(),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let v = match cx.read::<i64>(&Ref::binding("v")).await {
            Outcome::Value(v) => *v,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        Produced::Deterministic(Outcome::of(Located { here, v }))
    }

    fn content(out: &Located) -> Option<Hash128> {
        Some(if COVERS_PATH {
            out.whole_content()
        } else {
            out.v.content()
        })
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the `Located` at binding "of" and answers a copy, its content
/// covering the whole value. Absent or a failure there is its answer.
struct Reader;

impl Kind for Reader {
    type Out = Located;
    const ID: KindId = KindId("path_in_a_result.reader");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Located> {
        Produced::Deterministic(match cx.read::<Located>(&Ref::binding("of")).await {
            Outcome::Value(located) => Outcome::of((*located).clone()),
            Outcome::Absent => Outcome::Absent,
            Outcome::Failure(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &Located) -> Option<Hash128> {
        Some(out.whole_content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The toy cells and scopes, both modes of the placed kind and the reader.
fn builder() -> Builder {
    toy::with_scope()
        .kind::<Placed<true>>()
        .and_then(|builder| builder.kind::<Placed<false>>())
        .and_then(|builder| builder.kind::<Reader>())
        .expect("the test's kind ids are distinct")
}

/// Two root scopes A and B, each with p, the placed kind in mode
/// `COVERS_PATH` handed its own path (A/p or B/p) as a constant and bound
/// to the input v, and e, the reader over sibling p; v = 7.
fn two_places<const COVERS_PATH: bool>() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("v", 7_i64)];
    for root in ["A", "B"] {
        let here = Here(toy::below(root, &["p"]));
        let p = Declaration::new(Placed::<COVERS_PATH>::ID)
            .bind("here", Binding::Constant(toy::input_of(here)))
            .bind("v", toy::input("v"));
        let e = Declaration::new(Reader::ID).bind("of", toy::sibling(&["p"]));
        inputs.extend(toy::root_scope(root, toy::members([("p", p), ("e", e)])));
    }
    inputs
}

/// The `Located` a request for `at` alone on a snapshot of `inputs` is
/// told, on `core`, the request ended once at rest.
fn located(core: &mut Core, inputs: &[(InputKey, Input)], at: &Path) -> Located {
    let snapshot = core.snapshot(inputs.iter().cloned());
    toy::value_of(toy::answer_alone_and_end(core, &snapshot, at))
}

/// What a new core on an empty store answers at `at` alone.
fn fresh(inputs: &[(InputKey, Input)], at: &Path) -> Located {
    located(&mut builder().build(), inputs, at)
}

/// The places in each order the tests ask them in.
const ORDERS: [[&str; 2]; 2] = [["A", "B"], ["B", "A"]];

#[test]
fn two_places_handed_their_own_path_answer_it_and_share_nothing() {
    let inputs = two_places::<true>();
    for order in ORDERS {
        let mut core = builder().build();
        for root in order {
            for member in ["p", "e"] {
                let at = toy::below(root, &[member]);
                let told = located(&mut core, &inputs, &at);
                let own = Located {
                    here: toy::below(root, &["p"]),
                    v: 7,
                };
                assert_eq!(told, own, "{at:?}, in the order {order:?}: its own path");
                assert_eq!(told, fresh(&inputs, &at), "{at:?}, in the order {order:?}");
            }
        }
        let runs = |kind| core.counters().body_runs(kind);
        assert_eq!(
            (runs(Placed::<true>::ID), runs(Reader::ID)),
            (2, 2),
            "in the order {order:?}, each place ran its own placed kind and reader: nothing was \
             shared"
        );
    }
}

#[test]
fn with_content_leaving_the_path_out_the_second_place_shows_the_first_place_s_path() {
    let inputs = two_places::<false>();
    for [first, second] in ORDERS {
        let mut core = builder().build();
        for member in ["p", "e"] {
            located(&mut core, &inputs, &toy::below(first, &[member]));
        }
        let at = toy::below(second, &["e"]);
        let told = located(&mut core, &inputs, &at);
        assert_eq!(
            told.here,
            toy::below(first, &["p"]),
            "{at:?} is told the first place's path: the placed kind breaks O7 as well as O3 (its \
             content leaves out the path its result holds), and the breach is the kind's, not the \
             core's"
        );
        assert_eq!(
            fresh(&inputs, &at).here,
            toy::below(second, &["p"]),
            "a fresh core answers {at:?} with its own path"
        );
        assert_eq!(
            core.counters().body_runs(Reader::ID),
            1,
            "the reader ran once: the second place found the first place's result"
        );
    }
}
