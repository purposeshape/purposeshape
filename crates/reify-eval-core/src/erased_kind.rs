//! A kind as the core holds it: every kind behind one interface. `Of<K>`
//! is the one place the core calls the functions a kind supplies beside
//! its body, and it contains their panics: each such call returns the
//! panic, naming the function, in place of what the function gives
//! (contract 9; Leo's ruling of 2026-12-15 on O17).

use std::any::{Any, type_name};
use std::future::Future;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;

use crate::cx::Cx;
use crate::declaration::Declaration;
use crate::failure::{BesideBody, Panicked, panic_message};
use crate::hash::Hash128;
use crate::kind::Kind;
use crate::outcome::Erased;
use crate::produced::Produced;
use crate::recipe::Recipe;
use crate::step::Step;

pub(crate) type Body = Pin<Box<dyn Future<Output = Produced<Erased>> + Send>>;

pub(crate) trait ErasedKind: Send + Sync {
    fn start(&self, cx: Cx) -> Body;

    /// The kind and the version of its body.
    fn recipe(&self) -> Recipe;

    /// The content of `out`, a value this kind produced, if it is hashed
    /// by value; the panic, where the kind's `content` panicked.
    fn content(&self, out: &Erased) -> Result<Option<Hash128>, Panicked>;

    /// What `out`, a value this kind produced, declares at `step`; the
    /// panic, where the kind's `declares` panicked.
    fn declares(&self, out: &Erased, step: &Step) -> Result<Option<Declaration>, Panicked>;

    /// The steps at which `out`, a value this kind produced, declares
    /// children. A panic in the kind's `steps`, or in the iterator it gave,
    /// is the last item, and nothing follows it.
    fn steps<'a>(&self, out: &'a Erased) -> Box<dyn Iterator<Item = Result<Step, Panicked>> + 'a>;

    /// Whether `out` is of this kind's `Out`: a value a body produced is,
    /// and a value a view supposes may not be.
    fn is_out(&self, out: &Erased) -> bool;

    /// The name of the kind's result type.
    fn out_name(&self) -> &'static str;

    /// What `out`, a value this kind produced, costs the store; the panic,
    /// where the kind's `size` panicked.
    fn size(&self, out: &Erased) -> Result<u64, Panicked>;
}

pub(crate) struct Of<K>(PhantomData<fn() -> K>);

impl<K> Of<K> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<K: Kind> ErasedKind for Of<K> {
    fn start(&self, cx: Cx) -> Body {
        Box::pin(async move { K::run(&cx).await.erase() })
    }

    fn recipe(&self) -> Recipe {
        Recipe {
            kind: K::ID,
            version: K::VERSION,
        }
    }

    fn content(&self, out: &Erased) -> Result<Option<Hash128>, Panicked> {
        let out = typed::<K>(out);
        caught(BesideBody::Content, || K::content(out))
    }

    fn declares(&self, out: &Erased, step: &Step) -> Result<Option<Declaration>, Panicked> {
        let out = typed::<K>(out);
        caught(BesideBody::Declares, || K::declares(out, step))
    }

    fn steps<'a>(&self, out: &'a Erased) -> Box<dyn Iterator<Item = Result<Step, Panicked>> + 'a> {
        let out = typed::<K>(out);
        match caught(BesideBody::Steps, || K::steps(out)) {
            Ok(steps) => Box::new(CaughtSteps { steps: Some(steps) }),
            Err(panicked) => Box::new(std::iter::once(Err(panicked))),
        }
    }

    fn is_out(&self, out: &Erased) -> bool {
        let out: &dyn Any = out;
        out.is::<K::Out>()
    }

    fn out_name(&self) -> &'static str {
        type_name::<K::Out>()
    }

    fn size(&self, out: &Erased) -> Result<u64, Panicked> {
        let out = typed::<K>(out);
        caught(BesideBody::Size, || K::size(out))
    }
}

/// A kind's steps, each taken under a catch: a panic in the iterator is
/// given once, as the last item, and the iterator is dropped then. It is
/// dropped under a catch, here or when this is dropped, so a panic in its
/// drop does not leave the core either.
struct CaughtSteps<I: Iterator<Item = Step>> {
    steps: Option<I>,
}

impl<I: Iterator<Item = Step>> CaughtSteps<I> {
    /// Drops the iterator, if it is still held, under a catch.
    fn discard(&mut self) {
        let steps = self.steps.take();
        let _ = catch_unwind(AssertUnwindSafe(move || drop(steps)));
    }
}

impl<I: Iterator<Item = Step>> Iterator for CaughtSteps<I> {
    type Item = Result<Step, Panicked>;

    fn next(&mut self) -> Option<Self::Item> {
        let steps = self.steps.as_mut()?;
        match caught(BesideBody::Steps, || steps.next()) {
            Ok(step) => step.map(Ok),
            Err(panicked) => {
                self.discard();
                Some(Err(panicked))
            }
        }
    }
}

impl<I: Iterator<Item = Step>> Drop for CaughtSteps<I> {
    fn drop(&mut self) {
        self.discard();
    }
}

/// What `call`, a call of the kind's `function`, gives; the panic, with
/// its message, where it panicked. The downcast of the value it is called
/// on is made before, outside the catch, so that a breach of the core's
/// own invariant is never reported as the kind's panic.
fn caught<T>(function: BesideBody, call: impl FnOnce() -> T) -> Result<T, Panicked> {
    catch_unwind(AssertUnwindSafe(call)).map_err(|payload| Panicked {
        function,
        message: panic_message(&*payload),
    })
}

fn typed<K: Kind>(out: &Erased) -> &K::Out {
    let out: &dyn Any = out;
    out.downcast_ref::<K::Out>()
        .expect("a node's value is its kind's Out")
}
