//! The corpus is valid: every entry loads, every path an entry names parses
//! and prints back the same, every compile error of the instance plan names
//! its code, its sources parse or not as parse_check.rs::ParseExpectation
//! says (one waiting on the purpose grammar fails on its purpose
//! applications alone, one waiting on `path-argument` is not parsed yet, and
//! the entry file of a `not_parsed` entry must not parse), no parsing
//! source has a bare `Scalar`, every disputed row names an entry, and the
//! waiting entries counted under each owner equal waiting.toml. One test over the whole corpus: it collects every problem,
//! each naming its entry or file, and fails once at the end.

use std::collections::BTreeSet;

use crate::bookkeeping::{Built, Disputed, Waiting, render_waiting, waiting_counts};
use crate::compile_step::entry_file;
use crate::corpus_tree::{self, EntryId, LoadedEntry, Problem, SourceFile};
use crate::parse_check::{
    ParseExpectation, bare_scalar_lines, first_parse_fault, without_purpose_applications,
};
use crate::runs::runs_of;

#[test]
fn the_corpus_is_valid() {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();

    let (built, found) = Built::parse(&bookkeeping_text(&root, corpus_tree::BUILT, &mut problems));
    problems.extend(found);
    let (waiting, found) = Waiting::parse(&bookkeeping_text(
        &root,
        corpus_tree::WAITING,
        &mut problems,
    ));
    problems.extend(found);
    let (disputed, found) = Disputed::parse(&bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut problems,
    ));
    problems.extend(found);

    let (entries, found) = corpus_tree::load_corpus(&root);
    problems.extend(found);
    if entries.is_empty() {
        problems.push(Problem::new(root.display(), "the corpus holds no entry"));
    }
    for entry in &entries {
        problems.extend(source_problems(entry, &built));
    }

    let ids: BTreeSet<EntryId> = entries.iter().map(|entry| entry.id.clone()).collect();
    problems.extend(disputed.unknown_entries(&ids));

    for entry in &entries {
        let runs = runs_of(
            &entry.record.needs,
            &entry.record.candidate_roots(),
            &built,
            disputed.lists(&entry.id),
        );
        println!("{:<9}{}  {runs}", runs.label(), entry.id);
    }

    let computed = waiting_counts(&entries, &built);
    let waiting_problems = waiting.compare(&computed);
    let canonical = if waiting_problems.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nthe waiting.toml these entries give:\n{}",
            render_waiting(&computed)
        )
    };
    problems.extend(waiting_problems);

    let listed: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} problems in the corpus at {}:\n{}{canonical}",
        problems.len(),
        root.display(),
        listed.join("\n")
    );
}

/// A bookkeeping file's text; an unreadable file is a problem, read as empty.
fn bookkeeping_text(root: &std::path::Path, file: &str, problems: &mut Vec<Problem>) -> String {
    std::fs::read_to_string(root.join(file)).unwrap_or_else(|error| {
        problems.push(Problem::new(file, format!("unreadable: {error}")));
        String::new()
    })
}

/// Each source of the entry parses exactly as its `ParseExpectation` says
/// (`file_parse`), and the text that parses has no bare `Scalar`.
fn source_problems(entry: &LoadedEntry, built: &Built) -> Vec<Problem> {
    let expected = ParseExpectation::of(&entry.record, built);
    let entry_file_name = entry_file(entry).map(|file| file.name.as_str());
    let mut problems = Vec::new();
    for file in &entry.sources.files {
        let is_entry_file = Some(file.name.as_str()) == entry_file_name;
        let Some(parse) = file_parse(expected, is_entry_file, file) else {
            continue;
        };
        problems.extend(
            parse
                .problem
                .map(|problem| Problem::new(&entry.id, problem)),
        );
        for line in parse
            .parsing_text
            .as_deref()
            .map(bare_scalar_lines)
            .unwrap_or_default()
        {
            problems.push(Problem::new(
                &entry.id,
                format!("{}:{line} has a bare `Scalar`", file.name),
            ));
        }
    }
    problems
}

/// What checking one file's parse gave: the text of it that parses, which
/// the bare-`Scalar` check reads, and how the parse differs from what the
/// file owes.
struct FileParse {
    parsing_text: Option<String>,
    problem: Option<String>,
}

/// What `file`'s parse owes under `expected`, `is_entry_file` saying
/// whether it is its entry's entry file, checked; none for an entry
/// waiting on `path-argument`, which no check parses.
fn file_parse(
    expected: ParseExpectation,
    is_entry_file: bool,
    file: &SourceFile,
) -> Option<FileParse> {
    match expected {
        ParseExpectation::Parses => Some(must_parse(file)),
        ParseExpectation::PurposeBlanked => Some(parses_with_purpose_blanked(file)),
        ParseExpectation::NotYet => None,
        ParseExpectation::Refused if is_entry_file => Some(must_not_parse(file)),
        ParseExpectation::Refused => Some(must_parse(file)),
    }
}

