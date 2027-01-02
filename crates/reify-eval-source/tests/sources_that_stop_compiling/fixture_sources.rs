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

/// `partially_determined` of a parameter, at line 3.
const T1_PARTIALLY_DETERMINED: &str = "structure def Box {\n    \
                                           param w : Length = 3mm\n    \
                                           constraint !partially_determined(w)\n\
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

/// `self.members` at line 3 and `self.descendants` at line 4.
const T3_MEMBERS_DESCENDANTS: &str = "structure def Box {\n    \
                                          param w : Length = 3mm\n    \
                                          constraint forall m in self.members: determined(m)\n    \
                                          constraint forall m in self.descendants: determined(m)\n\
                                      }\n";

const PLATE: &str = "structure def Plate {\n    \
                         param t : Length = 3mm\n\
                     }\n\
                     \n";

/// A constraint in a sub's braces, at line 6.
const T4: &str = "structure def Asm {\n    \
                      sub p : Plate { constraint t >= 1mm }\n\
                  }\n";

/// An assignment with a guard in a sub's braces, at line 7.
const T4_GUARDED_ASSIGNMENT: &str = "structure def Asm {\n    \
                                         param thick : Bool = false\n    \
                                         sub p : Plate { t = 5mm where thick }\n\
                                     }\n";

/// A bare name in the braces that both the writer and `Plate` declare, at
/// line 7.
const T5: &str = "structure def Asm {\n    \
                      param t : Length = 10mm\n    \
                      sub q : Plate { t = t / 2 }\n\
                  }\n";

/// A library that declares `Plate`, read through an import.
const T5_IMPORT_LIB: &str = "pub structure def Plate {\n    \
                                 param t : Length = 3mm\n\
                             }\n";

/// A bare name in the braces that the writer and the imported `Plate`
/// declare, at line 5.
const T5_IMPORT_MAIN: &str = "import lib\n\
                              \n\
                              structure def Asm {\n    \
                                  param t : Length = 10mm\n    \
                                  sub q : Plate { t = t / 2 }\n\
                              }\n";

/// A name `Counter` declares, read in the braces only as a lambda's own
/// parameter.
const LAMBDA_BINDER: &str = "structure def Counter {\n    \
                                 param n : Real = 1.0\n\
                             }\n\
                             \n\
                             structure def Asm {\n    \
                                 param m : Real = 2.0\n    \
                                 sub c : Counter { n = single(flat_map([m], |n| [n])) }\n\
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

/// A sub in a `where` block's branch at line 8, and in its `else` branch at
/// line 10. The existing compile refuses a sub in a `where` block.
const T6_WHERE_BLOCK: &str = "structure def Fan {\n    \
                                  param rpm : Real = 1200\n\
                              }\n\
                              \n\
                              structure def Case {\n    \
                                  param needs_fan : Bool = false\n    \
                                  where needs_fan {\n        \
                                      sub fan : Fan\n    \
                                  } else {\n        \
                                      sub spare : Fan\n    \
                                  }\n\
                              }\n";

/// A sub in each arm of a `match`, at lines 10 and 11; every arm declares
/// the one name.
const T6_MATCH_ARM: &str = "enum Size { Small, Large }\n\
                            \n\
                            structure def Fan {\n    \
                                param rpm : Real = 1200\n\
                            }\n\
                            \n\
                            structure def Case {\n    \
                                param size : Size = Size.Small\n    \
                                match size {\n        \
                                    Small => sub fan : Fan,\n        \
                                    Large => sub fan : Fan\n    \
                                }\n\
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

/// A value written `auto(free)`, refused on line 1: the catalogue's `Pins`.
const FREE_AUTO_ON_A_VALUE: &str =
    "structure def Pins { param n : Int = auto(free)   constraint n >= 1   constraint n <= 4 }\n";

