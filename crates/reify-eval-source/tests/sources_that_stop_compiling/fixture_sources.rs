//! The fixture sources this target's tests sweep, in named groups, each
//! tagged with the census category the sweep must give it.

use reify_compiler::stdlib_loader::stdlib_sources;

use crate::sweep::Category;

/// One fixture file: its repo-relative path, its text, and where the sweep
/// must count it.
pub struct Fixture {
    pub path: String,
    pub text: String,
    pub category: Category,
}

impl Fixture {
    fn new(path: &str, text: impl Into<String>, category: Category) -> Self {
        Self {
            path: path.to_owned(),
            text: text.into(),
            category,
        }
    }

    /// The path and the text, as a fixture repository takes them.
    pub fn source(&self) -> (&str, &str) {
        (&self.path, &self.text)
    }
}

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

/// A read of a `let` that is not `pub` from another definition, at line 7.
const PRIVATE_LET: &str = "structure def A {\n    \
                               let x = 1mm\n\
                           }\n\
                           \n\
                           structure def B {\n    \
                               sub a : A\n    \
                               let y = a.x\n\
                           }\n";

/// A purpose that holds an objective at line 3 and is applied nowhere.
const OBJECTIVE_IN_PURPOSE: &str = "purpose lean(subject : Structure) {\n    \
                                        constraint subject.t >= 1mm\n    \
                                        minimize subject.t\n\
                                    }\n";

/// A library whose `Holder` reads `Plate`'s private `let` at line 8.
const LIB: &str = "pub structure def Plate {\n    \
                       param t : Length = 3mm\n    \
                       let area = t * 40mm\n\
                   }\n\
                   \n\
                   pub structure def Holder {\n    \
                       sub p : Plate\n    \
                       let a = p.area\n\
                   }\n";

/// An entry that imports the library and reads the same `let` at line 5.
const MAIN: &str = "import lib\n\
                    \n\
                    structure def Rig {\n    \
                        sub p : Plate\n    \
                        let b = p.area\n\
                    }\n";

/// `constrained` of a constrained parameter, at line 4.
const T1: &str = "structure def Box {\n    \
                      param w : Length = 3mm\n    \
                      constraint w >= 1mm\n    \
                      let c = constrained(w)\n\
                  }\n";

/// A function, at line 1.
const T2: &str = "fn five(x : Length) -> Length { 5mm }\n\
                  \n\
                  structure def Box {\n    \
                      param w : Length = 3mm\n\
                  }\n";

/// A reflective query, at line 3.
const T3: &str = "structure def Box {\n    \
                      param w : Length = 3mm\n    \
                      let names = self.children\n\
                  }\n";

const PLATE: &str = "structure def Plate {\n    \
                         param t : Length = 3mm\n\
                     }\n\
                     \n";

/// A constraint in a sub's braces, at line 6.
const T4: &str = "structure def Asm {\n    \
                      sub p : Plate { constraint t >= 1mm }\n\
                  }\n";

/// A bare name in the braces that both the writer and `Plate` declare, at
/// line 7.
const T5: &str = "structure def Asm {\n    \
                      param t : Length = 10mm\n    \
                      sub q : Plate { t = t / 2 }\n\
                  }\n";

/// A guarded sub on its own line, at line 7.
const T6: &str = "structure def Fan {\n    \
                      param rpm : Real = 1200\n\
                  }\n\
                  \n\
                  structure def Case {\n    \
                      param needs_fan : Bool = false\n    \
                      sub fan : Fan where needs_fan\n\
                  }\n";

/// Braces holding one assignment that reads a name only the writer declares.
const NONE: &str = "structure def Asm {\n    \
                        param w : Length = 10mm\n    \
                        sub q : Plate { t = w / 2 }\n\
                    }\n";

/// A private-let read, which is in part 1, and a function at line 5.
const PART_ONE_WITH_A_FUNCTION: &str = "structure def A {\n    \
                                            let x = 1mm\n\
                                        }\n\
                                        \n\
                                        fn twice(x : Length) -> Length { x * 2 }\n\
                                        \n\
                                        structure def B {\n    \
                                            sub a : A\n    \
                                            let y = a.x\n\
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

/// The one file both compiles accept.
pub fn accepted() -> Fixture {
    Fixture::new("both_accept.ri", BOTH_ACCEPT, Category::BothAccept)
}

/// One file per census category the sweep can reach from a fixture.
pub fn census() -> Vec<Fixture> {
    let (stdlib_path, stdlib_text) = stdlib_copy();
    vec![
        accepted(),
        Fixture::new("does_not_parse.ri", DOES_NOT_PARSE, Category::DoesNotParse),
        Fixture::new(
            "both_refuse.ri",
            BOTH_REFUSE,
            Category::ExistingRefusesSecondRefuses,
        ),
        Fixture::new(
            "only_existing_refuses.ri",
            ONLY_EXISTING_REFUSES,
            Category::ExistingRefusesSecondAccepts,
        ),
        Fixture::new(
            "crates/reify-eval-instances/tests/corpus/x/y.ri",
            BOTH_ACCEPT,
            Category::Corpus,
        ),
        Fixture::new(&stdlib_path, stdlib_text, Category::StandardLibrary),
    ]
}

/// Files the existing compile accepts and the second output refuses, each
/// under a ruling.
pub fn part_one() -> Vec<Fixture> {
    [
        ("private_let.ri", PRIVATE_LET),
        ("objective_in_purpose.ri", OBJECTIVE_IN_PURPOSE),
        ("imports/lib.ri", LIB),
        ("imports/main.ri", MAIN),
    ]
    .into_iter()
    .map(|(path, text)| Fixture::new(path, text, Category::PartOne))
    .collect()
}

/// One file per syntactic test of part 2, one that meets none, and one that
/// meets a test and is also in part 1.
pub fn part_two() -> Vec<Fixture> {
    let with_plate = |body: &str| format!("{PLATE}{body}");
    vec![
        Fixture::new("t1_constrained.ri", T1, Category::BothAccept),
        Fixture::new("t2_function.ri", T2, Category::BothAccept),
        Fixture::new("t3_reflective.ri", T3, Category::BothAccept),
        Fixture::new("t4_braces.ri", with_plate(T4), Category::BothAccept),
        Fixture::new("t5_bare_name.ri", with_plate(T5), Category::BothAccept),
        Fixture::new("t6_guarded_sub.ri", T6, Category::BothAccept),
        Fixture::new("none.ri", with_plate(NONE), Category::BothAccept),
        Fixture::new(
            "part_one_with_a_function.ri",
            PART_ONE_WITH_A_FUNCTION,
            Category::PartOne,
        ),
    ]
}

/// The groups' fixtures, concatenated in order. A path given twice panics,
/// naming the path, rather than one fixture silently replacing the other.
pub fn union(groups: impl IntoIterator<Item = Vec<Fixture>>) -> Vec<Fixture> {
    let mut all: Vec<Fixture> = Vec::new();
    for fixture in groups.into_iter().flatten() {
        assert!(
            all.iter().all(|seen| seen.path != fixture.path),
            "the fixture path {} is given twice",
            fixture.path
        );
        all.push(fixture);
    }
    all
}
