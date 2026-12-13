//! Part 2: a file the existing compile accepts that meets one of the six
//! syntactic tests for a change of meaning, with the lines that meet it.

use crate::compiles::parse;
use crate::fixture_sources::{Fixture, part_two, where_block};
use crate::fixture_tree::fixture_repo;
use crate::meaning::{MeaningTest, meets};
use crate::sweep::sweep;

#[test]
fn each_file_meeting_a_test_is_listed_with_the_lines_that_meet_it() {
    let files = part_two();
    let repo = fixture_repo(&files.iter().map(Fixture::source).collect::<Vec<_>>());
    let rows: Vec<(String, MeaningTest, Vec<usize>, bool)> = sweep(repo.path())
        .part_two
        .into_iter()
        .map(|row| (row.path, row.test, row.lines, row.also_in_part_one))
        .collect();
    let row = |path: &str, test, lines: &[usize]| (path.to_owned(), test, lines.to_vec(), false);
    assert_eq!(
        rows,
        vec![
            (
                "part_one_with_a_function.ri".to_owned(),
                MeaningTest::DeclaresFunction,
                vec![5],
                true
            ),
            row("t1_constrained.ri", MeaningTest::Constrained, &[4]),
            row("t1_partially_determined.ri", MeaningTest::Constrained, &[3]),
            row("t2_function.ri", MeaningTest::DeclaresFunction, &[1]),
            row(
                "t3_members_descendants.ri",
                MeaningTest::ReflectiveQuery,
                &[3, 4]
            ),
            row("t3_reflective.ri", MeaningTest::ReflectiveQuery, &[3]),
            row(
                "t4_braces.ri",
                MeaningTest::BracesHoldMoreThanAssignments,
                &[6]
            ),
            row(
                "t4_guarded_assignment.ri",
                MeaningTest::BracesHoldMoreThanAssignments,
                &[7]
            ),
            row(
                "t5_bare_name.ri",
                MeaningTest::BracesBareNameOfSubsDefinition,
                &[7]
            ),
            row(
                "t5_import/main.ri",
                MeaningTest::BracesBareNameOfSubsDefinition,
                &[5]
            ),
            row("t6_guarded_sub.ri", MeaningTest::SubUnderGuard, &[7]),
            row("t6_match_arm.ri", MeaningTest::SubUnderGuard, &[10, 11]),
        ],
        "each fixture meets exactly its own test, at its lines; a file that meets none, the \
         imported library and a name bound by a lambda among them, has no row, nor has a file \
         the existing compile refuses; a file also in part 1 is marked"
    );
}

#[test]
fn a_sub_in_either_branch_of_a_where_block_meets_t6() {
    let fixture = where_block();
    assert_eq!(
        meets(&parse(&fixture.text), &fixture.text, &|_| None),
        vec![(MeaningTest::SubUnderGuard, vec![8, 10])],
        "read alone: the existing compile refuses a sub in a `where` block, so no sweep reads \
         this file for part 2"
    );
}
