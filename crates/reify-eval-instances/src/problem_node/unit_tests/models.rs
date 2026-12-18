//! The models and builders the problem tests share: the problem of an
//! instance, built from source alone, and the Frame family of
//! solve-objectives/objective-term-links-only-what-it-reads. Each test file
//! imports them from here, so no test file reads another's.

use reify_core::PathName;
use reify_eval_source::DefinitionList;

use crate::failure::InstanceFailure;
use crate::given_arguments::GivenArguments;
use crate::problem::Problem;
use crate::problem_node::problem_of;
use crate::test_support::{compiled, in_entry, written_by};

pub(super) fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

/// The problem of the instance of `definition` that the sub `sub` of
/// `declarer` declares; of a root of `definition` with no declarer.
pub(super) fn problem(
    definitions: &DefinitionList,
    definition: &str,
    declarer: Option<(&str, &str)>,
) -> Result<Problem, InstanceFailure> {
    let table = &definitions
        .get(&in_entry(definition))
        .unwrap_or_else(|| panic!("the source defines {definition}"))
        .members;
    let (arguments, braces) = match declarer {
        Some((declarer, sub)) => {
            let (arguments, braces) = written_by(definitions, declarer, sub);
            (Some(arguments), braces)
        }
        None => (None, None),
    };
    problem_of(
        &in_entry(definition),
        table,
        arguments.as_ref().map(GivenArguments::Written),
        braces.as_ref(),
    )
}

/// The problem of a root of `definition`, written in `source`.
pub(super) fn root_problem(source: &str, definition: &str) -> Problem {
    problem(&compiled(source), definition, None)
        .unwrap_or_else(|failure| panic!("{definition}'s problem is built: {failure:?}"))
}

/// solve-objectives/objective-term-links-only-what-it-reads, each model
/// with its constraints on `rail` and `post` and its own objective.
pub(super) fn frames() -> String {
    let body = "param rail : Length = auto   param post : Length = auto   constraint rail >= 5mm   \
                constraint rail <= 3mm   constraint post >= 2mm   constraint post <= 10mm";
    [
        ("Frame", "minimize rail + post"),
        ("FrameLet", "let total = rail + post   minimize total"),
        ("FrameTwo", "minimize rail   minimize post"),
        ("FrameProd", "minimize rail * post"),
        ("FrameScaled", "minimize 2 * (rail + post)"),
    ]
    .iter()
    .map(|(definition, objective)| {
        format!("structure def {definition} {{ {body}   {objective} }}\n")
    })
    .collect()
}
