//! The two-places test of contract 5.4 for one kind, on cores the caller
//! builds: a result must not contain where it is. Core 1 answers the
//! subject at place A, then at place B, which must answer alike and cost no
//! body run of the subject's kind; core 2 first does the caller's
//! unrelated work, then answers place B, which must answer as A did.

use reify_eval_core::{
    Answer, Builder, Core, Declaration, DuplicateKind, Erased, Input, InputKey, KindId, Path, Root,
    Step, Value,
};

use crate::one_per_request::{At, OnePerRequest};
use crate::place::{Place, PlaceMembers, place};
use crate::second_place::{Placed, SecondPlaceMismatch, fresh_evaluation, same_evaluation};

/// One kind's case: the subject's declaration, the members beside it it
/// reads, the snapshot inputs it needs, and how its kind compares two of
/// its answers.
pub struct Entry {
    pub kind: KindId,
    pub subject: Declaration,
    pub siblings: Vec<(&'static str, Declaration)>,
    pub inputs: Vec<(InputKey, Input)>,
    pub same: fn(&Answer<Erased>, &Answer<Erased>) -> bool,
}

/// Two answers compared by `T`'s own equality on its values.
pub fn same_as<T: Value + PartialEq>(first: &Answer<Erased>, second: &Answer<Erased>) -> bool {
    first.clone().downcast::<T>() == second.clone().downcast::<T>()
}

/// The caller's unrelated work for core 2: inputs added to every snapshot
/// of the test, and the paths core 2 answers before place B.
pub struct Unrelated {
    pub inputs: Vec<(InputKey, Input)>,
    pub asked: Vec<Path>,
}

/// Which half of the two-places test failed for `kind`.
#[derive(Debug, PartialEq, Eq)]
pub enum Mismatch {
    /// Place B answered otherwise than place A by the kind's own equality:
    /// in a fresh core after unrelated work, or in the same core.
    Differs { kind: KindId },
    /// In one core, place B ran the subject's body again.
    SecondPlaceRan { kind: KindId },
}

/// The two-places test for `entry`, on cores `build` makes of the
/// builders `kinds` gives with `Place` added. A duplicate `Place` is a
/// panic naming it, and so is a place that is told no answer.
pub fn check(
    entry: &Entry,
    kinds: impl Fn() -> Builder,
    build: impl Fn(Builder) -> Core,
    unrelated: &Unrelated,
) -> Result<(), Mismatch> {
    let make = || {
        let builder = kinds().kind::<Place>().unwrap_or_else(|DuplicateKind(id)| {
            panic!("{id:?} is the two-places test's own kind, registered already")
        });
        OnePerRequest::new(build(builder), [places(entry, unrelated)])
    };
    let answer = |core: &mut OnePerRequest, at: &At| {
        core.ask(at).unwrap_or_else(|why| {
            panic!(
                "the two-places test of {:?} was told no answer at {:?}: {why:?}",
                entry.kind, at.path
            )
        })
    };
    let same = |first: &Answer<Erased>, second: &Answer<Erased>| (entry.same)(first, second);
    let (a, b) = (
        At::new(0, below("A", &["subject"])),
        At::new(0, below("B", &["inner", "subject"])),
    );

    let mut first = make();
    let at_a = answer(&mut first, &a);
    let placed = [Placed {
        first: a,
        second: b,
        answer: at_a,
        counted: true,
    }];
    let in_one_core = same_evaluation(
        &placed,
        same,
        |second| {
            let before = first.counters().body_runs(entry.kind);
            let answer = answer(&mut first, second);
            (answer, first.counters().body_runs(entry.kind) - before)
        },
        |runs| *runs == 0,
    );
    first.finish();

    let mut second = make();
    for path in &unrelated.asked {
        let _ = second.ask(&At::new(0, path.clone()));
    }
    let in_a_fresh_core = fresh_evaluation(&placed, same, |at| answer(&mut second, at));
    second.finish();

    let kind = entry.kind;
    if in_a_fresh_core.is_err() {
        return Err(Mismatch::Differs { kind });
    }
    let found = in_one_core.err().unwrap_or_default();
    if found
        .iter()
        .any(|mismatch| matches!(mismatch, SecondPlaceMismatch::Ran { .. }))
    {
        return Err(Mismatch::SecondPlaceRan { kind });
    }
    if !found.is_empty() {
        return Err(Mismatch::Differs { kind });
    }
    Ok(())
}

/// The inputs of both places and of the unrelated work: place A is member
/// "subject" of root "A", place B one level deeper, at
/// "B"/"inner"/"subject".
fn places(entry: &Entry, unrelated: &Unrelated) -> Vec<(InputKey, Input)> {
    let members = || {
        let subject = ("subject", entry.subject.clone());
        PlaceMembers::named(entry.siblings.iter().cloned().chain([subject]))
    };
    let mut inputs = entry.inputs.clone();
    inputs.extend([
        (InputKey::named("A.members"), members().input()),
        root("A", place("A.members")),
        (InputKey::named("B.inner"), members().input()),
        (
            InputKey::named("B.members"),
            PlaceMembers::named([("inner", place("B.inner"))]).input(),
        ),
        root("B", place("B.members")),
    ]);
    inputs.extend(unrelated.inputs.iter().cloned());
    inputs
}

/// The input that declares root `name`.
fn root(name: &str, declaration: Declaration) -> (InputKey, Input) {
    let content = declaration.content();
    (InputKey::root(name), Input::of(declaration, content))
}

/// The path `steps` down from root `name`, each step named.
fn below(name: &str, steps: &[&str]) -> Path {
    steps
        .iter()
        .fold(Path::root(Root::named(name)), |path, step| {
            path.child(Step::named(*step))
        })
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicI64, Ordering};