/// A file that must parse as written.
fn must_parse(file: &SourceFile) -> FileParse {
    match first_parse_fault(&file.text) {
        None => FileParse {
            parsing_text: Some(file.text.clone()),
            problem: None,
        },
        Some(fault) => FileParse {
            parsing_text: None,
            problem: Some(format!("{} does not parse: {fault}", file.name)),
        },
    }
}

/// The entry file of an entry with a `not_parsed` row, which must not
/// parse.
fn must_not_parse(file: &SourceFile) -> FileParse {
    match first_parse_fault(&file.text) {
        Some(_) => FileParse {
            parsing_text: None,
            problem: None,
        },
        None => FileParse {
            parsing_text: Some(file.text.clone()),
            problem: Some(format!(
                "{} parses, but its entry has a `not_parsed` row: the file must not parse",
                file.name
            )),
        },
    }
}

/// A file of an entry waiting on the purpose grammar, which fails only on
/// its purpose applications: as written it must not parse, and with those
/// lines blanked it must.
fn parses_with_purpose_blanked(file: &SourceFile) -> FileParse {
    if first_parse_fault(&file.text).is_none() {
        return FileParse {
            parsing_text: Some(file.text.clone()),
            problem: Some(format!(
                "{} parses, but its entry needs `grammar-purpose`, which built.toml does not \
                 list: add the word once the purpose grammar is built",
                file.name
            )),
        };
    }
    let blanked = without_purpose_applications(&file.text);
    match first_parse_fault(&blanked) {
        None => FileParse {
            parsing_text: Some(blanked),
            problem: None,
        },
        Some(fault) => FileParse {
            parsing_text: None,
            problem: Some(format!(
                "{} does not parse even with its purpose applications blanked: {fault}",
                file.name
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::source_problems;
    use crate::bookkeeping::Built;
    use crate::seeded::seeded;

    fn instance_built() -> Built {
        let (built, problems) = Built::parse("built = [\"instance\"]\n");
        assert!(problems.is_empty(), "built.toml text parses: {problems:?}");
        built
    }

    #[test]
    fn a_source_waiting_on_path_argument_is_not_parsed() {
        let entry = seeded(
            "seeded-dotted-path",
            r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["instance", "path-argument"]
answer_basis = "stated"

[[expect]]
compile = "ok"
"#,
            "structure def Leaf { param t : Length = 1mm }\n\
             structure def Mid { sub leaf : Leaf }\n\
             structure def Top { sub m : Mid { leaf.t = auto } }\n",
        );
        let problems: Vec<String> = source_problems(&entry, &instance_built())
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(
            problems.is_empty(),
            "a source whose entry waits on `path-argument` is not parsed yet: {problems:#?}"
        );
    }

    /// The problems `source` gives as the one file of an entry that needs
    /// the purpose grammar, which built.toml does not list.
    fn purpose_waiting_problems(name: &str, source: &str) -> Vec<String> {
        let entry = seeded(
            name,
            r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["instance", "grammar-purpose"]
answer_basis = "stated"

[[expect]]
compile = "ok"
"#,
            source,
        );
        source_problems(&entry, &instance_built())
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn a_source_waiting_on_the_purpose_grammar_fails_on_its_purpose_lines_alone() {
        let only_the_purpose_line = purpose_waiting_problems(
            "seeded-purpose-line-fails",
            "structure def A { param t : Length = 1mm }\npurpose (((\n",
        );
        assert!(
            only_the_purpose_line.is_empty(),
            "a source that parses with its purpose lines blanked owes nothing more: \
             {only_the_purpose_line:#?}"
        );

        let parses = purpose_waiting_problems(
            "seeded-purpose-source-parses",
            "structure def A { param t : Length = 1mm }\n",
        );
        assert_eq!(parses.len(), 1, "one problem: {parses:#?}");
        assert!(
            parses[0].contains("parses") && parses[0].contains("`grammar-purpose`"),
            "a source that parses as written names the unbuilt word: {}",
            parses[0]
        );

        let other_fault = purpose_waiting_problems(
            "seeded-purpose-other-fault",
            "structure def A { param t : Length = }\npurpose (((\n",
        );
        assert_eq!(other_fault.len(), 1, "one problem: {other_fault:#?}");
        assert!(
            other_fault[0].contains("even with its purpose applications blanked"),
            "a fault outside the purpose lines is a problem: {}",
            other_fault[0]
        );
    }

    #[test]
    fn a_not_parsed_entry_whose_source_parses_is_a_problem() {
        let entry = seeded(
            "seeded-not-parsed-but-parses",
            r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["instance"]
answer_basis = "stated"

[[expect]]
not_parsed = "does not parse: the second output refuses it (NotParsed)"
"#,
            "structure def A { param t : Length = 1mm }\n",
        );
        let problems: Vec<String> = source_problems(&entry, &instance_built())
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(problems.len(), 1, "one problem: {problems:#?}");
        assert!(
            problems[0].contains("seeded.ri") && problems[0].contains("parses"),
            "the problem names the file and says it parses: {}",
            problems[0]
        );
    }
}
