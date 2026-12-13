//! The six syntactic tests for a change of meaning, read over a file's parse.

/// A syntactic test that a file's meaning may change on the second output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MeaningTest {
    Constrained,
    DeclaresFunction,
    ReflectiveQuery,
    BracesHoldMoreThanAssignments,
    BracesBareNameOfSubsDefinition,
    SubUnderGuard,
}
