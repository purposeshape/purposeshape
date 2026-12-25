//! A kind as the core holds it: every kind behind one interface. `Of<K>`
//! is the one place the core calls the functions a kind supplies beside
//! its body, and it contains their panics: each such call returns the
//! panic, naming the function, in place of what the function gives
//! (contract 9; Leo's ruling of 2026-12-15 on O17), but for
//! `within_tolerance`, whose panic says that the kind cannot say.

use std::any::{Any, type_name};
use std::future::Future;
use std::marker::PhantomData;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;

use crate::cx::Cx;
use crate::declaration::Declaration;
use crate::failure::{BesideBody, Panicked, panic_message};
use crate::hash::Hash128;
use crate::kind::Kind;
use crate::outcome::{Erased, Outcome};
use crate::produced::Produced;
use crate::read_answers::ReadAnswers;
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

    /// Gives `each`, in order, the steps at which `out`, a value this kind
    /// produced, declares children, until `each` breaks or the steps end,
    /// and then drops the kind's iterator. Whether `each` broke; the panic,
    /// where the kind's `steps`, the iterator it gave, or that iterator's
    /// drop panicked, whether or not `each` broke. After a panic in the
    /// iterator the iterator is still dropped, and a panic in that drop is
    /// not given: the first is.
    fn for_each_step(
        &self,
        out: &Erased,
        each: &mut dyn FnMut(Step) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, Panicked>;

    /// Whether `out` is of this kind's `Out`: a value a body produced is,
    /// and a value a view supposes may not be.
    fn is_out(&self, out: &Erased) -> bool;

    /// The name of the kind's result type.
    fn out_name(&self) -> &'static str;

    /// What `out`, a value this kind produced, costs the store; the panic,
    /// where the kind's `size` panicked.
    fn size(&self, out: &Erased) -> Result<u64, Panicked>;

    /// Whether `again`, a value this kind's run returned again, is within
    /// the kind's tolerance of `cold`, its cold re-run's outcome, given
    /// the answers `read` holds (`Kind::within_tolerance`). None: the kind
    /// cannot say, as one that panics when asked cannot (contract Part C,
    /// esc-11889-4, choice (c)).
    fn within_tolerance(
        &self,
        again: &Erased,
        cold: &Outcome<Erased>,
        read: &ReadAnswers<'_>,
    ) -> Option<bool>;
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

    fn for_each_step(
        &self,
        out: &Erased,
        each: &mut dyn FnMut(Step) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, Panicked> {
        let out = typed::<K>(out);
        let mut steps = caught(BesideBody::Steps, || K::steps(out))?;
        let flow = loop {
            match caught(BesideBody::Steps, || steps.next()) {
                Ok(Some(step)) => {
                    if each(step).is_break() {
                        break ControlFlow::Break(());
                    }
                }
                Ok(None) => break ControlFlow::Continue(()),
                Err(panicked) => {
                    // A panic in this drop is not given: the iterator's is.
                    let _ = caught(BesideBody::Steps, || drop(steps));
                    return Err(panicked);
                }
            }
        };
        caught(BesideBody::Steps, || drop(steps))?;
        Ok(flow)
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

    fn within_tolerance(
        &self,
        again: &Erased,
        cold: &Outcome<Erased>,
        read: &ReadAnswers<'_>,
    ) -> Option<bool> {
        let (again, cold) = (typed::<K>(again), cold.clone().downcast::<K::Out>());
        let said = catch_unwind(AssertUnwindSafe(|| K::within_tolerance(again, &cold, read)));
        said.unwrap_or_else(|payload| {
            // A panic while dropping the payload cannot escape the core.
            let _ = catch_unwind(AssertUnwindSafe(move || drop(payload)));
            None
        })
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
