//! The resource that counts the sections run on it. A sectioned kind runs
//! its costly step in a section on `Tally<Self>`, so each such kind has a
//! resource of its own, and the host reads how many of its sections ran
//! through the `Tallied` that `add` returns. The tests of a tallied core
//! share what is here too: a fresh core's answers, run to rest, and the
//! control that a tally counts at all.

use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use reify_eval_core::{Core, Cx, Input, InputKey, OutsideEngine, Path};

use crate::toy;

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
    core.add_resource(move || {
        let tally = Tally::<K> {
            sections: counted,
            kind: PhantomData,
        };
        (tally, OutsideEngine::none())
    });
    Tallied { sections }
}

/// One section has run on `tally`, and one has started on `core`: the
/// control, before a test asserts that an edit leaves both unchanged, that
/// they count at all. `what` names what ran it.
pub fn assert_one_section_ran(core: &Core, tally: &Tallied, what: &str) {
    assert_eq!(tally.sections(), 1, "{what}: one section on its tally");
    let started = core.counters().sections();
    assert_eq!(started, 1, "{what}: one section started");
}

/// The i64 answers `fresh`, a core with its tallies on which nothing has
/// run, gives at `paths` on a snapshot of `inputs`, its request run to
/// rest: `toy::fresh_i64` for a core that needs more than its builder.
pub fn fresh_i64(mut fresh: Core, inputs: Vec<(InputKey, Input)>, paths: &[Path]) -> Vec<i64> {
    let snapshot = fresh.snapshot(inputs);
    let demanded: Vec<&Path> = paths.iter().collect();
    let (request, events) = toy::evaluate_to_rest(&mut fresh, &snapshot, &demanded);
    toy::told_i64(&events, &request, paths)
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

mod tests {
    use reify_eval_core::{Answer, Cx, Declaration, Hash128, Kind, KindId, Outcome, Produced};

    use super::{add, computed};
    use crate::toy::{self, Contented};

    /// Answers 7, made in a section on its own tally.
    struct Sectioned;

    impl Kind for Sectioned {
        type Out = i64;
        const ID: KindId = KindId("tally.sectioned");
        const VERSION: u32 = 1;

        async fn run(cx: &Cx) -> Produced<i64> {
            let seven = computed::<Self, _>(cx, || 7).await;
            Produced::Deterministic(Outcome::of(seven))
        }

        fn content(out: &i64) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(_out: &Self::Out) -> u64 {
            1
        }
    }

    /// A tally no kind runs a section on.
    struct Unused;

    /// A section run on a kind's tally counts once there, as the core
    /// counts it once among the sections started, and moves no other
    /// kind's tally.
    #[test]
    fn a_section_run_on_a_tally_is_counted_on_that_tally_alone() {
        let builder = toy::with_scope().kind::<Sectioned>();
        let mut core = builder.expect("the sectioned kind's id is its own").build();
        let sectioned = add::<Sectioned>(&mut core);
        let unused = add::<Unused>(&mut core);
        assert_eq!(sectioned.sections(), 0, "no section has run yet");
        let members = toy::members([("s", Declaration::new(Sectioned::ID))]);
        let snapshot = core.snapshot(toy::root_scope("root", members));
        let (request, answer) = toy::rested_i64(&mut core, &snapshot, &toy::member("s"));
        assert_eq!(answer, Answer::Final(Outcome::of(7)));
        assert_eq!(sectioned.sections(), 1, "the one section, on its tally");
        assert_eq!(core.counters().sections(), 1, "the one section started");
        assert_eq!(unused.sections(), 0, "no section on another kind's tally");
        core.end(request);
    }
}
