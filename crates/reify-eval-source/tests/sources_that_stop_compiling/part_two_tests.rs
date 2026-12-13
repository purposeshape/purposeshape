//! Part 2: a file the existing compile accepts that meets one of the six
//! syntactic tests for a change of meaning, with the lines that meet it.

use crate::fixture_tree::fixture_repo;
use crate::meaning::MeaningTest;
use crate::sweep::sweep;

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

/// The files this test sweeps, each at its repo-relative path.
pub fn fixtures() -> Vec<(&'static str, String)> {
    let with_plate = |body: &str| format!("{PLATE}{body}");
    vec![
        ("t1_constrained.ri", T1.to_owned()),
        ("t2_function.ri", T2.to_owned()),
        ("t3_reflective.ri", T3.to_owned()),
        ("t4_braces.ri", with_plate(T4)),
        ("t5_bare_name.ri", with_plate(T5)),
        ("t6_guarded_sub.ri", T6.to_owned()),
        ("none.ri", with_plate(NONE)),
        (
            "part_one_with_a_function.ri",
            PART_ONE_WITH_A_FUNCTION.to_owned(),
        ),
    ]
}

#[test]
fn each_file_meeting_a_test_is_listed_with_the_lines_that_meet_it() {
    let repo = fixture_repo(&fixtures());
    let rows: Vec<(String, MeaningTest, Vec<usize>, bool)> = sweep(repo.path())
        .part_two
        .into_iter()
        .map(|row| (row.path, row.test, row.lines, row.also_in_part_one))
        .collect();
    let row = |path: &str, test, line| (path.to_owned(), test, vec![line], false);
    assert_eq!(
        rows,
        vec![
            (
                "part_one_with_a_function.ri".to_owned(),
                MeaningTest::DeclaresFunction,
                vec![5],
                true
            ),
            row("t1_constrained.ri", MeaningTest::Constrained, 4),
            row("t2_function.ri", MeaningTest::DeclaresFunction, 1),
            row("t3_reflective.ri", MeaningTest::ReflectiveQuery, 3),
            row(
                "t4_braces.ri",
                MeaningTest::BracesHoldMoreThanAssignments,
                6
            ),
            row(
                "t5_bare_name.ri",
                MeaningTest::BracesBareNameOfSubsDefinition,
                7
            ),
            row("t6_guarded_sub.ri", MeaningTest::SubUnderGuard, 7),
        ],
        "each fixture meets exactly its own test, at its line; the file that meets none has \
         no row, and a file also in part 1 is marked"
    );
}
