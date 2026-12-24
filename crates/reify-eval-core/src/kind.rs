//! What a node kind supplies. A kind is a type, never a value: it has no
//! state of its own.

use std::future::Future;

use crate::cx::Cx;
use crate::declaration::Declaration;
use crate::hash::Hash128;
use crate::kind_id::KindId;
use crate::outcome::{Outcome, Value};
use crate::produced::Produced;
use crate::read_answers::ReadAnswers;
use crate::step::Step;

pub trait Kind: 'static {
    type Out: Value;

    const ID: KindId;

    /// Bumped whenever the body's meaning changes: a result is found again
    /// only by the version that produced it (contract 2.1, 2.2).
    const VERSION: u32;

    /// The body, written `async fn run` by a kind. It returns its outcome
    /// with its claim of determinism, which must be true (O8): a body that
    /// cannot promise the same bits from the same reads says
    /// `Produced::NotDeterministic`.
    fn run(cx: &Cx) -> impl Future<Output = Produced<Self::Out>> + Send;

    /// The content of a result where hashing it is cheap; `None`: not
    /// hashed by value (contract 5.2). It must cover everything a reader
    /// can see of the result (O7); the core tags it with the type. A panic
    /// in it still breaks O17, and the core contains it, naming this
    /// function (contract 9): on a value a run has just produced it is a
    /// failure outside the inputs (`OutsideFailure::FunctionPanicked`; the
    /// run ends and nothing is filed for it); on a result already stored it
    /// is a failure given at the path that needed it in the snapshot's
    /// index only (`Failure::FunctionPanicked`).
    fn content(_out: &Self::Out) -> Option<Hash128> {
        None
    }

    /// What the child at `step` below a node whose value is `out` is
    /// (contract 7.1). A kind whose values declare no children keeps this.
    /// A panic in it is contained and reported as one in `content` is.
    fn declares(_out: &Self::Out, _step: &Step) -> Option<Declaration> {
        None
    }

    /// The steps at which a node whose value is `out` declares children
    /// (contract 2.2): exactly those `declares` gives a declaration for and
    /// no other, each once, in a fixed order. A kind whose values declare
    /// no children keeps this. A panic in it, in the iterator it gives, or
    /// in that iterator's drop, is contained and reported as one in
    /// `content` is.
    fn steps(_out: &Self::Out) -> impl Iterator<Item = Step> {
        std::iter::empty()
    }

    /// An estimate in bytes of what a result whose value is `out` holds,
    /// on the heap and inside a resource such as a kernel, which the store
    /// charges once per allocation (contract 7.6). The core cannot measure
    /// what a kernel holds, so the kind estimates it; every kind says. A
    /// panic in it is contained and reported as one in `content` is; the
    /// core calls it only on a value a run has just produced.
    fn size(out: &Self::Out) -> u64;

    /// Whether `again`, a value a run returned again from last time
    /// (contract 5.6, 5.7), is within this kind's tolerance of `cold`: what
    /// the body gave when it was run again, given nothing from last time
    /// and the answers that run was given, which `read` holds. The debug
    /// mode asks it of a sample of such runs (`Builder::rerun_returned_again`).
    /// None: the kind cannot say, and the run is counted as not judged. A
    /// kind that keeps this states no tolerance, and is never judged.
    fn within_tolerance(
        _again: &Self::Out,
        _cold: &Outcome<Self::Out>,
        _read: &ReadAnswers<'_>,
    ) -> Option<bool> {
        None
    }
}
