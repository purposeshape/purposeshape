//! Whether a corpus source parses, meaning what the tracked-`.ri` parse
//! guard means by a clean file (crates/reify-syntax/tests/harness_syntax/
//! tracked_ri_parse_guard.rs, `Expectation::Clean`): no ERROR or MISSING
//! node in the tree-sitter tree, and no error from `reify_syntax::parse`.
//! Both are asked because the lowering can drop a tree fault silently.
//! The guard does not sweep the corpus, so this is the corpus's parse check.
//!
//! What parse an entry's sources owe is `ParseExpectation::of`, the one
//! predicate the validity test and the whole-corpus scenarios read
//! (docs/prds/solve-on-the-core.md section 15 point 10).

use reify_core::ModulePath;
use reify_test_support::bare_scalar::line_has_bare_scalar;
use tree_sitter::Node;

use crate::bookkeeping::Built;
use crate::entry::EntryRecord;
use crate::expectation::Form;
use crate::needs::Need;

/// The first fault that keeps `source` from parsing, or `None` if it parses.
pub fn first_parse_fault(source: &str) -> Option<String> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_reify::language().into())
        .expect("the Reify grammar loads");
    let tree = parser
        .parse(source, None)
        .expect("tree-sitter returns a tree for any source");
    if let Some(fault) = first_tree_fault(tree.root_node()) {
        return Some(fault);
    }
    let parsed = reify_syntax::parse(source, ModulePath::single("corpus_entry"));
    parsed.render_errors(source).into_iter().next()
}

/// The first ERROR or MISSING node in pre-order, as `<kind> at <line>:<column>`.
fn first_tree_fault(node: Node<'_>) -> Option<String> {
    if node.is_error() || node.is_missing() {
        let start = node.start_position();
        let kind = if node.is_missing() {
            format!("MISSING {}", node.kind())
        } else {
            "ERROR".to_string()
        };
        return Some(format!("{kind} at {}:{}", start.row + 1, start.column + 1));
    }
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|child| child.has_error())
        .find_map(first_tree_fault)
}

/// What parse an entry's sources owe, under the words built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseExpectation {
    /// Every source parses.
    Parses,
    /// The entry applies a purpose and the purpose grammar is not built:
    /// each source must not parse as written, and must parse with its
    /// purpose applications blanked.
    PurposeBlanked,
    /// No check parses the sources yet: the entry needs an unbuilt word
    /// whose source form does not parse before it is built
    /// (`PARSED_ONCE_BUILT`).
    NotYet,
    /// The entry file must not parse: the entry has a `not_parsed` row.
    Refused,
}

/// The words whose sources no check parses until the word is built.
/// `path-argument` (leaf ψ₃, #12085) stands in for leaf ψ₂'s grammar of a
/// dotted path in a sub's braces (#12082), which has no word: before ψ₂ the
/// sources do not parse, and between ψ₂ and ψ₃ they parse but would be
/// compiled before the second output reads a path argument.
const PARSED_ONCE_BUILT: &[Need] = &[Need::PathArgument];

impl ParseExpectation {
    /// The parse `record`'s sources owe under `built`. An entry waiting on
    /// a word of `PARSED_ONCE_BUILT` is not parsed by any check, its
    /// `not_parsed` row included, until that word is built.
    pub fn of(record: &EntryRecord, built: &Built) -> ParseExpectation {
        let unbuilt = |need: Need| record.needs.contains(&need) && !built.contains(need);
        if PARSED_ONCE_BUILT.iter().any(|&need| unbuilt(need)) {
            ParseExpectation::NotYet
        } else if record
            .expect
            .iter()
            .any(|row| matches!(row.form, Form::NotParsed(_)))
        {
            ParseExpectation::Refused
        } else if unbuilt(Need::GrammarPurpose) {
            ParseExpectation::PurposeBlanked
        } else {
            ParseExpectation::Parses
        }
    }
}

/// `source` with each line that applies a purpose (`purpose name(...)`, a
/// member with no body) blanked, so the lines keep their numbers. What the
/// unbuilt purpose grammar rejects is those lines alone: the rest must parse.
pub fn without_purpose_applications(source: &str) -> String {
    source
        .lines()
        .map(|line| if applies_a_purpose(line) { "" } else { line })
        .collect::<Vec<_>>()
        .join("\n")
}

fn applies_a_purpose(line: &str) -> bool {
    line.trim_start().starts_with("purpose ") && !line.contains('{')
}

/// The 1-based numbers of the lines with a bare `Scalar`.
pub fn bare_scalar_lines(source: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| line_has_bare_scalar(line))
        .map(|(index, _)| index + 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::ParseExpectation;
    use crate::bookkeeping::Built;
    use crate::entry::EntryRecord;

    fn record(needs: &str, row: &str) -> EntryRecord {
        let text = format!(
            "tests = \"t\"\nrule = \"r\"\nprovenance = \"p\"\nneeds = [{needs}]\n\
             answer_basis = \"stated\"\n\n[[expect]]\n{row}\n"
        );
        EntryRecord::from_toml(&text).unwrap_or_else(|error| panic!("the record loads: {error}"))
    }

    fn built(words: &str) -> Built {
        let (built, problems) = Built::parse(&format!("built = [{words}]\n"));
        assert!(problems.is_empty(), "built.toml text parses: {problems:?}");
        built
    }

    const ACCEPTED: &str = "compile = \"ok\"";

    #[test]
    fn an_entry_needing_path_argument_is_not_parsed_until_that_word_is_built() {
        let entry = record(r#""instance", "path-argument""#, ACCEPTED);
        assert_eq!(
            ParseExpectation::of(&entry, &built(r#""instance""#)),
            ParseExpectation::NotYet
        );
        assert_eq!(
            ParseExpectation::of(&entry, &built(r#""instance", "path-argument""#)),
            ParseExpectation::Parses
        );
    }

    #[test]
    fn an_entry_waiting_on_the_purpose_grammar_parses_with_its_purpose_lines_blanked() {
        let entry = record(r#""instance", "grammar-purpose""#, ACCEPTED);
        assert_eq!(
            ParseExpectation::of(&entry, &built(r#""instance""#)),
            ParseExpectation::PurposeBlanked
        );
        assert_eq!(
            ParseExpectation::of(&entry, &built(r#""grammar-purpose", "instance""#)),
            ParseExpectation::Parses
        );
    }

    #[test]
    fn an_entry_with_a_not_parsed_row_must_not_parse() {
        let entry = record(
            r#""instance""#,
            "not_parsed = \"does not parse: the second output refuses it (NotParsed)\"",
        );
        assert_eq!(
            ParseExpectation::of(&entry, &built(r#""instance""#)),
            ParseExpectation::Refused
        );
    }

    #[test]
    fn any_other_entry_parses() {
        let entry = record(r#""instance""#, ACCEPTED);
        assert_eq!(
            ParseExpectation::of(&entry, &built(r#""instance""#)),
            ParseExpectation::Parses
        );
    }
}