    use reify_eval_core::{
        Answer, Builder, Core, Cx, Declaration, Erased, Kind, KindId, Outcome, Produced,
    };

    use super::{Diverged, Entry, Mismatch, Unrelated, check, same_as};

    /// The next value `Counted`'s body answers: private to these tests.
    static NEXT: AtomicI64 = AtomicI64::new(0);

    /// A kind whose body answers the next value of `NEXT`. It claims its
    /// result deterministic, so it breaks O3 on purpose: a fresh core runs
    /// it again and answers otherwise.
    struct Counted;

    impl Kind for Counted {
        type Out = i64;
        const ID: KindId = KindId("test.two_places.counted");
        const VERSION: u32 = 1;

        async fn run(_cx: &Cx) -> Produced<i64> {
            Produced::Deterministic(Outcome::of(NEXT.fetch_add(1, Ordering::SeqCst)))
        }

        fn size(_out: &i64) -> u64 {
            1
        }
    }

    /// A kind whose body always answers 7.
    struct Seven;

    impl Kind for Seven {
        type Out = i64;
        const ID: KindId = KindId("test.two_places.seven");
        const VERSION: u32 = 1;

        async fn run(_cx: &Cx) -> Produced<i64> {
            Produced::Deterministic(Outcome::of(7_i64))
        }

        fn size(_out: &i64) -> u64 {
            1
        }
    }

    fn kinds() -> Builder {
        Builder::new()
            .kind::<Counted>()
            .and_then(|builder| builder.kind::<Seven>())
            .expect("distinct kinds")
    }

    fn build(builder: Builder) -> Core {
        builder.build()
    }

    fn nothing_unrelated() -> Unrelated {
        Unrelated {
            inputs: Vec::new(),
            asked: Vec::new(),
        }
    }

    /// The entry of a node of `kind` alone, its answers compared by `same`.
    fn entry_of(kind: KindId, same: fn(&Answer<Erased>, &Answer<Erased>) -> bool) -> Entry {
        Entry {
            subject: Declaration::new(kind),
            siblings: Vec::new(),
            inputs: Vec::new(),
            same,
        }
    }

    /// The i64 a final answer holds, or a panic naming the answer.
    fn final_value(answer: &Answer<Erased>) -> i64 {
        match answer.clone().downcast::<i64>() {
            Answer::Final(Outcome::Value(value)) => *value,
            other => panic!("expected a final i64 value, got {other:?}"),
        }
    }

    #[test]
    fn a_kind_answering_otherwise_in_a_fresh_core_is_reported_with_both_answers_and_the_fresh_core()
    {
        let entry = entry_of(Counted::ID, same_as::<i64>);
        match check(&entry, kinds, build, &nothing_unrelated()) {
            Err(Mismatch::Differs {
                kind,
                core,
                at_a,
                at_b,
            }) => {
                assert_eq!(kind, Counted::ID);
                assert_eq!(core, Diverged::FreshCore);
                assert_ne!(final_value(&at_a), final_value(&at_b));
            }
            other => panic!("expected a fresh-core difference, got {other:?}"),
        }
    }

    #[test]
    fn an_entry_s_kind_is_its_subject_s_kind() {
        let entry = Entry {
            subject: Declaration::new(Seven::ID),
            siblings: Vec::new(),
            inputs: Vec::new(),
            same: same_as::<i64>,
        };
        assert_eq!(entry.kind(), entry.subject.kind());
        assert_eq!(entry.kind(), Seven::ID);
    }

    #[test]
    fn same_as_with_the_wrong_type_panics_naming_both_types() {
        let entry = entry_of(Seven::ID, same_as::<bool>);
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            let _ = check(&entry, kinds, build, &nothing_unrelated());
        }))
        .expect_err("same_as::<bool> over i64 answers must panic");
        let message = panicked
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panicked.downcast_ref::<&str>().map(|text| text.to_string()))
            .expect("a panic message");
        assert!(message.contains("bool"), "{message}");
        assert!(message.contains("i64"), "{message}");
    }
}
