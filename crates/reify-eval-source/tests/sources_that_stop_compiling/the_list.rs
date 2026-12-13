//! The list, produced by one test: over a fixture repository in the gate,
//! whose census it asserts.

use reify_compiler::stdlib_loader::stdlib_sources;

use crate::fixture_tree::fixture_repo;
use crate::sweep::{Category, sweep};

/// One definition both compiles accept.
const BOTH_ACCEPT: &str = "structure def Plate {\n    \
                               param t : Length = 3mm\n    \
                               constraint t >= 1mm\n\
                           }\n";

const DOES_NOT_PARSE: &str = "structure def {\n";

/// A sub whose type names no definition, which both compiles refuse.
const BOTH_REFUSE: &str = "structure def Rig {\n    \
                               sub p : NoSuchDefinition\n\
                           }\n";

/// An applied purpose, which the existing compile refuses (decision D5) and
/// the second output accepts.
const ONLY_EXISTING_REFUSES: &str = "purpose robust(subject : Structure) {\n    \
                                         constraint subject.t >= 3mm\n\
                                     }\n\
                                     \n\
                                     structure def Bracket {\n    \
                                         param t : Length = 5mm\n    \
                                         purpose robust(self)\n\
                                     }\n";

/// The first registered stdlib module that is not generated, at a path of
/// its own and with its text.
fn stdlib_copy() -> (String, String) {
    let (module, text) = stdlib_sources()
        .into_iter()
        .find(|(module, _)| *module != "std.si_units")
        .expect("the standard library registers a tracked module");
    (format!("stdlib/{}.ri", module.replace('.', "/")), text)
}

#[test]
fn the_list() {
    let (stdlib_path, stdlib_text) = stdlib_copy();
    let repo = fixture_repo(&[
        ("both_accept.ri", BOTH_ACCEPT),
        ("does_not_parse.ri", DOES_NOT_PARSE),
        ("both_refuse.ri", BOTH_REFUSE),
        ("only_existing_refuses.ri", ONLY_EXISTING_REFUSES),
        (
            "crates/reify-eval-instances/tests/corpus/x/y.ri",
            BOTH_ACCEPT,
        ),
        (&stdlib_path, &stdlib_text),
    ]);
    let census = sweep(repo.path()).census;
    let counts: Vec<(Category, usize)> = [
        Category::Corpus,
        Category::StandardLibrary,
        Category::DoesNotParse,
        Category::ExistingRefusesSecondRefuses,
        Category::ExistingRefusesSecondAccepts,
        Category::BothAccept,
        Category::PartOne,
        Category::Unexplained,
    ]
    .into_iter()
    .map(|category| (category, census.count(category)))
    .collect();
    assert_eq!(
        (census.tracked, counts),
        (
            6,
            vec![
                (Category::Corpus, 1),
                (Category::StandardLibrary, 1),
                (Category::DoesNotParse, 1),
                (Category::ExistingRefusesSecondRefuses, 1),
                (Category::ExistingRefusesSecondAccepts, 1),
                (Category::BothAccept, 1),
                (Category::PartOne, 0),
                (Category::Unexplained, 0),
            ]
        ),
        "one fixture file in each category the fixtures write"
    );
    assert_eq!(
        census.sum(),
        census.tracked,
        "every tracked file falls in exactly one category"
    );
}
