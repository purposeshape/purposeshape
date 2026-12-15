//! The resource that counts the sections run on it. A sectioned kind runs
//! its costly step in a section on `Tally<Self>`, so each such kind has a
//! resource of its own, and the host reads how many of its sections ran
//! through the `Tallied` that `add` returns.

use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use reify_eval_core::{Core, Cx};

/// The resource kind `K` runs its sections on, counting each.
pub struct Tally<K: 'static> {
    sections: Arc<AtomicU64>,
    kind: PhantomData<fn() -> K>,
}

impl<K: 'static> Tally<K> {
    /// Counts one section run on this tally.
    pub fn count(&mut self) {
        self.sections.fetch_add(1, Ordering::SeqCst);
    }
}

/// What the host reads of one tally.
#[derive(Clone)]
pub struct Tallied {
    sections: Arc<AtomicU64>,
}

impl Tallied {
    /// How many sections have run on the tally so far.
    pub fn sections(&self) -> u64 {
        self.sections.load(Ordering::SeqCst)
    }
}

/// Adds `Tally<K>` to `core`, and gives what reads its count.
pub fn add<K: 'static>(core: &mut Core) -> Tallied {
    let sections = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&sections);
    core.add_resource(move || Tally::<K> {
        sections: counted,
        kind: PhantomData,
    });
    Tallied { sections }
}

/// `compute`'s product, made in a section on `Tally<K>`, which counts it.
pub async fn computed<K: 'static, T: Send + 'static>(
    cx: &Cx,
    compute: impl FnOnce() -> T + Send + 'static,
) -> T {
    cx.exclusive(|tally: &mut Tally<K>, _| {
        tally.count();
        compute()
    })
    .await
}
