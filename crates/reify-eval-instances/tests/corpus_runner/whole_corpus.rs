//! The integration gates' bookkeeping checks, each written once and
//! parameterised by the plan it closes (docs/prds/instances-on-the-core.md
//! section 12.2, φ; Leo's ruling esc-11834-4 for the corpus shared with the
//! solve plan); the tests here run them for the instance plan.

use crate::bookkeeping::{Built, Disputed};
use crate::corpus_tree::{self, Problem};
use crate::needs::Need;
use crate::plan::Plan;

/// A problem for each word a leaf of `plan` builds that `built` does not
/// list.
pub fn unlisted_words(plan: Plan, built: &Built) -> Vec<Problem> {
    Need::ALL
        .iter()
        .filter(|need| need.owning_plan() == Some(plan) && !built.contains(**need))
        .map(|need| {
            Problem::new(
                corpus_tree::BUILT,
                format!(
                    "`{need}` is built by {}, a leaf of {plan}, and is not listed",
                    need.owner()
                ),
            )
        })
        .collect()
}

/// A problem for each word `built` lists that a task outside every plan
/// sharing the corpus builds.
pub fn words_listed_outside_the_plans(built: &Built) -> Vec<Problem> {
    Need::ALL
        .iter()
        .filter(|need| need.owning_plan().is_none() && built.contains(**need))
        .map(|need| {
            Problem::new(
                corpus_tree::BUILT,
                format!(
                    "`{need}` is built by {}, a task outside every plan sharing the corpus, \
                     and is listed: a word is listed only once its vocabulary row names the \
                     plan whose leaf builds it",
                    need.owner()
                ),
            )
        })
        .collect()
}

/// The problems of the committed `built.toml`, then those `check` finds in it.
fn committed_built_problems(check: impl FnOnce(&Built) -> Vec<Problem>) -> Vec<Problem> {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (built, found) = Built::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::BUILT,
        &mut problems,
    ));
    problems.extend(found);
    problems.extend(check(&built));
    problems
}

fn rendered(problems: &[Problem]) -> Vec<String> {
    problems.iter().map(ToString::to_string).collect()
}

fn assert_no_word_problems(problems: &[Problem]) {
    let listed = rendered(problems);
    assert!(
        problems.is_empty(),
        "{} problems with the words built:\n{}",
        problems.len(),
        listed.join("\n")
    );
}

#[test]
fn every_word_the_instance_plan_builds_is_built() {
    assert_no_word_problems(&committed_built_problems(|built| {
        unlisted_words(Plan::Instance, built)
    }));
}

#[test]
fn no_word_of_a_task_outside_the_plans_is_built() {
    assert_no_word_problems(&committed_built_problems(words_listed_outside_the_plans));
}

/// A problem for each entry `plan` disputes, naming the escalation that
/// asks for its ruling.
pub fn disputes_of(plan: Plan, disputed: &Disputed) -> Vec<Problem> {
    disputed
        .rows_of(plan)
        .map(|(entry, escalation)| {
            Problem::new(
                entry,
                format!("is disputed by {plan}, awaiting the ruling asked for in {escalation}"),
            )
        })
        .collect()
}

#[test]
fn nothing_the_instance_plan_owns_is_disputed() {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (disputed, found) = Disputed::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut problems,
    ));
    problems.extend(found);
    problems.extend(disputes_of(Plan::Instance, &disputed));

    for &plan in Plan::ALL.iter().filter(|&&plan| plan != Plan::Instance) {
        println!("disputed entries of {plan}, left to that plan's gates:");
        for problem in disputes_of(plan, &disputed) {
            println!("  {problem}");
        }
    }

    let listed = rendered(&problems);
    assert!(
        problems.is_empty(),
        "{} problems with the disputed entries:\n{}",
        problems.len(),
        listed.join("\n")
    );
}