/// An objective of `cost_robustness_tradeoff`, refused on line 12: the
/// corpus file of `cost-robustness-tradeoff-is-not-accepted`, whose module
/// line matches this fixture's file stem.
const COST_ROBUSTNESS_TRADEOFF: &str = "module cost_robustness_tradeoff\n\
                                        \n\
                                        import std.units\n\
                                        \n\
                                        structure TradeoffBlend {\n    \
                                            param thickness : Length = auto\n    \
                                            param unit_cost : Money = 5USD\n\
                                        \n    \
                                            constraint thickness > 1mm\n    \
                                            constraint thickness * 2 < 30mm\n\
                                        \n    \
                                            minimize cost_robustness_tradeoff(unit_cost * \
                                            (thickness / 1mm + 25mm / thickness), 0.5)\n\
                                        }\n";

/// An objective, on line 7, over an unknown its sub decides: it can choose
/// nothing. The existing compile merges the two.
const OBJECTIVE_BELOW: &str = "structure def Rivet {\n    \
                                   param n : Real = auto\n    \
                                   constraint n >= 10\n\
                               }\n\
                               structure def Panel {\n    \
                                   sub r : Rivet\n    \
                                   minimize self.r.n\n\
                               }\n";

/// A value written `auto(free)` at line 2, which the second output refuses
/// by a ruling, in a definition whose objective reads no unknown, on line 6,
/// which both compiles refuse (`E_OBJECTIVE_INERT`): the shape of
/// tests/prd-gate/fixtures/dic_min_unread.ri.
const INERT_OBJECTIVE_FREE_AUTO: &str = "structure def Inert {\n    \
                                             param a : Real = auto(free)\n    \
                                             param k : Real = 3.0\n    \
                                             constraint a >= 1.0\n    \
                                             constraint a <= 5.0\n    \
                                             minimize k * k\n\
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
        ("free_auto_on_a_value.ri", FREE_AUTO_ON_A_VALUE),
        ("cost_robustness_tradeoff.ri", COST_ROBUSTNESS_TRADEOFF),
        ("objective_below.ri", OBJECTIVE_BELOW),
    ]
    .into_iter()
    .map(|(path, text)| Fixture::new(path, text, Category::PartOne))
    .collect()
}

/// Files both compiles refuse, the second output by a ruling among its
/// refusals.
pub fn both_refuse_by_a_ruling() -> Vec<Fixture> {
    vec![Fixture::new(
        "inert_objective_free_auto.ri",
        INERT_OBJECTIVE_FREE_AUTO,
        Category::ExistingRefusesSecondRefuses,
    )]
}

/// A file that meets T6 only through a `where` block, which the existing
/// compile refuses.
pub fn where_block() -> Fixture {
    Fixture::new(
        "t6_where_block.ri",
        T6_WHERE_BLOCK,
        Category::ExistingRefusesSecondAccepts,
    )
}

/// One file per syntactic test of part 2 and per way of meeting it, files
/// that meet none, one that meets a test and is also in part 1, and one the
/// existing compile refuses.
pub fn part_two() -> Vec<Fixture> {
    let with_plate = |body: &str| format!("{PLATE}{body}");
    vec![
        Fixture::new("t1_constrained.ri", T1, Category::BothAccept),
        Fixture::new(
            "t1_partially_determined.ri",
            T1_PARTIALLY_DETERMINED,
            Category::BothAccept,
        ),
        Fixture::new("t2_function.ri", T2, Category::BothAccept),
        Fixture::new("t3_reflective.ri", T3, Category::BothAccept),
        Fixture::new(
            "t3_members_descendants.ri",
            T3_MEMBERS_DESCENDANTS,
            Category::BothAccept,
        ),
        Fixture::new("t4_braces.ri", with_plate(T4), Category::BothAccept),
        Fixture::new(
            "t4_guarded_assignment.ri",
            with_plate(T4_GUARDED_ASSIGNMENT),
            Category::BothAccept,
        ),
        Fixture::new("t5_bare_name.ri", with_plate(T5), Category::BothAccept),
        Fixture::new("t5_import/lib.ri", T5_IMPORT_LIB, Category::BothAccept),
        Fixture::new("t5_import/main.ri", T5_IMPORT_MAIN, Category::BothAccept),
        Fixture::new("t5_lambda_binder.ri", LAMBDA_BINDER, Category::BothAccept),
        Fixture::new("t6_guarded_sub.ri", T6, Category::BothAccept),
        where_block(),
        Fixture::new("t6_match_arm.ri", T6_MATCH_ARM, Category::BothAccept),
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
