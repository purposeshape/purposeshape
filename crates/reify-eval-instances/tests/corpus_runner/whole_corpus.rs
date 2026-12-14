//! What the integration gate (docs/prds/instances-on-the-core.md section
//! 12.2, φ) requires of the corpus's bookkeeping beyond its validity: every
//! word this PRD owns is built and no other word is, and no entry is
//! disputed.

use crate::bookkeeping::{Built, Disputed};
use crate::corpus_tree::{self, Problem};
use crate::needs::Need;
use crate::ready::ready_entries;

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

    let (ready, _) = ready_entries();
    println!("{} ready entries", ready.len());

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