#[test]
fn each_plan_sees_exactly_its_own_disputes_by_entry_and_escalation() {
    let row = |entry: &str, plan: Plan, escalation: &str| {
        format!(
            "[[disputed]]\n\
             entry = \"{entry}\"\n\
             plan = \"{plan}\"\n\
             path = \"x\"\n\
             catalogue_answer = \"1\"\n\
             believed_answer = \"2\"\n\
             rests_on = \"a reading of section 6\"\n\
             escalation = \"{escalation}\"\n"
        )
    };
    let text = row("other/seeded-instance-dispute", Plan::Instance, "esc-1-1")
        + &row("other/seeded-solve-dispute", Plan::Solve, "esc-2-1");
    let (disputed, problems) = Disputed::parse(&text);
    let problems = rendered(&problems);
    assert!(
        problems.is_empty(),
        "the seeded disputed text parses, got:\n{}",
        problems.join("\n")
    );

    for (plan, own, own_escalation, other) in [
        (
            Plan::Instance,
            "other/seeded-instance-dispute",
            "esc-1-1",
            "other/seeded-solve-dispute",
        ),
        (
            Plan::Solve,
            "other/seeded-solve-dispute",
            "esc-2-1",
            "other/seeded-instance-dispute",
        ),
    ] {
        let lines = rendered(&disputes_of(plan, &disputed));
        assert!(
            lines.len() == 1
                && lines[0].contains(own)
                && lines[0].contains(own_escalation)
                && !lines[0].contains(other),
            "{plan} sees exactly its own dispute `{own}` with `{own_escalation}`, got:\n{}",
            lines.join("\n")
        );
    }
}

/// The text of a `built.toml` listing `words`, sorted.
fn built_text(words: impl IntoIterator<Item = &'static str>) -> String {
    let mut words: Vec<&str> = words.into_iter().collect();
    words.sort_unstable();
    let quoted: Vec<String> = words.iter().map(|word| format!("\"{word}\"")).collect();
    format!("built = [{}]\n", quoted.join(", "))
}

/// The words whose vocabulary row names `owning_plan`; `None` is a task
/// outside every plan sharing the corpus.
fn needs_owned_by(owning_plan: Option<Plan>) -> impl Iterator<Item = Need> {
    Need::ALL
        .iter()
        .copied()
        .filter(move |need| need.owning_plan() == owning_plan)
}

fn words_of(plan: Plan) -> impl Iterator<Item = &'static str> {
    needs_owned_by(Some(plan)).map(Need::word)
}

#[test]
fn a_word_of_the_instance_plan_missing_from_built_reds_naming_the_word_and_its_leaf() {
    let missing = needs_owned_by(Some(Plan::Instance))
        .next()
        .expect("a leaf of the instance plan builds a word");
    let (built, problems) = Built::parse(&built_text(
        words_of(Plan::Instance).filter(|&word| word != missing.word()),
    ));
    assert!(problems.is_empty(), "{}", rendered(&problems).join("\n"));

    let lines = rendered(&unlisted_words(Plan::Instance, &built));
    assert!(
        lines.len() == 1
            && lines[0].contains(&format!("`{missing}`"))
            && lines[0].contains(&missing.owner().to_string()),
        "the one unlisted word `{missing}` is named with its leaf {}, got:\n{}",
        missing.owner(),
        lines.join("\n")
    );
}

#[test]
fn every_word_of_every_plan_listed_passes_both_word_checks() {
    let (built, problems) = Built::parse(&built_text(
        Plan::ALL.iter().flat_map(|&plan| words_of(plan)),
    ));
    assert!(problems.is_empty(), "{}", rendered(&problems).join("\n"));

    for &plan in Plan::ALL {
        assert!(
            words_of(plan).next().is_some(),
            "a leaf of {plan} builds at least one word, got none"
        );
        let lines = rendered(&unlisted_words(plan, &built));
        assert!(
            lines.is_empty(),
            "every word of {plan} is listed, got:\n{}",
            lines.join("\n")
        );
    }
    let lines = rendered(&words_listed_outside_the_plans(&built));
    assert!(
        lines.is_empty(),
        "only words of the plans are listed, got:\n{}",
        lines.join("\n")
    );
}

#[test]
fn a_word_of_a_task_outside_the_plans_listed_reds_naming_its_task() {
    let outside = needs_owned_by(None)
        .next()
        .expect("a task outside the plans builds a word");
    let (built, problems) = Built::parse(&built_text(
        words_of(Plan::Instance).chain([outside.word()]),
    ));
    assert!(problems.is_empty(), "{}", rendered(&problems).join("\n"));

    let unlisted = rendered(&unlisted_words(Plan::Instance, &built));
    assert!(
        unlisted.is_empty(),
        "every word of {} is listed, got:\n{}",
        Plan::Instance,
        unlisted.join("\n")
    );
    let lines = rendered(&words_listed_outside_the_plans(&built));
    assert!(
        lines.len() == 1
            && lines[0].contains(&format!("`{outside}`"))
            && lines[0].contains(&outside.owner().to_string()),
        "decided: a word whose vocabulary row names no plan sharing the corpus is never \
         listed, so listing `{outside}` (task {}) reds naming it and its task, got:\n{}",
        outside.owner(),
        lines.join("\n")
    );
}
