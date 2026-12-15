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
        assert!(problems.is_empty(), "an empty disputed.toml parses: {problems:?}");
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
