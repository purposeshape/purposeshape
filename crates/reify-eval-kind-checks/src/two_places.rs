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
