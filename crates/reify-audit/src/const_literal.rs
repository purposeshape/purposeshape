//! The shared reader of `const`/`static` struct literals typed one named
//! struct, as text: discovery, masking and the token stream a pattern's own
//! grammar reads.
//!
//! STUB: step-1 of task 7102 declares the surface its tests drive; the
//! extraction from `pdrop/declaration.rs` lands in step-2.

use crate::source_shape::CodeLine;
use std::collections::VecDeque;

/// A header whose literal departs from the grammar reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unreadable {
    /// The 1-based line of the header.
    pub(crate) line: usize,
    /// What was expected, naming the field and the token found.
    pub(crate) reason: String,
}

/// Every literal typed `type_name` in `content`, in source order.
pub(crate) fn read_literals<T>(
    content: &str,
    type_name: &str,
    grammar: impl FnMut(&mut Tokens<'_, '_>, usize) -> Result<T, String>,
) -> Vec<Result<T, Unreadable>> {
    let _ = (content, type_name, grammar);
    Vec::new()
}

/// A lazy token stream over a file's code lines.
pub(crate) struct Tokens<'v, 'a> {
    lines: &'v [CodeLine<'a>],
    pending: VecDeque<String>,
}

impl Tokens<'_, '_> {
    pub(crate) fn string(&mut self, what: &str) -> Result<(String, usize), String> {
        let _ = (self.lines, &self.pending);
        Err(what.to_string())
    }

    pub(crate) fn task_number(&mut self, what: &str) -> Result<u32, String> {
        Err(what.to_string())
    }

    pub(crate) fn optional_task_number(&mut self, what: &str) -> Result<Option<u32>, String> {
        Err(what.to_string())
    }

    pub(crate) fn path_to(&mut self, name: &str, what: &str) -> Result<(), String> {
        Err(format!("{what}{name}"))
    }

