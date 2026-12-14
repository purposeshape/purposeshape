//! What the integration gate (docs/prds/instances-on-the-core.md section
//! 12.2, φ) requires of the corpus's bookkeeping beyond its validity: every
//! word this PRD owns is built and no other word is, and no entry is
//! disputed.

use crate::bookkeeping::{Built, Disputed};
use crate::corpus_tree::{self, Problem};
use crate::needs::Need;
use crate::plan::Plan;

#[test]
fn every_word_this_prd_builds_is_built() {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (built, found) = Built::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::BUILT,
        &mut problems,
    ));
    problems.extend(found);
    for &need in Need::ALL {
        match (need.owned_by_this_prd(), built.contains(need)) {
            (true, false) => problems.push(Problem::new(
                corpus_tree::BUILT,
                format!(
                    "`{need}` is built by {}, a leaf of this PRD, and is not listed",
                    need.owner()
                ),
            )),
            (false, true) => problems.push(Problem::new(
                corpus_tree::BUILT,
                format!(
                    "`{need}` is built by {}, outside this PRD, and is listed",
                    need.owner()
                ),
            )),
            _ => {}
        }
    }

    let listed: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} problems with the words built:\n{}",
        problems.len(),
        listed.join("\n")
    );
}

#[test]
fn nothing_is_disputed() {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (disputed, found) = Disputed::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut problems,
    ));
    problems.extend(found);
    problems.extend(disputed.rows().map(|(entry, escalation)| {
        Problem::new(
            entry,
            format!("is disputed, awaiting the ruling asked for in {escalation}"),
        )
    }));

    let listed: Vec<String> = problems.iter().map(ToString::to_string).collect();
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
    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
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
        let lines: Vec<String> = disputes_of(plan, &disputed)
            .iter()
            .map(ToString::to_string)
            .collect();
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
