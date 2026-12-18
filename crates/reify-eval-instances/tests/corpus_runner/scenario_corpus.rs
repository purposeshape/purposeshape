//! The entries the scenarios over the whole corpus compile, ready or not
//! (C1, C2 and C3, unit_content_scenarios.rs; C6,
//! member_table_coverage.rs): every entry but a disputed one and one whose
//! source waits on `path-argument` (parse_check.rs::ParseExpectation,
//! docs/prds/solve-on-the-core.md section 15 point 10). It reads
//! bookkeeping.rs's files and parse_check.rs's predicate; parse_check
//! already reads bookkeeping, so the filter lives here, apart from both.

use crate::bookkeeping::{Built, Disputed};
use crate::corpus_tree::{self, LoadedEntry, Problem};
use crate::parse_check::ParseExpectation;

/// The entries a scenario over the whole corpus compiles, ready or not:
/// every entry `disputed` does not list and whose sources some check may
/// parse under `built`. A disputed entry runs in no run, and its source is
/// one a leaf believes the catalogue wrong about, so it is no whole-corpus
/// scenario's subject either; an entry waiting on `path-argument` is not
/// parsed until that word is built.
pub fn scenario_entries(
    entries: Vec<LoadedEntry>,
    disputed: &Disputed,
    built: &Built,
) -> Vec<LoadedEntry> {
    entries
        .into_iter()
        .filter(|entry| {
            !disputed.lists(&entry.id)
                && ParseExpectation::of(&entry.record, built) != ParseExpectation::NotYet
        })
        .collect()
}

/// The corpus's entries `scenario_entries` keeps under built.toml and
/// disputed.toml, and every problem met loading the corpus and those files.
pub fn scenario_corpus() -> (Vec<LoadedEntry>, Vec<Problem>) {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (built, found) = Built::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::BUILT,
        &mut problems,
    ));
    problems.extend(found);
    let (disputed, found) = Disputed::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut problems,
    ));
    problems.extend(found);
    let (entries, found) = corpus_tree::load_corpus(&root);
    problems.extend(found);
    (scenario_entries(entries, &disputed, &built), problems)
}

#[cfg(test)]
mod tests {
    use super::scenario_entries;
    use crate::bookkeeping::{Built, Disputed};
    use crate::seeded::seeded;

    fn built(words: &str) -> Built {
        let (built, problems) = Built::parse(&format!("built = [{words}]\n"));
        assert!(problems.is_empty(), "built.toml text parses: {problems:?}");
        built
    }

    #[test]
    fn a_whole_corpus_scenario_leaves_out_a_disputed_entry_and_keeps_the_rest() {
        let expectations = r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["instance"]
answer_basis = "stated"

[[expect]]
compile = "ok"
"#;
        let source = "structure def Asm { param t : Length = 3mm }\n";
        let entries = vec![
            seeded("refused-source", expectations, source),
            seeded("accepted-source", expectations, source),
        ];
        let (disputed, problems) = Disputed::parse(
            r#"[[disputed]]
entry = "other/refused-source"
plan = "solve-on-the-core"
path = "(source)"
catalogue_answer = "compiles"
believed_answer = "refused"
rests_on = "the catalogue's Parse line"
escalation = "esc-11834-1"
"#,
        );
        assert!(
            problems.is_empty(),
            "disputed.toml text parses: {problems:?}"
        );
        let kept: Vec<String> = scenario_entries(entries, &disputed, &built(r#""instance""#))
            .iter()
            .map(|entry| entry.id.to_string())
            .collect();
        assert_eq!(kept, ["other/accepted-source"]);
    }

    #[test]
    fn a_whole_corpus_scenario_leaves_out_an_entry_waiting_on_path_argument() {
        let expectations = r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["instance", "path-argument"]
answer_basis = "stated"

[[expect]]
compile = "ok"
"#;
        let source = "structure def Leaf { param t : Length = 1mm }\n\
                      structure def Mid { sub leaf : Leaf }\n\
                      structure def Top { sub m : Mid { leaf.t = auto } }\n";
        let (disputed, problems) = Disputed::parse("");
        assert!(
            problems.is_empty(),
            "an empty disputed.toml parses: {problems:?}"
        );
        let kept = |words: &str| -> Vec<String> {
            let entries = vec![seeded("dotted-path", expectations, source)];
            scenario_entries(entries, &disputed, &built(words))
                .iter()
                .map(|entry| entry.id.to_string())
                .collect()
        };
        assert!(
            kept(r#""instance""#).is_empty(),
            "while `path-argument` is unbuilt, no scenario parses or compiles its source"
        );
        assert_eq!(
            kept(r#""instance", "path-argument""#),
            ["other/dotted-path"]
        );
    }
}