    pub(crate) fn braced_fields(
        &mut self,
        what: &str,
        fields: &[&str],
        field: impl FnMut(&mut Self, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        let _ = (fields, field);
        Err(what.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `UndeclaredWrite` literal as a test grammar reads it.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Write {
        line: usize,
        structure: String,
        field: String,
        field_line: usize,
        owner: u32,
    }

    /// `[path::]UndeclaredWrite { structure: str, field: str, owner: int }`.
    fn undeclared_write(tokens: &mut Tokens<'_, '_>, line: usize) -> Result<Write, String> {
        const WHAT: &str = "the entry";
        tokens.path_to("UndeclaredWrite", WHAT)?;
        let mut write = Write {
            line,
            structure: String::new(),
            field: String::new(),
            field_line: 0,
            owner: 0,
        };
        tokens.braced_fields(WHAT, &["structure", "field", "owner"], |tokens, field| {
            let what = format!("field `{field}`");
            match field {
                "structure" => write.structure = tokens.string(&what)?.0,
                "field" => (write.field, write.field_line) = tokens.string(&what)?,
                _ => write.owner = tokens.task_number(&what)?,
            }
            Ok(())
        })?;
        Ok(write)
    }

    /// A grammar that reads only the literal's struct path, and yields the
    /// header line: enough to see which headers discovery hands over.
    fn header_line_of(
        type_name: &'static str,
    ) -> impl FnMut(&mut Tokens<'_, '_>, usize) -> Result<usize, String> {
        move |tokens, line| {
            tokens.path_to(type_name, "the literal")?;
            Ok(line)
        }
    }

    /// `[path::]Upgrade { field: str, upgrade: None | Some(int) }`.
    fn upgrade(tokens: &mut Tokens<'_, '_>, _line: usize) -> Result<Option<u32>, String> {
        const WHAT: &str = "the entry";
        tokens.path_to("Upgrade", WHAT)?;
        let mut upgrade = None;
        tokens.braced_fields(WHAT, &["field", "upgrade"], |tokens, field| {
            let what = format!("field `{field}`");
            if field == "field" {
                tokens.string(&what)?;
            } else {
                upgrade = tokens.optional_task_number(&what)?;
            }
            Ok(())
        })?;
        Ok(upgrade)
    }

    /// Every header line `read_literals` hands to a grammar for `type_name`.
    fn header_lines(content: &str, type_name: &'static str) -> Vec<usize> {
        read_literals(content, type_name, header_line_of(type_name))
            .into_iter()
            .map(|read| read.unwrap_or_else(|e| panic!("{type_name} must read: {e:?}")))
            .collect()
    }

    const MIXED: &str = r#"use reify_ir::field_disposition::UndeclaredWrite;

#[rustfmt::skip]
pub(crate) const ELASTIC_STATIC_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::elastic_static",
};

pub(crate) const MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE: UndeclaredWrite = UndeclaredWrite { structure: "ModalResult", field: "topology", owner: 7097 };

const STALE: StaleUndeclaredWrite = StaleUndeclaredWrite { structure: "S", field: "f", owner: 1 };

pub(crate) static mut LONG_NAME_FOR_A_WRITE_THAT_WRAPS: reify_ir::field_disposition::UndeclaredWrite =
    UndeclaredWrite { structure: "S", field: "g", owner: 2 };
"#;

    /// (1) Each type name finds only its own headers: a `StaleUndeclaredWrite`
    /// const is not an `UndeclaredWrite` header, and a path-qualified, `mut`
    /// header whose literal starts on the next line is one.
    #[test]
    fn each_type_name_finds_only_its_own_headers() {
        assert_eq!(header_lines(MIXED, "HonoredSetDeclaration"), [4]);
        assert_eq!(header_lines(MIXED, "UndeclaredWrite"), [8, 12]);
        assert_eq!(header_lines(MIXED, "StaleUndeclaredWrite"), [10]);
    }

    /// (2) A one-line literal reads every field, its int through the
    /// task-number reader, underscores accepted.
    #[test]
    fn a_one_line_literal_reads_a_task_number_with_underscores() {
        let content = "\n// G-allow: the registry entry\n\
                       pub(crate) const W: UndeclaredWrite = UndeclaredWrite { structure: \"S\", \
                       field: \"f\", owner: 12_262 };\n";
        let read = read_literals(content, "UndeclaredWrite", undeclared_write);
        assert_eq!(
            read,
            [Ok(Write {
                line: 3,
                structure: "S".to_string(),
                field: "f".to_string(),
                field_line: 3,
                owner: 12262,
            })]
        );
    }

    /// (3) The optional task-number reader reads `None` and `Some(N)`, and
    /// rejects a non-literal inside `Some(..)`, naming the field.
    #[test]
    fn an_optional_task_number_reads_none_and_some_and_rejects_a_name() {
        let content = "const A: Upgrade = Upgrade { field: \"a\", upgrade: None };\n\
                       const B: Upgrade = Upgrade { field: \"b\", upgrade: Some(12275) };\n\
                       const C: Upgrade = Upgrade { field: \"c\", upgrade: Some(OWNER) };\n\
                       const D: Upgrade = Upgrade { field: \"d\", upgrade: 7 };\n";
        let read = read_literals(content, "Upgrade", upgrade);
        assert_eq!(read.len(), 4, "{read:#?}");
        assert_eq!(read[0], Ok(None));
        assert_eq!(read[1], Ok(Some(12275)));
        for (index, line) in [(2, 3), (3, 4)] {
            let unreadable = read[index].as_ref().expect_err("must not read");
            assert_eq!(unreadable.line, line, "{unreadable:?}");
            assert!(
                unreadable.reason.contains("`upgrade`"),
                "the reason must name the field: {unreadable:?}"
            );
        }
        assert!(
            read[2].as_ref().unwrap_err().reason.contains("`OWNER`"),
            "the reason must name the token found: {read:#?}"
        );
    }

    /// (4) A literal the file never closes is unreadable at its header,
    /// naming the field being read and the end of file.
    #[test]
    fn end_of_file_inside_a_literal_is_unreadable_naming_the_field() {
        let content = "\n#[rustfmt::skip]\n\
                       const W: UndeclaredWrite = UndeclaredWrite {\n\
                       \x20   structure: \"S\",\n\
                       \x20   field:\n";
        let read = read_literals(content, "UndeclaredWrite", undeclared_write);
        assert_eq!(read.len(), 1, "{read:#?}");
        let unreadable = read[0].as_ref().expect_err("must not read");
        assert_eq!(unreadable.line, 3);
        assert!(unreadable.reason.contains("end of file"), "{unreadable:?}");
        assert!(unreadable.reason.contains("`field`"), "{unreadable:?}");
    }

    /// (5) Delimiters and an escaped quote inside a string literal are the
    /// literal's.
    #[test]
    fn a_string_holding_braces_and_an_escaped_quote_reads_intact() {
        let content = "const W: UndeclaredWrite = UndeclaredWrite {\n\
                       \x20   structure: \"S\",\n\
                       \x20   field: \"a { b } \\\"c\\\" d\",\n\
                       \x20   owner: 1,\n\
                       };\n";
        let read = read_literals(content, "UndeclaredWrite", undeclared_write);
        let write = read[0].as_ref().expect("must read");
        assert_eq!(write.field, "a { b } \"c\" d");
        assert_eq!(write.field_line, 3);
        assert_eq!(write.owner, 1);
    }

    /// Headers in a `#[cfg(test)]` item or in a comment are not handed to
    /// the grammar; reading resumes after an unreadable literal.
    #[test]
    fn test_only_and_commented_headers_are_skipped_and_reading_resumes() {
        let content = r#"// const OLD: UndeclaredWrite = UndeclaredWrite { structure: "S", field: "o", owner: 1 };
/* const BLOCK: UndeclaredWrite = UndeclaredWrite { structure: "S", field: "b", owner: 1 }; */
const BAD: UndeclaredWrite = UndeclaredWrite { structure: STRUCTURE, field: "x", owner: 1 };
const GOOD: UndeclaredWrite = UndeclaredWrite { structure: "S", field: "g", owner: 2 };

#[cfg(test)]
mod tests {
    const STUB: UndeclaredWrite = UndeclaredWrite { structure: "S", field: "t", owner: 3 };
}
"#;
        let read = read_literals(content, "UndeclaredWrite", undeclared_write);
        assert_eq!(read.len(), 2, "{read:#?}");
        let unreadable = read[0].as_ref().expect_err("BAD must not read");
        assert_eq!(unreadable.line, 3);
        assert!(unreadable.reason.contains("`structure`"), "{unreadable:?}");
        assert_eq!(read[1].as_ref().expect("GOOD reads").field, "g");
    }
}
